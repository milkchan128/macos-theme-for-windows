//! 기본 작업 표시줄 숨김·복원과 작업 영역 예약.
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::UI::Shell::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;

/// 우리가 만든 같은 이름의 트레이 창을 빼고 탐색기의 작업 표시줄만 찾는다.
pub fn native() -> Vec<HWND> {
    let mut v = vec![];
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut after = None;
        while let Ok(h) = unsafe { FindWindowExW(None, after, class, None) } {
            if h.is_invalid() {
                break;
            }
            if !crate::apps::class_name(h).is_empty() && !is_ours(h) {
                v.push(h);
            }
            after = Some(h);
        }
    }
    v
}
fn is_ours(h: HWND) -> bool {
    // 감시 프로세스에서 볼 때도 구분되도록 창 제목으로 표시해 둔다.
    crate::apps::title(h) == crate::tray::TITLE
}

fn state(hwnd: HWND, msg: u32, value: isize) -> usize {
    let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, lParam: LPARAM(value), ..Default::default() };
    unsafe { SHAppBarMessage(msg, &mut d) }
}

pub fn autohide() -> bool {
    native().first().is_some_and(|h| state(*h, ABM_GETSTATE, 0) as u32 & ABS_AUTOHIDE != 0)
}

/// 자동 숨김으로 예약 공간을 없앤 뒤 창 자체를 투명하게 만들고 숨긴다.
pub fn hide() {
    let bars = native();
    if let Some(main) = bars.first()
        && state(*main, ABM_GETSTATE, 0) as u32 & ABS_AUTOHIDE == 0 {
            state(*main, ABM_SETSTATE, ABS_AUTOHIDE as isize);
        }
    for h in bars {
        hide_one(h);
    }
}
pub fn hide_one(h: HWND) {
    unsafe {
        // 시작 메뉴를 열 때 탐색기가 잠깐 다시 보이게 해도 번쩍이지 않도록 투명도를 0으로 둔다.
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 0, LWA_ALPHA);
        let _ = ShowWindowAsync(h, SW_HIDE);
    }
}
pub fn restore(autohide: bool) {
    let bars = native();
    for h in &bars {
        unsafe {
            let _ = SetLayeredWindowAttributes(*h, COLORREF(0), 255, LWA_ALPHA);
            let _ = ShowWindowAsync(*h, SW_SHOWNA);
        }
    }
    if let Some(h) = bars.first() {
        state(*h, ABM_SETSTATE, if autohide { ABS_AUTOHIDE } else { ABS_ALWAYSONTOP } as isize);
    }
}

/// 앱 바 등록은 중간에서 넘겨주면 탐색기가 받아 주지 않는다. 부르는 동안만 우리 트레이 창을 맨 뒤로 보낸다.
fn appbar(msg: u32, d: &mut APPBARDATA) {
    let ours = unsafe { FindWindowW(w!("Shell_TrayWnd"), &HSTRING::from(crate::tray::TITLE)) }.ok();
    let order = |after: HWND| {
        if let Some(h) = ours {
            let _ = unsafe { SetWindowPos(h, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
        }
    };
    order(HWND_BOTTOM);
    unsafe { SHAppBarMessage(msg, d) };
    order(HWND_TOPMOST);
}

/// 최대화한 창이 침범하지 않도록 화면 가장자리를 예약하는 앱 바.
pub struct Reserve {
    hwnd: HWND,
}
pub const WM_APPBAR: u32 = WM_APP + 40;
impl Reserve {
    pub fn new(hwnd: HWND) -> Self {
        let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, uCallbackMessage: WM_APPBAR, ..Default::default() };
        appbar(ABM_NEW, &mut d);
        Self { hwnd }
    }
    /// `edge`는 `ABE_TOP` 또는 `ABE_BOTTOM`. 높이는 픽셀.
    pub fn set(&self, monitor: RECT, edge: u32, height: i32) {
        let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: self.hwnd, uEdge: edge, rc: monitor, ..Default::default() };
        if edge == ABE_TOP {
            d.rc.bottom = d.rc.top + height;
        } else {
            d.rc.top = d.rc.bottom - height;
        }
        appbar(ABM_QUERYPOS, &mut d);
        if edge == ABE_TOP {
            d.rc.bottom = d.rc.top + height;
        } else {
            d.rc.top = d.rc.bottom - height;
        }
        appbar(ABM_SETPOS, &mut d);
    }
}
impl Drop for Reserve {
    fn drop(&mut self) {
        let mut d = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: self.hwnd, ..Default::default() };
        appbar(ABM_REMOVE, &mut d);
    }
}
