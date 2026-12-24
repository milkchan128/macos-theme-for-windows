//! macos-theme-for-windows. 실행 인자에 따라 감시, 셸, 설정, 설치 역할을 맡는다.
#![windows_subsystem = "windows"]

mod apps;
mod banner;
mod dock;
mod fonts;
mod frames;
mod icons;
mod fan;
mod install;
mod launchpad;
mod look;
mod menu;
mod menubar;
mod monitor;
mod panel;
mod policy;
mod power;
#[cfg(debug_assertions)]
mod preview;
mod settings;
mod setup;
mod shell;
mod state;
mod status;
mod system;
mod taskbar;
mod tray;
mod ui;
mod update;
mod watchdog;
mod winkey;

use kit::windows::Win32::System::Com::*;
use kit::windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use kit::windows::Win32::UI::HiDpi::*;

fn main() {
    std::panic::set_hook(Box::new(|i| kit::log(&format!("패닉: {i}"))));
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map(String::as_str);
    if matches!(mode, Some("--install-machine" | "--uninstall-machine" | "--apply-update" | "--register" | "--fonts")) {
        kit::paths::use_machine_log();
    }
    kit::log(&format!("시작 {args:?}"));
    let code = match mode {
        Some("--settings") => settings::run(args.get(1).map_or("", String::as_str)),
        Some("--uninstall") => setup::uninstall(),
        Some("--check-update") => update::background(),
        Some("--finish-update") => update::finish(),
        Some("--store-icons") => icons::store(args.get(1).map_or("", String::as_str)),
        // 아래 다섯은 관리자 권한으로 실행된다.
        Some("--install-machine") => install::install(&args[1..]),
        Some("--uninstall-machine") => install::uninstall(&args[1..]),
        Some("--apply-update") => install::apply_update(),
        Some("--register") => install::reregister(),
        Some("--fonts") => install::switch_fonts(args.get(1).is_some_and(|s| s == "on")),
        None if setup::is_setup() => setup::install(),
        Some("--shell") => shell::run(),
        Some("--restore") => {
            taskbar::restore(state::original_autohide());
            frames::release();
            0
        }
        #[cfg(debug_assertions)]
        Some("--preview") => preview::run(&args[1..]),
        Some("--autostart") => watchdog::run(true),
        _ => watchdog::run(false),
    };
    // 그래픽 드라이버 DLL이 정리되다가 죽으면 종료 코드가 바뀌므로, 정리 없이 바로 끝낸다.
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
}
