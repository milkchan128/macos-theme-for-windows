//! 전원 동작과 키 입력 흉내.
use crate::menu::{self, Item};
use crate::monitor::Monitor;
use kit::LogErr;
use kit::i18n::t;
use kit::theme::Theme;
use kit::windows::Win32::System::Power::SetSuspendState;
use kit::windows::Win32::System::Shutdown::LockWorkStation;
use kit::windows::Win32::UI::Input::KeyboardAndMouse::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Action {
    Restart,
    Shutdown,
    Logoff,
}

/// 실수로 눌러 작업을 잃지 않도록 화면 가운데에서 한 번 더 묻는다.
pub fn confirm(a: Action, mon: &Monitor, theme: &Theme) {
    let yes = match a {
        Action::Restart => t("지금 재시동", "Restart Now"),
        Action::Shutdown => t("지금 시스템 종료", "Shut Down Now"),
        Action::Logoff => t("지금 로그아웃", "Log Out Now"),
    };
    let head = Item::new(t("열려 있는 앱이 모두 닫힙니다.", "All open apps will close.")).enable(false);
    let at = ((mon.rect.left + mon.rect.right) / 2, (mon.rect.top + mon.rect.bottom) / 2);
    if menu::popup(&[head, Item::sep(), Item::new(yes), Item::new(t("취소", "Cancel"))], at, menu::Anchor::Bottom, mon, theme) == Some(2) {
        let arg = match a {
            Action::Restart => "/r",
            Action::Shutdown => "/s",
            Action::Logoff => "/l",
        };
        let mut c = std::process::Command::new("shutdown.exe");
        c.arg(arg);
        if a != Action::Logoff {
            c.args(["/t", "0"]);
        }
        c.spawn().log("전원 동작");
    }
}
pub fn sleep() {
    let _ = unsafe { SetSuspendState(0, 0, 0) };
}
/// 열린 창을 모두 펼쳐 보여 주는 Windows 작업 보기
pub fn task_view() {
    keys(&[VK_LWIN, VK_TAB]);
}
pub fn lock() {
    let _ = unsafe { LockWorkStation() };
}

pub fn keys(seq: &[VIRTUAL_KEY]) {
    let ev = |k: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() }, ..Default::default() } },
    };
    let all: Vec<INPUT> = seq.iter().map(|k| ev(*k, false)).chain(seq.iter().rev().map(|k| ev(*k, true))).collect();
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
}
