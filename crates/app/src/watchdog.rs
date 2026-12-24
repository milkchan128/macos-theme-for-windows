//! 셸을 자식으로 띄우고 지켜본다. 셸이 죽으면 작업 표시줄부터 되살린다.
use crate::{install, shell, state, taskbar, update};
use kit::config::Config;
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::System::Threading::*;
use kit::windows::Win32::UI::Input::KeyboardAndMouse::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use kit::{LogErr, w};
use std::os::windows::io::AsRawHandle;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

const MUTEX: PCWSTR = w!(r"Local\macos-theme-watchdog");
/// 꺼진 채 기다리는 감시 프로세스에게 다시 켜 달라고 알린다.
const START: PCWSTR = w!(r"Local\macos-theme-start");
const STOP: PCWSTR = w!(r"Local\macos-theme-stop");

fn child(arg: &str) -> Option<Child> {
    Command::new(std::env::current_exe().ok()?).arg(arg).spawn().log(arg)
}

pub fn hub() -> Option<HWND> {
    unsafe { FindWindowW(&HSTRING::from(shell::HUB), None) }.ok().filter(|h| !h.is_invalid())
}
pub fn running() -> bool {
    unsafe {
        let Ok(h) = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, MUTEX) else { return false };
        let _ = CloseHandle(h);
        true
    }
}
fn signal(name: PCWSTR) {
    unsafe {
        if let Ok(e) = OpenEventW(EVENT_MODIFY_STATE, false, name) {
            let _ = SetEvent(e);
            let _ = CloseHandle(e);
        }
    }
}
/// 이미 감시 프로세스가 있으면 새로 뜬 쪽이 신호만 보내고 끝난다.
pub fn launch() {
    if let Ok(exe) = std::env::current_exe() {
        Command::new(exe).spawn().log("테마 켜기");
    }
    // 화면에 켜짐 상태가 바로 반영되도록 셸이 뜰 때까지 잠깐 기다린다.
    for _ in 0..30 {
        if hub().is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}
/// 셸 없이 기다리고 있는 감시 프로세스를 끝낸다.
pub fn stop_idle() {
    signal(STOP);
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
    crate::frames::release();
}

/// 로그아웃하거나 PC를 끄는 중에 Windows가 셸을 끝낸 것인지. 고장으로 세면 다음 로그인 때 테마가 꺼진다.
fn session_ending(code: Option<i32>) -> bool {
    // DBG_TERMINATE_PROCESS, STATUS_DLL_INIT_FAILED_LOGOFF
    matches!(code.map(|c| c as u32), Some(0x4001_0004 | 0xC000_026B)) || unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0
}

pub fn run(autostart: bool) -> i32 {
    unsafe {
        let Ok(mutex) = CreateMutexW(None, true, MUTEX) else { return 1 };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if !autostart {
                signal(START);
            }
            return 0;
        }
        let cfg = Config::load();
        if autostart {
            if !cfg.autostart {
                crate::icons::flush();
                return 0;
            }
            if cfg.auto_update && update::staged().is_some() {
                let _ = CloseHandle(mutex);
                return update::finish();
            }
        } else {
            state::set_flag(state::SAFE_MODE, false);
        }
        let (Ok(start), Ok(end)) = (CreateEventW(None, false, false, START), CreateEventW(None, false, false, STOP)) else { return 1 };
        // 긴급 해제: Ctrl+Alt+Shift+F12. 셸이 멈춰도 동작하도록 이 프로세스가 받는다.
        RegisterHotKey(None, 1, MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, VK_F12.0 as u32).log("긴급 해제 단축키");

        let mut shell = if state::flag(state::SAFE_MODE) {
            kit::log("지난번에 연속으로 실패해 꺼진 상태로 시작합니다");
            crate::icons::flush();
            None
        } else {
            child("--shell")
        };
        let mut crashes: Vec<Instant> = vec![];
        let mut hung = 0;
        let mut since = Instant::now();
        let mut next_check = Instant::now() + Duration::from_secs(60);
        loop {
            let handles: Vec<HANDLE> = [start, end].into_iter().chain(shell.iter().map(|c| HANDLE(c.as_raw_handle()))).collect();
            // 15초마다 응답 여부만 확인한다. 꺼져 있을 때는 고친 버전을 받을 수 있게 업데이트 확인 때만 깨어난다.
            let sleep = if shell.is_some() { 15_000 } else { next_check.saturating_duration_since(Instant::now()).as_millis() as u32 + 1000 };
            let wait = MsgWaitForMultipleObjects(Some(&handles), false, sleep, QS_ALLINPUT);
            if wait == WAIT_TIMEOUT {
                hung = if hub().is_some_and(|h| IsHungAppWindow(h).as_bool()) { hung + 1 } else { 0 };
                if hung >= 2 {
                    kit::log("셸이 응답하지 않아 다시 시작합니다");
                    if let Some(c) = &mut shell {
                        let _ = c.kill();
                    }
                }
                // 새 버전이 2분 동안 문제없이 돌면 되돌리기 대상에서 뺀다.
                if shell.is_some() && since.elapsed() > Duration::from_secs(120) && state::flag(update::JUST_UPDATED) {
                    state::set_flag(update::JUST_UPDATED, false);
                }
                if Instant::now() > next_check {
                    next_check = Instant::now() + Duration::from_secs(3600);
                    if update::due() && Config::load().auto_update {
                        child("--check-update");
                    }
                }
                continue;
            }
            if wait == WAIT_EVENT(1) {
                if let Some(c) = &mut shell {
                    stop(c);
                }
                return 0;
            }
            let mut wake = wait == WAIT_OBJECT_0;
            if let Some(status) = shell.as_mut().and_then(|c| c.try_wait().ok().flatten()) {
                shell = None;
                if status.success() {
                    return 0;
                }
                kit::log(&format!("셸이 비정상 종료했습니다: {status}"));
                taskbar::restore(state::original_autohide());
                crate::frames::release();
                if session_ending(status.code()) {
                    // 보통 이 프로세스도 곧 끝난다. 종료가 취소되어 살아남으면 다시 띄운다.
                    std::thread::sleep(Duration::from_secs(10));
                    shell = child("--shell");
                    since = Instant::now();
                    continue;
                }
                crashes.retain(|t| t.elapsed() < Duration::from_secs(120));
                crashes.push(Instant::now());
                if crashes.len() < 3 {
                    shell = child("--shell");
                    since = Instant::now();
                } else if update::roll_back() {
                    let _ = CloseHandle(mutex);
                    Command::new(install::exe()).spawn().log("이전 버전 시작");
                    return 0;
                } else {
                    kit::log("2분 안에 3번 실패해 기본 작업 표시줄로 돌아갑니다");
                    state::set_flag(state::SAFE_MODE, true);
                }
            }
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    return 0;
                }
                if m.message == WM_HOTKEY {
                    match shell.take() {
                        Some(mut c) => {
                            kit::log("긴급 해제");
                            stop(&mut c);
                        }
                        None => wake = true,
                    }
                }
                DispatchMessageW(&m);
            }
            if wake && shell.is_none() {
                state::set_flag(state::SAFE_MODE, false);
                crashes.clear();
                shell = child("--shell");
                since = Instant::now();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::session_ending;
    #[test]
    fn 전원을_끌_때_끝난_것은_고장으로_세지_않는다() {
        assert!(session_ending(Some(0x4001_0004)) && session_ending(Some(0xC000_026B_u32 as i32)));
        assert!(!session_ending(Some(3)) && !session_ending(Some(0xC000_0005_u32 as i32)) && !session_ending(None));
    }
}
