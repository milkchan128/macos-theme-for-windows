//! macos-theme-for-windows. 실행 인자에 따라 감시, 셸, 설정 역할을 맡는다.
#![windows_subsystem = "windows"]

mod apps;
mod dock;
mod menu;
mod menubar;
mod monitor;
mod power;
mod settings;
mod shell;
mod state;
mod status;
mod taskbar;
mod tray;
mod watchdog;

use kit::windows::Win32::System::Com::*;
use kit::windows::Win32::UI::HiDpi::*;

fn main() {
    std::panic::set_hook(Box::new(|i| kit::log(&format!("패닉: {i}"))));
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("--shell") => shell::run(),
        Some("--restore") => {
            taskbar::restore(state::original_autohide());
            0
        }
        Some("--autostart") => watchdog::run(true),
        _ => watchdog::run(false),
    };
    std::process::exit(code);
}
