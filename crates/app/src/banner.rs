//! Windows 알림 배너를 메뉴 막대 아래 오른쪽 위로 옮긴다. 배너 창 자체는 Windows 것을 그대로 쓴다.
use crate::apps;
use crate::monitor::Monitor;
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::Graphics::Gdi::*;
use kit::windows::Win32::UI::Accessibility::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::HSTRING;
use std::cell::{Cell, RefCell};

const CLASS: &str = "Windows.UI.Core.CoreWindow";
const HOST: &str = "shellexperiencehost.exe";

/// 알림을 띄우는 프로세스의 창을 처음 본 뒤부터 그 프로세스의 움직임만 듣는다.
struct Follow {
    pid: u32,
    window: Cell<HWND>,
    hook: HWINEVENTHOOK,
}
impl Drop for Follow {
    fn drop(&mut self) {
        let _ = unsafe { UnhookWinEvent(self.hook) };
    }
}
thread_local!(static FOLLOW: RefCell<Option<Follow>> = const { RefCell::new(None) });

thread_local!(static PANEL: Cell<i32> = const { Cell::new(0) });

/// 오른쪽 위에 패널이 열려 있는 동안 배너를 그 너비만큼 왼쪽으로 비켜 둔다.
pub fn make_room(width: i32) {
    PANEL.set(width);
    if let Some(w) = FOLLOW.with_borrow(|f| f.as_ref().map(|f| f.window.get())) {
        place(w);
    }
}
pub fn stop() {
    FOLLOW.take();
}

/// 셸이 켜지기 전부터 있던 배너 창을 찾는다. 배너는 EnumWindows 목록에 나오지 않는다.
pub fn scan() {
    let mut after = None;
    let class = HSTRING::from(CLASS);
    // 창이 사라지면서 순서가 바뀌어도 끝나도록 횟수를 제한한다.
    for _ in 0..64 {
        let Ok(w) = (unsafe { FindWindowExW(None, after, &class, None) }) else { return };
        consider(w);
        after = Some(w);
    }
}
/// 새로 보이는 창이 알림 배너면 자리를 옮기고 따라다닌다.
pub fn consider(w: HWND) {
    if apps::class_name(w) != CLASS {
        return;
    }
    let pid = apps::pid(w);
    if !followed(pid) {
        if !apps::process(pid).0.is_some_and(|e| e.to_lowercase().ends_with(HOST)) {
            return;
        }
        // 처음 뜰 때는 크기가 아직 정해지지 않았을 수 있으므로 크기와 상관없이 따라다닌다.
        let hook = unsafe { SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(moved), pid, 0, WINEVENT_OUTOFCONTEXT) };
        FOLLOW.set(Some(Follow { pid, window: Default::default(), hook }));
    }
    place(w);
}
fn followed(pid: u32) -> bool {
    FOLLOW.with_borrow(|f| f.as_ref().is_some_and(|f| f.pid == pid))
}
unsafe extern "system" fn moved(_: HWINEVENTHOOK, _: u32, w: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 && child == 0 && followed(apps::pid(w)) && apps::class_name(w) == CLASS {
        place(w);
    }
}
fn place(w: HWND) {
    if let Some((x, y)) = target(w) {
        FOLLOW.with_borrow(|f| {
            if let Some(f) = f {
                f.window.set(w);
            }
        });
        let _ = unsafe { SetWindowPos(w, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
    }
}
/// 옮길 자리. 같은 프로세스가 띄우는 알림 센터처럼 화면 높이를 다 쓰는 창과 이미 제자리에 있는 창은 None.
fn target(w: HWND) -> Option<(i32, i32)> {
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(w, &mut r).ok()?;
        if !IsWindowVisible(w).as_bool() {
            return None;
        }
        let m = Monitor::from(MonitorFromWindow(w, MONITOR_DEFAULTTOPRIMARY))?;
        spot(r, m.work, m.scale, PANEL.get())
    }
}
fn spot(r: RECT, work: RECT, scale: f32, panel: i32) -> Option<(i32, i32)> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    // 패널을 피해 비켜 있던 배너까지 포함한다.
    let side = r.right as f32 > work.right as f32 - 480.0 * scale;
    let banner = side && w > 0 && h > 0 && w as f32 <= 460.0 * scale && h * 10 < (work.bottom - work.top) * 8;
    let at = (work.right - w - panel, work.top);
    (banner && (r.left, r.top) != at).then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 배너만_오른쪽_위로_옮긴다() {
        let work = RECT { left: 0, top: 28, right: 1920, bottom: 1000 };
        assert_eq!(spot(RECT { left: 1524, top: 850, right: 1920, bottom: 1000 }, work, 1.0, 0), Some((1524, 28)));
        assert_eq!(spot(RECT { left: 1524, top: 28, right: 1920, bottom: 178 }, work, 1.0, 0), None);
        assert_eq!(spot(RECT { left: 1524, top: 28, right: 1920, bottom: 178 }, work, 1.0, 364), Some((1160, 28)));
        assert_eq!(spot(RECT { left: 1160, top: 28, right: 1556, bottom: 178 }, work, 1.0, 0), Some((1524, 28)));
        // 왼쪽이나 가운데에 뜨는 다른 창
        assert_eq!(spot(RECT { left: 700, top: 850, right: 1096, bottom: 1000 }, work, 1.0, 0), None);
        // 알림 센터
        assert_eq!(spot(RECT { left: 1524, top: 28, right: 1920, bottom: 1000 }, work, 1.0, 0), None);
    }
}
