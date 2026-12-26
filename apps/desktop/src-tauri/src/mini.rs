//! Quick launches share the engine queue with the main window. Keep a compact
//! snapshot per quick job so a late WebView cannot miss a short job or a failure.
use crate::{
    commands,
    dto::*,
    launch::Launch,
    tasks::{Listener, TaskManager},
};
use ac_engine::ArchiveError;
use std::{
    path::PathBuf,
    sync::{atomic::Ordering, Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};
use tauri::{State, WebviewWindow};

#[derive(Default, Clone)]
pub struct MiniSession(Arc<Mutex<Session>>);

#[derive(Default)]
struct Session {
    jobs: Vec<Snapshot>,
    listener: Option<Listener>,
    batches: [Option<Arc<Mutex<Batch>>>; 2],
}

struct Snapshot {
    queued: TaskEvent,
    started: Option<TaskEvent>,
    progress: Option<TaskEvent>,
    result: Option<TaskEvent>,
    retry: Option<ExtractArgs>,
}

struct Batch {
    task_id: Option<String>,
    inputs: Vec<PathBuf>,
    last: Instant,
    sealed: bool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|err| err.into_inner())
}

impl MiniSession {
    fn listener(&self, retry: Option<ExtractArgs>) -> Listener {
        let session = self.clone();
        Arc::new(move |event| {
            let mut state = lock(&session.0);
            if matches!(event, TaskEvent::Queued { .. }) {
                state.jobs.push(Snapshot {
                    queued: event.clone(),
                    started: None,
                    progress: None,
                    result: None,
                    retry: retry.clone(),
                });
            } else if let Some(job) = state
                .jobs
                .iter_mut()
                .find(|job| job.queued.id() == event.id())
            {
                match &event {
                    TaskEvent::Started { .. } => job.started = Some(event.clone()),
                    TaskEvent::Progress { .. } => job.progress = Some(event.clone()),
                    _ => {
                        if !matches!(event, TaskEvent::NeedPassword { .. }) {
                            job.retry = None;
                        }
                        job.result = Some(event.clone());
                    }
                }
            }
            if state.listener.as_ref().is_some_and(|send| !send(event)) {
                state.listener = None;
            }
            true
        })
    }

    pub fn attach(&self, listener: Listener) -> Result<(), ArchiveError> {
        let mut state = lock(&self.0);
        for job in &state.jobs {
            for event in [
                Some(&job.queued),
                job.started.as_ref(),
                job.progress.as_ref(),
                job.result.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                if !listener(event.clone()) {
                    return Err(ArchiveError::Io("mini channel closed".into()));
                }
            }
        }
        state.listener = Some(listener);
        Ok(())
    }

    pub fn busy(&self) -> bool {
        lock(&self.0).jobs.iter().any(|job| job.result.is_none())
    }

    pub fn can_close(&self, id: &str) -> bool {
        let state = lock(&self.0);
        state.jobs.last().is_some_and(|job| job.queued.id() == id)
            && state
                .jobs
                .iter()
                .all(|job| matches!(job.result, Some(TaskEvent::Done { .. })))
    }

    pub fn dismiss(&self, id: &str) -> Result<(), ArchiveError> {
        let mut state = lock(&self.0);
        let Some(index) = state.jobs.iter().position(|job| job.queued.id() == id) else {
            return Err(ArchiveError::Io("unknown mini task".into()));
        };
        if state.jobs[index].result.is_none() {
            return Err(ArchiveError::Io("active task cannot be dismissed".into()));
        }
        state.jobs.remove(index);
        Ok(())
    }

    pub fn reset(&self) {
        let mut state = lock(&self.0);
        state.listener = None;
        state.batches = Default::default();
        state.jobs.retain(|job| job.result.is_none());
    }

    pub fn start(
        &self,
        tasks: &TaskManager,
        launch: Launch,
        overwrite: Overwrite,
    ) -> Result<(), ArchiveError> {
        if matches!(
            launch.action.as_str(),
            "compress-quick" | "compress-quick-7z"
        ) {
            return self.compress(
                tasks,
                launch.paths.into_iter().map(PathBuf::from).collect(),
                launch.action == "compress-quick-7z",
            );
        }
        let into_folder = if launch.action == "extract-folder" {
            IntoFolder::Always
        } else {
            IntoFolder::Auto
        };
        for path in launch.paths {
            let archive_path = PathBuf::from(path);
            let dest_dir = archive_path
                .parent()
                .ok_or_else(|| ArchiveError::Io("missing parent".into()))?
                .to_owned();
            let args = ExtractArgs {
                archive_path,
                dest_dir,
                entries: None,
                password: None,
                overwrite,
                into_folder,
                filename_encoding: None,
            };
            commands::extract(tasks, args.clone(), self.listener(Some(args)))?;
        }
        Ok(())
    }

    pub fn retry(
        &self,
        tasks: &TaskManager,
        id: &str,
        password: String,
    ) -> Result<(), ArchiveError> {
        let mut args = {
            let mut state = lock(&self.0);
            let index = state
                .jobs
                .iter()
                .position(|job| {
                    job.queued.id() == id
                        && matches!(job.result, Some(TaskEvent::NeedPassword { .. }))
                })
                .ok_or(ArchiveError::PasswordRequired)?;
            state
                .jobs
                .remove(index)
                .retry
                .ok_or(ArchiveError::PasswordRequired)?
        };
        let listener = self.listener(Some(args.clone()));
        args.password = Some(password);
        commands::extract(tasks, args, listener)?;
        Ok(())
    }

    fn compress(
        &self,
        tasks: &TaskManager,
        inputs: Vec<PathBuf>,
        seven: bool,
    ) -> Result<(), ArchiveError> {
        let first = inputs
            .first()
            .ok_or_else(|| ArchiveError::Io("no input".into()))?;
        let extension = if seven { "7z" } else { "zip" };
        let dest = if first.is_dir() {
            let mut name = first.as_os_str().to_owned();
            name.push(format!(".{extension}"));
            PathBuf::from(name)
        } else {
            first.with_extension(extension)
        };
        let title = dest
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let batch = {
            let mut state = lock(&self.0);
            let slot = &mut state.batches[usize::from(seven)];
            if let Some(batch) = slot {
                let mut pending = lock(batch);
                if !pending.sealed
                    && pending
                        .task_id
                        .as_deref()
                        .is_none_or(|id| tasks.accepts_inputs(id))
                    && pending.last.elapsed() <= Duration::from_millis(400)
                {
                    pending.inputs.extend(inputs);
                    pending.last = Instant::now();
                    return Ok(());
                }
            }
            let batch = Arc::new(Mutex::new(Batch {
                task_id: None,
                inputs,
                last: Instant::now(),
                sealed: false,
            }));
            *slot = Some(batch.clone());
            batch
        };
        // Enqueue immediately. Only the worker waits for Explorer's multi-select burst.
        let registering = batch.clone();
        let listener = self.listener(None);
        let forward = Arc::new(move |event: TaskEvent| {
            if let TaskEvent::Queued { task_id } = &event {
                lock(&registering).task_id = Some(task_id.clone());
            }
            listener(event)
        });
        tasks.submit("compress", title, forward, move |ctx| {
            let inputs = loop {
                let mut pending = lock(&batch);
                if ctx.cancel.load(Ordering::Relaxed) {
                    pending.sealed = true;
                    return Err(ArchiveError::Cancelled);
                }
                let remaining = Duration::from_millis(400).saturating_sub(pending.last.elapsed());
                if remaining.is_zero() {
                    pending.sealed = true;
                    break std::mem::take(&mut pending.inputs);
                }
                drop(pending);
                std::thread::sleep(remaining.min(Duration::from_millis(25)));
            };
            commands::create_archive(
                CompressArgs {
                    inputs,
                    dest_path: dest,
                    format: if seven {
                        WriteFormat::SevenZ
                    } else {
                        WriteFormat::Zip
                    },
                    level: Level::Normal,
                    password: None,
                    encrypt_names: None,
                    solid: None,
                },
                ctx,
            )
        })?;
        Ok(())
    }
}

#[tauri::command]
pub fn retry_mini(
    mini: State<'_, MiniSession>,
    tasks: State<'_, TaskManager>,
    task_id: String,
    password: String,
) -> Reply<()> {
    Ok(mini.retry(&tasks, &task_id, password)?)
}

#[tauri::command]
pub fn close_mini_window(
    window: WebviewWindow,
    mini: State<'_, MiniSession>,
    task_id: String,
) -> Reply<()> {
    if window.label() == "mini" && mini.can_close(&task_id) {
        window
            .close()
            .map_err(|e| ArchiveError::Internal(e.to_string()))?;
    }
    Ok(())
}

#[tauri::command]
pub fn dismiss_mini(mini: State<'_, MiniSession>, task_id: String) -> Reply<()> {
    Ok(mini.dismiss(&task_id)?)
}

// Only the opt-in benchmark sets this flag. The title is observable from
// Start-Process without injecting scripts or starting a debug server.
#[tauri::command]
pub fn mini_frame(window: WebviewWindow) -> Reply<()> {
    if window.label() == "mini" && std::env::var_os("ARCHIVEKIT_BENCH_MINI").is_some() {
        window
            .set_title("ArchiveKit [mini-frame]")
            .map_err(|e| ArchiveError::Internal(e.to_string()))?;
    }
    Ok(())
}
