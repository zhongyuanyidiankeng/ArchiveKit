//! ArchiveKit Tauri 2 desktop entry point.
mod commands;
mod dto;
mod launch;
mod mini;
mod settings;
#[cfg(windows)]
mod shell_integration;
mod tasks;
use ac_engine::ArchiveError;
use std::{path::Path, sync::Mutex, time::Instant};
use tauri::{AppHandle, Emitter, Manager, WebviewWindowBuilder, WindowEvent};

#[cfg(test)]
mod tests;

// Reserve labels while WebView2 is starting. Never hold this lock across
// build(), which pumps Windows messages and can receive another invocation.
#[derive(Default)]
struct Opening(Mutex<std::collections::HashSet<&'static str>>);

fn show<R: tauri::Runtime>(app: &AppHandle<R>, label: &'static str) -> Result<(), ArchiveError> {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.unminimize();
        let _ = window.set_focus();
        return Ok(());
    }
    let opening = app.state::<Opening>();
    if !opening
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(label)
    {
        return Ok(());
    }
    let result = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == label)
        .ok_or_else(|| ArchiveError::Internal(format!("missing window config: {label}")))
        .and_then(|config| {
            WebviewWindowBuilder::from_config(app, config)
                .and_then(|builder| builder.build())
                .map_err(|e| ArchiveError::Internal(e.to_string()))
        });
    opening
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(label);
    result.map(|_| ())
}

fn dispatch<R: tauri::Runtime>(
    app: &AppHandle<R>,
    request: Option<launch::Launch>,
) -> Result<(), ArchiveError> {
    if let Some(request) = request {
        if request.quick() {
            let overwrite = commands::config(app)
                .and_then(|path| settings::load(&path))
                .map(|settings| settings.overwrite)
                .unwrap_or(dto::Overwrite::Rename);
            app.state::<mini::MiniSession>().start(
                &app.state::<tasks::TaskManager>(),
                request,
                overwrite,
            )?;
            return show(app, "mini");
        }
        let state = app.state::<Mutex<launch::LaunchQueue>>();
        state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(request, Instant::now());
        let _ = app.emit("archivekit-launch", ());
    }
    show(app, "main")
}

/// Tauri 应用入口。返回退出码由操作系统接管，失败时打印并退出。
pub fn run() {
    // Handle installer actions before the single-instance plugin can forward them.
    #[cfg(windows)]
    if let Some(enabled) = match std::env::args_os()
        .nth(1)
        .as_deref()
        .and_then(|s| s.to_str())
    {
        Some("--register-shell") => Some(true),
        Some("--unregister-shell") => Some(false),
        _ => None,
    } {
        if std::env::args_os().len() != 2 {
            std::process::exit(2);
        }
        if let Err(err) = shell_integration::set(enabled) {
            eprintln!("ArchiveKit shell: {err}");
            std::process::exit(1);
        }
        return;
    }
    let tasks = match tasks::TaskManager::new() {
        Ok(tasks) => tasks,
        Err(err) => {
            eprintln!("ArchiveKit: {err}");
            std::process::exit(1);
        }
    };
    let builder = tauri::Builder::default()
        .manage(tasks)
        .manage(Opening::default())
        .manage(mini::MiniSession::default())
        .manage(Mutex::new(launch::LaunchQueue::default()))
        // single-instance 必须第一个注册：后续进程的参数会转发给主实例。
        .plugin(tauri_plugin_single_instance::init(
            |app: &AppHandle, argv, cwd| {
                let app = app.clone();
                let request = launch::parse(argv.get(1..).unwrap_or_default(), Path::new(&cwd));
                // WebView2 window construction must not block a Windows event callback.
                tauri::async_runtime::spawn_blocking(move || {
                    if let Err(err) = dispatch(&app, request) {
                        eprintln!("ArchiveKit launch: {err}");
                    }
                });
            },
        ))
        .setup(|app| {
            let args: Vec<_> = std::env::args_os()
                .skip(1)
                .map(|s| s.to_string_lossy().into_owned())
                .collect();
            dispatch(
                app.handle(),
                launch::parse(&args, &std::env::current_dir()?),
            )?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "mini" {
                let mini = window.state::<mini::MiniSession>();
                match event {
                    WindowEvent::CloseRequested { api, .. } if mini.busy() => api.prevent_close(),
                    WindowEvent::Destroyed => mini.reset(),
                    _ => {}
                }
            }
        })
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::open_archive,
            commands::identify_archive,
            commands::start_compress,
            commands::start_extract,
            commands::cancel_task,
            commands::attach_active_task,
            mini::retry_mini,
            mini::close_mini_window,
            mini::dismiss_mini,
            mini::mini_frame,
            commands::launch_args,
            commands::get_settings,
            commands::set_settings,
            commands::set_shell_menu,
            commands::pick_files,
            commands::pick_directory,
            commands::open_folder
        ]);

    if let Err(err) = builder.run(tauri::generate_context!()) {
        eprintln!("ArchiveKit failed to start: {err}");
        std::process::exit(1);
    }
}
