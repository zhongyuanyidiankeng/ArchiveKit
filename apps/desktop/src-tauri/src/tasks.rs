use crate::dto::TaskEvent;
use ac_engine::{ArchiveError, Progress, TaskCtx};
use std::{
    collections::{HashMap, VecDeque},
    panic::{catch_unwind, AssertUnwindSafe},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc, Mutex, MutexGuard,
    },
    thread,
    time::{Duration, Instant},
};

pub type Listener = Arc<dyn Fn(TaskEvent) -> bool + Send + Sync>;
type Output = Result<(String, Vec<String>), ArchiveError>;
type Job = Box<dyn FnOnce(&TaskCtx<'_>) -> Output + Send>;
type Flags = Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>;

struct Work {
    id: String,
    kind: &'static str,
    title: String,
    run: Job,
    cancel: Arc<AtomicBool>,
    listener: Listener,
}

#[derive(Default)]
struct Stream {
    history: VecDeque<TaskEvent>,
    listeners: Vec<Listener>,
}
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|err| err.into_inner())
}
impl Stream {
    fn emit(&mut self, event: TaskEvent) {
        if self.history.len() >= 64 {
            self.history.remove(2);
        }
        self.history.push_back(event.clone());
        self.listeners.retain(|send| send(event.clone()));
        if event.terminal() {
            self.listeners.clear();
        }
    }
}

#[derive(Default)]
struct Speed(VecDeque<(Instant, u64)>);
impl Speed {
    fn sample(&mut self, now: Instant, bytes: u64) -> u64 {
        let window = Duration::from_secs(1);
        self.0.push_back((now, bytes));
        while self.0.len() > 2 && now.duration_since(self.0[1].0) >= window {
            self.0.pop_front();
        }
        let (start, first) = self.0[0];
        let elapsed = now.duration_since(start).as_secs_f64();
        if elapsed < 0.001 {
            return 0;
        }
        (bytes.saturating_sub(first) as f64 / elapsed).round() as u64
    }
}

pub struct TaskManager {
    sender: mpsc::Sender<Work>,
    flags: Flags,
    active: Arc<Mutex<Stream>>,
    next: AtomicU64,
}
impl TaskManager {
    pub fn new() -> Result<Self, ArchiveError> {
        let (sender, rx) = mpsc::channel::<Work>();
        let flags: Flags = Arc::default();
        let active: Arc<Mutex<Stream>> = Arc::default();
        let (registry, events) = (flags.clone(), active.clone());
        thread::Builder::new()
            .name("archive-queue".into())
            .spawn(move || {
                for work in rx {
                    let id = work.id.clone();
                    let result = if work.cancel.load(Ordering::Relaxed) {
                        (work.listener)(TaskEvent::Cancelled {
                            task_id: id.clone(),
                        });
                        None
                    } else {
                        {
                            let mut stream = lock(&events);
                            stream.history.clear();
                            stream.history.push_back(TaskEvent::Queued {
                                task_id: id.clone(),
                            });
                            stream.listeners.push(work.listener.clone());
                            stream.emit(TaskEvent::Started {
                                task_id: id.clone(),
                                kind: work.kind,
                                title: work.title.clone(),
                            });
                        }
                        let task_stream = events.clone();
                        let result = thread::Builder::new().name(id.clone()).spawn(move || {
                            catch_unwind(AssertUnwindSafe(|| execute(work, task_stream)))
                        });
                        Some(match result {
                            Ok(handle) => match handle.join() {
                                Ok(Ok(result)) => result,
                                _ => Err(ArchiveError::Internal("archive worker panicked".into())),
                            },
                            Err(err) => Err(err.into()),
                        })
                    };
                    lock(&registry).remove(&id);
                    if let Some(outcome) = result {
                        let event = match outcome {
                            Ok((output_path, warnings)) => TaskEvent::Done {
                                task_id: id,
                                output_path,
                                warnings,
                            },
                            Err(ArchiveError::Cancelled) => TaskEvent::Cancelled { task_id: id },
                            Err(
                                err
                                @ (ArchiveError::PasswordRequired | ArchiveError::WrongPassword),
                            ) => TaskEvent::NeedPassword {
                                task_id: id,
                                wrong: matches!(err, ArchiveError::WrongPassword),
                            },
                            Err(err) => TaskEvent::Failed {
                                task_id: id,
                                code: err.code(),
                                message: err.to_string(),
                            },
                        };
                        lock(&events).emit(event);
                    }
                }
            })?;
        Ok(Self {
            sender,
            flags,
            active,
            next: AtomicU64::new(1),
        })
    }

    pub fn submit(
        &self,
        kind: &'static str,
        title: String,
        listener: Listener,
        run: impl FnOnce(&TaskCtx<'_>) -> Output + Send + 'static,
    ) -> Result<String, ArchiveError> {
        let id = format!("task-{}", self.next.fetch_add(1, Ordering::Relaxed));
        let cancel = Arc::new(AtomicBool::new(false));
        lock(&self.flags).insert(id.clone(), cancel.clone());
        listener(TaskEvent::Queued {
            task_id: id.clone(),
        });
        let work = Work {
            id: id.clone(),
            kind,
            title,
            listener,
            cancel,
            run: Box::new(run),
        };
        if self.sender.send(work).is_err() {
            lock(&self.flags).remove(&id);
            return Err(ArchiveError::Internal("task queue closed".into()));
        }
        Ok(id)
    }
    pub fn cancel(&self, id: &str) -> Result<(), ArchiveError> {
        if let Some(flag) = lock(&self.flags).get(id) {
            flag.store(true, Ordering::Relaxed);
        }
        Ok(())
    }
    pub fn accepts_inputs(&self, id: &str) -> bool {
        lock(&self.flags)
            .get(id)
            .is_some_and(|flag| !flag.load(Ordering::Relaxed))
    }
    pub fn attach(&self, listener: Listener) -> Result<(), ArchiveError> {
        let mut stream = lock(&self.active);
        for event in &stream.history {
            if !listener(event.clone()) {
                return Err(ArchiveError::Io("task channel closed".into()));
            }
        }
        if !stream.history.back().is_some_and(TaskEvent::terminal) {
            stream.listeners.push(listener);
        }
        Ok(())
    }
}

fn execute(work: Work, stream: Arc<Mutex<Stream>>) -> Output {
    let speed = Mutex::new(Speed::default());
    lock(&speed).sample(Instant::now(), 0);
    let on_progress = |sample: Progress| {
        let speed_bps = lock(&speed).sample(Instant::now(), sample.bytes_done);
        let eta_sec = (speed_bps > 0 && sample.bytes_total > 0).then(|| {
            sample
                .bytes_total
                .saturating_sub(sample.bytes_done)
                .div_ceil(speed_bps)
        });
        lock(&stream).emit(TaskEvent::Progress {
            task_id: work.id.clone(),
            bytes_done: sample.bytes_done,
            bytes_total: sample.bytes_total,
            current: sample.current,
            speed_bps,
            eta_sec,
        });
    };
    (work.run)(&TaskCtx {
        cancel: &work.cancel,
        on_progress: &on_progress,
    })
}
