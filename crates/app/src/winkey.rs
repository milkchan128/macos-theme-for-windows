//! Windows 키만 눌렀다 떼면 시작 메뉴 대신 Launchpad를 연다. Win+E 같은 조합은 그대로 둔다.
//! 어떤 키를 눌렀는지는 저장하거나 기록하지 않으며, 다른 프로그램에 들어가지 않는다.
use crate::shell;
use kit::LogErr;
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::System::Threading::*;
use kit::windows::Win32::UI::Input::KeyboardAndMouse::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::Relaxed};

/// 전체 화면 앱(게임, 영상)을 쓰는 동안에는 Windows 기본 동작에 맡긴다.
pub static FULLSCREEN: AtomicBool = AtomicBool::new(false);
static HUB: AtomicIsize = AtomicIsize::new(0);
static STATE: State = State { down: AtomicBool::new(false), alone: AtomicBool::new(false), at: AtomicU32::new(0) };
/// 우리가 넣은 입력에 붙이는 표시
const OURS: usize = 0x6D74_776B;
/// 아무 일도 하지 않는 키. 이 키가 끼면 Windows는 시작 메뉴를 열지 않는다.
const NOTHING: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

struct State {
    down: AtomicBool,
    alone: AtomicBool,
    at: AtomicU32,
}
impl State {
    /// 키 하나를 반영한다. Windows 키만 눌렀다 뗀 순간이면 true. `ms`는 입력 시각이다.
    fn feed(&self, win: bool, up: bool, ms: u32) -> bool {
        match (win, up) {
            (true, false) => {
                // 누르고 있으면 같은 신호가 짧은 간격으로 되풀이된다. 화면 잠금처럼 떼는 신호를 놓쳤으면 새로 누른 것으로 본다.
                let held = self.down.swap(true, Relaxed) && ms.wrapping_sub(self.at.load(Relaxed)) < 1000;
                self.at.store(ms, Relaxed);
                if !held {
                    self.alone.store(true, Relaxed);
                }
                false
            }
            (true, true) => self.down.swap(false, Relaxed) && self.alone.swap(false, Relaxed),
            (false, false) => {
                self.alone.store(false, Relaxed);
                false
            }
            (false, true) => false,
        }
    }
}

/// 시작 메뉴나 검색 창이 열려 있으면 Windows가 닫게 둔다.
fn start_open() -> bool {
    let fg = unsafe { GetForegroundWindow() };
    crate::apps::class_name(fg) == "Windows.UI.Core.CoreWindow" && !crate::apps::cloaked(fg)
}

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let k = &*(lp.0 as *const KBDLLHOOKSTRUCT);
        if code == HC_ACTION as i32 && k.dwExtraInfo != OURS {
            let vk = VIRTUAL_KEY(k.vkCode as u16);
            let up = k.flags.contains(LLKHF_UP);
            if up && crate::status::is_mode_key(vk) {
                let _ = PostMessageW(Some(HWND(HUB.load(Relaxed) as _)), shell::WM_LAUNCHPAD, WPARAM(2), LPARAM(0));
            }
            if STATE.feed(matches!(vk, VK_LWIN | VK_RWIN), up, k.time) && !FULLSCREEN.load(Relaxed) && !start_open() {
                // 떼는 신호를 잠시 거두고, 아무 일도 하지 않는 키를 끼워 넣은 뒤 다시 보낸다.
                let key = |vk: VIRTUAL_KEY, up: bool| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() } | if vk == NOTHING { Default::default() } else { KEYEVENTF_EXTENDEDKEY }, dwExtraInfo: OURS, ..Default::default() } },
                };
                let all = [key(NOTHING, false), key(NOTHING, true), key(vk, true)];
                if SendInput(&all, size_of::<INPUT>() as i32) == all.len() as u32 {
                    let _ = PostMessageW(Some(HWND(HUB.load(Relaxed) as _)), shell::WM_LAUNCHPAD, WPARAM(0), LPARAM(0));
                    return LRESULT(1);
                }
            }
        }
        CallNextHookEx(None, code, wp, lp)
    }
}

/// 살아 있는 동안 Windows 키를 지켜본다. 셸이 바빠도 입력이 늦어지지 않도록 전용 스레드를 쓴다.
pub struct WinKey(u32);
impl WinKey {
    pub fn start(hub: HWND) -> Option<Self> {
        HUB.store(hub.0 as isize, Relaxed);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let h = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), Some(kit::window::hinst()), 0).log("Windows 키");
            // 메시지를 받을 수 있게 된 뒤에 알린다.
            let mut m = MSG::default();
            let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
            let _ = tx.send(h.is_some().then(|| GetCurrentThreadId()));
            if let Some(h) = h {
                kit::window::run_loop();
                let _ = UnhookWindowsHookEx(h);
            }
        });
        rx.recv().ok().flatten().map(Self)
    }
}
impl Drop for WinKey {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 혼자_눌렀다_뗄_때만_알아본다() {
        let s = State { down: AtomicBool::new(false), alone: AtomicBool::new(false), at: AtomicU32::new(0) };
        let (win, other) = (true, false);
        assert!(!s.feed(win, false, 0) && s.feed(win, true, 50));
        // 조합
        assert!(!s.feed(win, false, 100) && !s.feed(other, false, 110) && !s.feed(other, true, 120) && !s.feed(win, true, 130));
        // 누르고 있는 동안 되풀이되는 신호는 조합을 지우지 않는다.
        s.feed(win, false, 200);
        s.feed(other, false, 210);
        s.feed(win, false, 240);
        assert!(!s.feed(win, true, 260));
        // 화면을 잠그느라 떼는 신호를 놓친 뒤
        s.feed(win, false, 300);
        s.feed(other, false, 310);
        assert!(!s.feed(win, false, 9000) && s.feed(win, true, 9050));
        assert!(!s.feed(win, true, 9100));
    }
}
