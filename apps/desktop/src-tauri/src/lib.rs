//! ArchiveKit desktop shell.
//!
//! M0 只负责：开一个空窗口 + 装载 dialog / opener / single-instance 三个 v2 插件。
//! 业务命令（open_archive / start_extract / ...）在 M5 落 here。

/// Tauri 应用入口。返回退出码由操作系统接管，失败时打印并退出。
pub fn run() {
    let builder = tauri::Builder::default()
        // single-instance 必须第一个注册：后续进程的参数会转发给主实例。
        .plugin(tauri_plugin_single_instance::init(|_app, _argv, _cwd| {}))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init());

    if let Err(err) = builder.run(tauri::generate_context!()) {
        eprintln!("ArchiveKit failed to start: {err}");
        std::process::exit(1);
    }
}
