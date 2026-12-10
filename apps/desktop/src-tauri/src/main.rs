// Windows 发布版不弹控制台窗口；debug 保留以便看日志。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    archivekit_desktop_lib::run()
}
