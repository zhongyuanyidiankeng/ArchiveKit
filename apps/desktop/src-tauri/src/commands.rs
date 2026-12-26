use crate::{
    dto::*,
    launch::{Launch, LaunchQueue},
    mini::MiniSession,
    settings::{self, Settings},
    tasks::{Listener, TaskManager},
};
use ac_engine::{self as engine, error::map_io, ArchiveError, FormatKind};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::{ipc::Channel, AppHandle, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;

fn internal(err: impl std::fmt::Display) -> ArchiveError {
    ArchiveError::Internal(err.to_string())
}

pub fn inspect(
    path: PathBuf,
    filename_encoding: Option<String>,
    password: Option<String>,
) -> Result<ArchiveInfo, ArchiveError> {
    let format = engine::detect::detect_path(&path)?
        .ok_or_else(|| ArchiveError::UnsupportedFormat("unknown archive".into()))?;
    let mut reader = engine::open(
        &path,
        &engine::OpenOptions {
            filename_encoding,
            password,
        },
    )?;
    let entries: Vec<_> = reader
        .list()?
        .into_iter()
        .map(|e| EntryDto {
            path: e.path,
            is_dir: e.is_dir,
            size: e.size,
            packed_size: e.packed_size,
            mtime: e.mtime,
            encrypted: e.encrypted,
        })
        .collect();
    Ok(ArchiveInfo {
        format: format.as_str(),
        size_on_disk: path.metadata()?.len(),
        path,
        entry_count: entries.len(),
        total_size: entries
            .iter()
            .filter(|e| !e.is_dir)
            .fold(0u64, |n, e| n.saturating_add(e.size)),
        encrypted: entries.iter().any(|e| e.encrypted),
        entries,
    })
}

#[tauri::command]
pub async fn open_archive(
    path: PathBuf,
    filename_encoding: Option<String>,
    password: Option<String>,
) -> Reply<ArchiveInfo> {
    Ok(
        tauri::async_runtime::spawn_blocking(move || inspect(path, filename_encoding, password))
            .await
            .map_err(internal)??,
    )
}
#[tauri::command]
pub async fn identify_archive(path: PathBuf) -> Reply<bool> {
    if path.is_dir() {
        return Ok(false);
    }
    Ok(
        tauri::async_runtime::spawn_blocking(move || engine::detect::detect_path(&path))
            .await
            .map_err(internal)??
            .is_some(),
    )
}
fn title(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
fn channel(events: Channel<TaskEvent>) -> Listener {
    Arc::new(move |event| events.send(event).is_ok())
}

pub fn extract(
    tasks: &TaskManager,
    args: ExtractArgs,
    listener: Listener,
) -> Result<String, ArchiveError> {
    tasks.submit("extract", title(&args.archive_path), listener, move |ctx| {
        let opts = engine::OpenOptions {
            filename_encoding: args.filename_encoding,
            password: None,
        };
        let req = engine::ExtractRequest {
            dest_dir: args.dest_dir,
            entries: args.entries,
            password: args.password,
            overwrite: match args.overwrite {
                Overwrite::Rename => engine::Overwrite::Rename,
                Overwrite::Skip => engine::Overwrite::Skip,
                Overwrite::Replace => engine::Overwrite::Overwrite,
            },
            into_folder: match args.into_folder {
                IntoFolder::Auto => engine::IntoFolder::Auto,
                IntoFolder::Always => engine::IntoFolder::Always,
                IntoFolder::Never => engine::IntoFolder::Never,
            },
            ..Default::default()
        };
        let report = engine::extract_archive(&args.archive_path, &opts, &req, ctx)?;
        let output = report.output_dir.unwrap_or(req.dest_dir);
        Ok((output.display().to_string(), report.warnings))
    })
}

// Reserve a name only after compression so that the output is never picked up
// when the user archives a directory and saves the archive inside it.
fn publish(staged: &Path, dest: &Path) -> Result<PathBuf, ArchiveError> {
    let name = dest
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| ArchiveError::Io("invalid archive name".into()))?;
    let stem = engine::layout::folder_name(name);
    let suffix = &name[stem.len()..];
    for n in 0..10_000 {
        let candidate = if n == 0 {
            dest.to_path_buf()
        } else {
            dest.with_file_name(format!("{stem} ({n}){suffix}"))
        };
        match fs::File::create_new(&candidate) {
            Ok(file) => drop(file),
            Err(err) if err.kind() == ErrorKind::AlreadyExists || candidate.is_dir() => continue,
            Err(err) => return Err(map_io(err)),
        }
        if let Err(err) = fs::rename(staged, &candidate) {
            let _ = fs::remove_file(&candidate);
            return Err(map_io(err));
        }
        return Ok(candidate);
    }
    Err(ArchiveError::Io("no free archive name".into()))
}

pub fn compress(
    tasks: &TaskManager,
    args: CompressArgs,
    listener: Listener,
) -> Result<String, ArchiveError> {
    tasks.submit("compress", title(&args.dest_path), listener, move |ctx| {
        create_archive(args, ctx)
    })
}

pub fn create_archive(
    args: CompressArgs,
    ctx: &engine::TaskCtx<'_>,
) -> Result<(String, Vec<String>), ArchiveError> {
    let dest = args.dest_path;
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(internal)?
        .as_nanos();
    let staged = dest.with_file_name(format!(".ac-{}-{nonce}.tmp", std::process::id()));
    if staged.try_exists().map_err(map_io)?
        || engine::plan::temp_path(&staged)
            .try_exists()
            .map_err(map_io)?
    {
        return Err(ArchiveError::Io("temporary archive already exists".into()));
    }
    let req = engine::CreateRequest {
        inputs: args.inputs,
        dest_path: staged,
        format: match args.format {
            WriteFormat::Zip => FormatKind::Zip,
            WriteFormat::SevenZ => FormatKind::SevenZ,
            WriteFormat::TarGz => FormatKind::TarGz,
        },
        level: match args.level {
            Level::Fast => engine::Level::Fast,
            Level::Normal => engine::Level::Normal,
            Level::Max => engine::Level::Max,
        },
        password: args.password,
        encrypt_names: args.encrypt_names.unwrap_or(false),
        solid: args.solid.unwrap_or(true),
    };
    let report = engine::create(&req, ctx)?;
    let result = publish(&report.output_path, &dest);
    if result.is_err() {
        let _ = fs::remove_file(&report.output_path);
    }
    Ok((result?.display().to_string(), report.warnings))
}

#[tauri::command]
pub fn start_extract(
    tasks: State<'_, TaskManager>,
    args: ExtractArgs,
    events: Channel<TaskEvent>,
) -> Reply<String> {
    Ok(extract(&tasks, args, channel(events))?)
}
#[tauri::command]
pub fn start_compress(
    tasks: State<'_, TaskManager>,
    args: CompressArgs,
    events: Channel<TaskEvent>,
) -> Reply<String> {
    Ok(compress(&tasks, args, channel(events))?)
}
#[tauri::command]
pub fn cancel_task(tasks: State<'_, TaskManager>, task_id: String) -> Reply<()> {
    Ok(tasks.cancel(&task_id)?)
}
#[tauri::command]
pub fn attach_active_task<R: tauri::Runtime>(
    window: tauri::WebviewWindow<R>,
    tasks: State<'_, TaskManager>,
    mini: State<'_, MiniSession>,
    events: Channel<TaskEvent>,
) -> Reply<()> {
    if window.label() == "mini" {
        return Ok(mini.attach(channel(events))?);
    }
    Ok(tasks.attach(channel(events))?)
}

pub fn config<R: tauri::Runtime>(app: &AppHandle<R>) -> Result<PathBuf, ArchiveError> {
    Ok(app
        .path()
        .app_config_dir()
        .map_err(internal)?
        .join("settings.json"))
}
#[tauri::command]
pub fn get_settings(app: AppHandle) -> Reply<Settings> {
    let mut value = settings::load(&config(&app)?)?;
    #[cfg(windows)]
    {
        value.shell_menu = crate::shell_integration::enabled()?;
    }
    Ok(value)
}
#[tauri::command]
pub fn set_settings(app: AppHandle, mut settings: Settings) -> Reply<()> {
    settings.recent.truncate(8);
    Ok(settings::save(&config(&app)?, &settings)?)
}
#[tauri::command]
pub fn set_shell_menu(enabled: bool) -> Reply<()> {
    #[cfg(windows)]
    {
        Ok(crate::shell_integration::set(enabled)?)
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Err(ArchiveError::UnsupportedMethod("Explorer requires Windows".into()).into())
    }
}
#[tauri::command]
pub fn launch_args(queue: State<'_, Mutex<LaunchQueue>>) -> Reply<Vec<Launch>> {
    Ok(queue.lock().map_err(internal)?.take())
}

#[tauri::command]
pub async fn pick_files(app: AppHandle) -> Reply<Vec<PathBuf>> {
    tauri::async_runtime::spawn_blocking(move || {
        app.dialog()
            .file()
            .blocking_pick_files()
            .unwrap_or_default()
            .into_iter()
            .map(|file| file.into_path().map_err(|e| internal(e).into()))
            .collect()
    })
    .await
    .map_err(internal)?
}
#[tauri::command]
pub async fn pick_directory(app: AppHandle) -> Reply<Option<PathBuf>> {
    Ok(
        tauri::async_runtime::spawn_blocking(move || app.dialog().file().blocking_pick_folder())
            .await
            .map_err(internal)?
            .map(|file| file.into_path())
            .transpose()
            .map_err(internal)?,
    )
}
#[tauri::command]
pub fn open_folder(app: AppHandle, path: PathBuf) -> Reply<()> {
    if path.is_dir() {
        app.opener()
            .open_path(path.display().to_string(), None::<&str>)
            .map_err(internal)?;
    } else if path.is_file() {
        app.opener().reveal_item_in_dir(path).map_err(internal)?;
    } else {
        return Err(ArchiveError::Io("output path does not exist".into()).into());
    }
    Ok(())
}
