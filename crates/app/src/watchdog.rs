//! 셸을 자식으로 띄우고 지켜본다. 셸이 죽으면 작업 표시줄부터 되살린다.
use crate::{shell, state, taskbar};
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::System::Threading::*;
use kit::windows::Win32::UI::Input::KeyboardAndMouse::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use kit::{LogErr, w};
use std::os::windows::io::AsRawHandle;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

fn spawn() -> Option<Child> {
    Command::new(std::env::current_exe().ok()?).arg("--shell").spawn().log("셸 실행")
}

pub fn hub() -> Option<HWND> {
    unsafe { FindWindowW(&HSTRING::from(shell::HUB), None) }.ok().filter(|h| !h.is_invalid())
}

/// 셸에 종료를 부탁하고, 응답이 없으면 강제로 끝낸다.
fn stop(child: &mut Child) {
    if let Some(h) = hub() {
        let _ = unsafe { PostMessageW(Some(h), shell::WM_STOP, WPARAM(0), LPARAM(0)) };
    }
    let until = Instant::now() + Duration::from_secs(2);
    while Instant::now() < until {
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    taskbar::restore(state::original_autohide());
}

pub fn run(autostart: bool) -> i32 {
    unsafe {
        let Ok(mutex) = CreateMutexW(None, true, w!(r"Local\macos-theme-watchdog")) else { return 1 };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return 0;
        }
        let _keep = mutex;
        // 긴급 해제: Ctrl+Alt+Shift+F12. 셸이 멈춰도 동작하도록 이 프로세스가 받는다.
        RegisterHotKey(None, 1, MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, VK_F12.0 as u32).log("긴급 해제 단축키");

        if !autostart {
            state::set_safe_mode(false);
        }
        let mut child = if state::safe_mode() {
            kit::log("지난번에 연속으로 실패해 꺼진 상태로 시작합니다");
            None
        } else {
            spawn()
        };
        let mut crashes: Vec<Instant> = vec![];
        let mut hung = 0;
        loop {
            let handles: Vec<HANDLE> = child.iter().map(|c| HANDLE(c.as_raw_handle())).collect();
            // 15초마다 응답 여부만 확인한다. 그 밖에는 잠들어 있다.
            let wait = MsgWaitForMultipleObjects(Some(&handles), false, if child.is_some() { 15_000 } else { INFINITE }, QS_ALLINPUT);
            if wait == WAIT_TIMEOUT {
                hung = if hub().is_some_and(|h| IsHungAppWindow(h).as_bool()) { hung + 1 } else { 0 };
                if hung >= 2 {
                    kit::log("셸이 응답하지 않아 다시 시작합니다");
                    if let Some(c) = &mut child {
                        let _ = c.kill();
                    }
                }
                continue;
            }
            if let Some(status) = child.as_mut().and_then(|c| c.try_wait().ok().flatten()) {
                child = None;
                if status.success() {
                    return 0;
                }
                kit::log(&format!("셸이 비정상 종료했습니다: {status}"));
                taskbar::restore(state::original_autohide());
                crashes.retain(|t| t.elapsed() < Duration::from_secs(120));
                crashes.push(Instant::now());
                if crashes.len() >= 3 {
                    kit::log("2분 안에 3번 실패해 기본 작업 표시줄로 돌아갑니다");
                    state::set_safe_mode(true);
                } else {
                    child = spawn();
                }
            }
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    return 0;
                }
                if m.message == WM_HOTKEY {
                    match child.take() {
                        Some(mut c) => {
                            kit::log("긴급 해제");
                            stop(&mut c);
                        }
                        None => {
                            state::set_safe_mode(false);
                            crashes.clear();
                            child = spawn();
                        }
                    }
                }
                DispatchMessageW(&m);
            }
        }
    }
}
