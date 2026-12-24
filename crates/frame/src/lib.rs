//! 다른 프로그램의 창에 신호등 제목 표시줄을 입히는 DLL.
//! 원래 창의 스타일과 배치는 바꾸지 않는다. 제목 표시줄 자리를 덮는 띠를 그리고, 누르는 위치만 바꿔 알려 준다.
//! 제목 표시줄까지 본문인 앱에서는 띠를 앱 창 안에 붙이고, 나머지는 같은 스레드의 창으로 덮어 원래 창과 한 번에 옮긴다.
mod draw;
mod icons;
mod inside;
mod rules;
mod sub;
mod xaml;
use draw::{CLOSE, Look, MINIMIZE, Strip, ZOOM};
use std::panic::{AssertUnwindSafe, catch_unwind};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Performance::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use sub::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const ID: usize = 0x4D54_4657;
const ATTACH: usize = 1;
const DETACH: usize = 2;
const RECOLOR: usize = 3;
const ICONS: usize = 4;
const ICONS_OFF: usize = 5;
const ICONS_NEW: usize = 6;
/// 파일 탐색기 탭 줄의 높이
const TABS: f32 = 42.0;
const T_SETTLE: usize = 1;
const T_MENU: usize = 2;
const T_FRESH: usize = 3;
/// 0.7초마다 다시 살펴볼 횟수. 8초쯤 이어지므로 시작 화면이 긴 앱도 따라간다.
const FRESH: u8 = 12;
/// 셸이 받는 응답. wParam은 창 핸들, lParam은 떨어짐(0)·붙음(1)·창 배치 메뉴 요청(2)·아이콘팩 붙음(3)
const WM_FRAME: u32 = WM_APP + 5;

/// 창의 실제 영역 `from`을 기준으로 잰 좌표를, 앱이 보는 영역 `to` 기준으로 옮긴다.
fn rescale(r: RECT, from: &RECT, to: &RECT) -> RECT {
    if from == to || from.right <= from.left || from.bottom <= from.top {
        return r;
    }
    let x = |v: i32| to.left + ((v - from.left) as f32 * (to.right - to.left) as f32 / (from.right - from.left) as f32).round() as i32;
    let y = |v: i32| to.top + ((v - from.top) as f32 * (to.bottom - to.top) as f32 / (from.bottom - from.top) as f32).round() as i32;
    RECT { left: x(r.left), top: y(r.top), right: x(r.right), bottom: y(r.bottom) }
}
/// DWM은 실제 화면 좌표로 답한다. 배율을 모르는 앱에서는 앱이 보는 좌표로 바꾼다.
fn seen(owner: HWND, r: RECT) -> Option<RECT> {
    let (mut seen, mut real) = (RECT::default(), RECT::default());
    unsafe {
        GetWindowRect(owner, &mut seen).ok()?;
        let old = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let ok = GetWindowRect(owner, &mut real);
        SetThreadDpiAwarenessContext(old);
        ok.ok()?;
    }
    Some(rescale(r, &real, &seen))
}
fn message() -> u32 {
    static M: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *M.get_or_init(|| unsafe { RegisterWindowMessageW(w!("macos-theme.Frame.1")) })
}
/// 우리 코드에서 난 오류가 이 프로그램을 끝내지 않게 막는다.
fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}
fn module(flags: u32) -> HMODULE {
    let mut m = HMODULE::default();
    let here = module as fn(u32) -> HMODULE as *const u16;
    let _ = unsafe { GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | flags, PCWSTR(here), &mut m) };
    m
}

#[unsafe(no_mangle)]
pub extern "system" fn frame_hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        guard((), || unsafe {
            if let Some(m) = (lp.0 as *const MSG).as_ref()
                && m.message == message() {
                    match m.wParam.0 {
                        ATTACH => attach(m.hwnd, m.lParam),
                        ICONS => {
                            icons::attach(m.hwnd, m.lParam);
                            reply(m.hwnd, 3);
                        }
                        _ => {}
                    }
                }
        });
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    /// Windows가 그리는 제목 표시줄을 통째로 덮는다.
    Full,
    /// 직접 그린 제목 표시줄을 쓰는 앱. 앱이 알려 주는 단추 자리만 덮고 누르는 일은 앱에 맡긴다.
    Cover,
    /// 파일 탐색기. 탭 줄 왼쪽에 단추를 띄우고 오른쪽 끝의 원래 단추를 가린다. 탭 줄이 다른 창이라 마우스도 직접 받는다.
    Tabs,
}
/// 단추 셋을 덮는 화면 영역과, 그 안에서 닫기·최소화·확대의 가운데 x좌표
type Buttons = (RECT, [f32; 3]);

struct Frame {
    mode: Mode,
    /// 덮은 자리에 칠할 바탕색. 바로 왼쪽 화면에서 가져온다.
    back: u32,
    buttons: Option<Buttons>,
    /// 창이 뜬 뒤 다시 살펴볼 횟수. 열리는 애니메이션이 끝나야 바탕색을 제대로 읽을 수 있다.
    fresh: u8,
    /// 옮기거나 크기를 바꾼 직후. 애니메이션 중이라 뒤의 화면이 비치므로 바탕색을 읽지 않는다.
    moving: bool,
    owner: HWND,
    /// 단추 자리의 마우스를 실제로 받는 창. 앱에 따라 자식 창일 때가 있고, 원래 창이 받으면 비어 있다.
    source: HWND,
    strip: HWND,
    /// 띠를 앱 창 안에 붙였으면 그 자리. 없으면 띠 창이 직접 보인다.
    inside: Option<inside::Inside>,
    /// 띠가 앱 창의 자식 창인지. 자식 창도 창과 한 몸으로 움직인다.
    child: bool,
    dark: bool,
    active: bool,
    hover: bool,
    over: Option<usize>,
    pressed: Option<usize>,
    /// 지금 화면에 올라가 있는 내용. 같으면 다시 그리지 않는다.
    shown: Option<(Look, String, RECT, u32)>,
}

/// 붙었는지 떨어졌는지 셸에 알린다.
fn reply(owner: HWND, what: isize) {
    unsafe {
        if let Ok(h) = FindWindowW(w!("MacThemeHub"), None) {
            let _ = PostMessageW(Some(h), WM_FRAME, WPARAM(owner.0 as usize), LPARAM(what));
        }
    }
}

const CLASS: PCWSTR = w!("MacThemeTitleBar");
/// 띠 창을 만든다. 소유된 창은 항상 주인 바로 위에 있고, 최소화하면 함께 사라진다. 자식 창(`child`)은 본문 안에만 나온다.
/// 띠는 그림만 맡고 마우스는 Windows가 아래에 있는 원래 창으로 바로 넘긴다. 탐색기에서만 직접 받는다.
fn strip(owner: HWND, mode: Mode, child: bool) -> Result<HWND> {
    let pass = if mode == Mode::Tabs { WINDOW_EX_STYLE(0) } else { WS_EX_TRANSPARENT };
    let (ex, style) = if child { (WS_EX_NOPARENTNOTIFY, WS_CHILD) } else { (WS_EX_TOOLWINDOW, WS_POPUP) };
    let inst = HINSTANCE(module(GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT).0);
    unsafe { CreateWindowExW(ex | WS_EX_LAYERED | pass | WS_EX_NOACTIVATE, CLASS, None, style, 0, 0, 1, 1, Some(owner), None, Some(inst), None) }
}

fn attach(owner: HWND, look: LPARAM) {
    unsafe {
        let mut data = 0;
        if GetWindowSubclass(owner, owner_proc, ID, &mut data) {
            return reply(owner, 1);
        }
        let (class, inst) = (CLASS, HINSTANCE(module(GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT).0));
        // 창 클래스는 DLL이 내려가도 남는다. 업데이트된 DLL이 같은 주소에 올라오면 옛 함수 주소를 부르게 되므로 먼저 지운다. 쓰는 창이 있으면 지워지지 않는다.
        let _ = UnregisterClassW(class, Some(inst));
        RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(strip_proc), hInstance: inst, lpszClassName: class, ..Default::default() });
        let mode = match look.0 {
            v if v & 2 != 0 => Mode::Tabs,
            v if v & 4 != 0 => Mode::Cover,
            _ => Mode::Full,
        };
        let Ok(strip) = strip(owner, mode, false) else { return };
        let frame = Box::into_raw(Box::new(Frame {
            mode,
            back: if look.0 & 1 != 0 { 0x202020 } else { 0xF3F3F3 },
            buttons: None,
            fresh: FRESH,
            moving: false,
            owner,
            source: HWND::default(),
            strip,
            inside: None,
            child: false,
            dark: look.0 & 1 != 0,
            active: GetForegroundWindow() == owner,
            hover: false,
            over: None,
            pressed: None,
            shown: None,
        }));
        if !SetWindowSubclass(owner, owner_proc, ID, frame as usize) {
            drop(Box::from_raw(frame));
            let _ = DestroyWindow(strip);
            return;
        }
        // 창이 살아 있는 동안 DLL도 남아 있어야 한다.
        module(0);
        SetWindowLongPtrW(strip, GWLP_USERDATA, frame as isize);
        if mode == Mode::Tabs {
            rules::DARK.store((*frame).dark, std::sync::atomic::Ordering::Relaxed);
            xaml::start();
        }
        (*frame).enter();
        if mode == Mode::Cover {
            (*frame).settle();
        } else {
            (*frame).update();
            let _ = SetWindowPos(owner, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
        }
        if mode != Mode::Tabs {
            SetTimer(Some((*frame).strip), T_FRESH, 700, None);
        }
        reply(owner, 1);
    }
}

/// `owner_proc` 안에서만 부른다. 돌아온 뒤에는 `frame`을 쓰지 않는다.
unsafe fn detach(frame: *mut Frame) {
    unsafe {
        let mut f = Box::from_raw(frame);
        f.inside = None;
        if f.mode == Mode::Tabs {
            xaml::forget();
        }
        RemoveWindowSubclass(f.owner, owner_proc, ID);
        if !f.source.is_invalid() {
            RemoveWindowSubclass(f.source, source_proc, ID);
        }
        SetWindowLongPtrW(f.strip, GWLP_USERDATA, 0);
        let _ = DestroyWindow(f.strip);
        reply(f.owner, 0);
        // 지금 이 함수도 DLL 안에 있으므로, 모두 빠져나간 뒤에 다른 스레드가 DLL을 내린다.
        let _ = CreateThread(None, 0, Some(release), None, Default::default(), None);
    }
}
unsafe extern "system" fn release(_: *mut core::ffi::c_void) -> u32 {
    unsafe {
        Sleep(2000);
        FreeLibraryAndExitThread(module(GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT), 0)
    }
}

impl Frame {
    fn scale(&self) -> f32 {
        unsafe { GetDpiForWindow(self.owner) }.max(96) as f32 / 96.0
    }
    /// 덮어야 할 화면 영역. 제목 표시줄이 없거나 보이지 않으면 None.
    fn area(&self) -> Option<RECT> {
        unsafe {
            if !IsWindowVisible(self.owner).as_bool() || IsIconic(self.owner).as_bool() || GetWindowLongPtrW(self.owner, GWL_STYLE) as u32 & WS_CAPTION.0 != WS_CAPTION.0 {
                return None;
            }
            let mut cloak = 0u32;
            let _ = DwmGetWindowAttribute(self.owner, DWMWA_CLOAKED, (&raw mut cloak).cast(), 4);
            // 다른 가상 데스크톱에 있는 창
            if cloak != 0 {
                return None;
            }
            if self.mode == Mode::Cover {
                return self.buttons.map(|b| b.0);
            }
            if self.mode == Mode::Tabs {
                let mut w = self.frame()?;
                w.bottom = w.bottom.min(w.top + (TABS * self.scale()) as i32);
                return (w.right - w.left > 200).then_some(w);
            }
            let mut t = TITLEBARINFO { cbSize: size_of::<TITLEBARINFO>() as u32, ..Default::default() };
            GetTitleBarInfo(self.owner, &mut t).ok()?;
            let r = RECT { bottom: t.rcTitleBar.bottom, ..self.frame()? };
            (r.right - r.left > 90 && r.bottom - r.top > 12).then_some(r)
        }
    }
    /// 눈에 보이는 창 영역. 최대화했을 때는 작업 영역 밖으로 나간 테두리를 뺀다.
    fn frame(&self) -> Option<RECT> {
        unsafe {
            let mut w = RECT::default();
            DwmGetWindowAttribute(self.owner, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut w).cast(), size_of::<RECT>() as u32).ok()?;
            w = seen(self.owner, w)?;
            if !IsZoomed(self.owner).as_bool() {
                return Some(RECT { left: w.left + 1, top: w.top + 1, right: w.right - 1, bottom: w.bottom });
            }
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetMonitorInfoW(MonitorFromWindow(self.owner, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() {
                w = RECT { left: w.left.max(m.rcWork.left), top: w.top.max(m.rcWork.top), right: w.right.min(m.rcWork.right), bottom: w.bottom };
            }
            Some(w)
        }
    }
    /// 탐색기의 원래 단추가 차지하는 너비와 높이
    fn native(&self, r: &RECT) -> (i32, i32) {
        let (mut b, mut w) = (RECT::default(), RECT::default());
        let ok = unsafe {
            DwmGetWindowAttribute(self.owner, DWMWA_CAPTION_BUTTON_BOUNDS, (&raw mut b).cast(), size_of::<RECT>() as u32).is_ok() && GetWindowRect(self.owner, &mut w).is_ok()
        };
        let s = self.scale();
        if ok && b.right > b.left { (r.right - (w.left + b.left), w.top + b.bottom - r.top) } else { ((140.0 * s) as i32, (32.0 * s) as i32) }
    }
    fn look(&self) -> Look {
        let style = WINDOW_STYLE(unsafe { GetWindowLongPtrW(self.owner, GWL_STYLE) } as u32);
        let class = unsafe { GetClassLongPtrW(self.owner, GCL_STYLE) } as u32;
        Look {
            dark: self.dark,
            active: self.active,
            hover: self.hover,
            pressed: self.pressed.filter(|p| self.over == Some(*p)),
            enabled: [class & CS_NOCLOSE.0 == 0, style.contains(WS_MINIMIZEBOX), style.contains(WS_MAXIMIZEBOX)],
            maximized: unsafe { IsZoomed(self.owner) }.as_bool(),
        }
    }
    fn title(&self) -> String {
        let mut b = [0u16; 512];
        // 같은 스레드의 창이라 기다리지 않고 바로 돌아온다.
        let n = unsafe { InternalGetWindowText(self.owner, &mut b) };
        String::from_utf16_lossy(&b[..(n.max(0) as usize).min(b.len())])
    }

    /// 창 위쪽을 훑어 앱이 창 단추라고 답하는 자리를 찾는다.
    fn probe(&mut self) -> Option<Buttons> {
        unsafe {
            let w = self.frame()?;
            let s = self.scale();
            let ask_of = |h: HWND, x: i32, y: i32| {
                let lp = LPARAM(((y as u16 as u32) << 16 | x as u16 as u32) as isize);
                BUTTON_CODES.iter().position(|c| *c as isize == SendMessageW(h, WM_NCHITTEST, None, Some(lp)).0)
            };
            let (cx, cy) = (w.right - (22.0 * s) as i32, w.top + (14.0 * s) as i32);
            let mut p = POINT { x: cx, y: cy };
            let _ = ScreenToClient(self.owner, &mut p);
            let child = ChildWindowFromPointEx(self.owner, p, CWP_SKIPINVISIBLE | CWP_SKIPDISABLED | CWP_SKIPTRANSPARENT);
            let own = GetWindowThreadProcessId(child, None) == GetCurrentThreadId();
            self.follow(if !child.is_invalid() && child != self.owner && own && ask_of(child, cx, cy) == Some(CLOSE) { child } else { HWND::default() });
            let target = if self.source.is_invalid() { self.owner } else { self.source };
            let ask = |x: i32, y: i32| ask_of(target, x, y);
            let (y, step) = (w.top + (14.0 * s) as i32, (2.0 * s) as i32);
            let mut span = [(i32::MAX, i32::MIN); 3];
            let mut x = w.right - (3.0 * s) as i32;
            while x > w.left.max(w.right - (240.0 * s) as i32) {
                if let Some(i) = ask(x, y) {
                    span[i] = (span[i].0.min(x), span[i].1.max(x));
                }
                x -= step;
            }
            // 닫기와 다른 단추 하나는 있어야 창 단추로 본다.
            if span[0].0 == i32::MAX || (span[1].0 == i32::MAX && span[2].0 == i32::MAX) {
                return None;
            }
            let cx = (span[0].0 + span[0].1) / 2;
            let mut bottom = y;
            let mut edge = RECT::default();
            let end = if GetWindowRect(target, &mut edge).is_ok() { edge.bottom } else { i32::MAX }.min(w.top + (60.0 * s) as i32);
            while bottom < end && ask(cx, bottom) == Some(CLOSE) {
                bottom += 1;
            }
            let left = span.iter().map(|p| p.0).min()? - step;
            let r = RECT { left, top: w.top, right: w.right, bottom };
            let center = |p: (i32, i32)| if p.0 == i32::MAX { f32::NAN } else { (p.0 + p.1) as f32 / 2.0 - left as f32 };
            (r.right - r.left > 40 && r.bottom - r.top > 12).then(|| (r, span.map(center)))
        }
    }
    fn follow(&mut self, source: HWND) {
        if source == self.source {
            return;
        }
        unsafe {
            if !self.source.is_invalid() {
                RemoveWindowSubclass(self.source, source_proc, ID);
            }
            self.source = if !source.is_invalid() && SetWindowSubclass(source, source_proc, ID, self as *mut Frame as usize) { source } else { HWND::default() };
        }
    }
    /// 앱이 직접 그린 단추 위에서 움직이는 마우스를 따라간다.
    fn track(&mut self, h: HWND, msg: u32, wp: WPARAM) {
        match msg {
            WM_NCMOUSEMOVE => {
                let near = button(wp.0);
                if near.is_some() && !self.hover {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 };
                    let _ = unsafe { TrackMouseEvent(&mut t) };
                }
                if near.is_some() || self.hover {
                    self.set_hover(near, near.is_some());
                }
            }
            WM_NCMOUSELEAVE | WM_MOUSEMOVE | WM_MOUSELEAVE if self.hover => self.set_hover(None, false),
            _ => {}
        }
    }
    /// 단추 바로 왼쪽의 화면 색을 읽는다. 다른 창이 그 자리를 가리고 있으면 그 창의 색이므로 읽지 않는다.
    fn sample(&mut self) {
        let Some((r, _)) = self.buttons else { return };
        unsafe {
            // 맨 위 몇 픽셀은 앱이 그린 밝은 테두리일 수 있어 조금 내려가서 읽는다.
            let p = POINT { x: r.left - (4.0 * self.scale()) as i32, y: r.top + (8.0 * self.scale()) as i32 };
            if GetAncestor(WindowFromPoint(p), GA_ROOT) != self.owner {
                return;
            }
            let dc = GetDC(None);
            let c = GetPixel(dc, p.x, p.y).0;
            ReleaseDC(None, dc);
            if c != u32::MAX {
                self.back = (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16) & 0xFF;
            }
        }
    }
    /// 앱이 다시 그린 뒤에 확인하도록 조금 기다린다.
    fn later(&self) {
        if self.mode == Mode::Cover {
            unsafe { SetTimer(Some(self.strip), T_SETTLE, 120, None) };
        }
    }
    /// 띠를 앱 창 안에 붙여 창과 한 몸으로 움직이게 한다. 기본 제목 표시줄은 본문 밖이라 안에 붙일 수 없다.
    fn enter(&mut self) {
        let mut real = RECT::default();
        let same = unsafe { GetWindowRect(self.owner, &mut real) }.is_ok() && seen(self.owner, real) == Some(real);
        // 배율을 모르는 앱은 좌표가 달라 띠 창으로 덮는다.
        if self.mode == Mode::Full || self.inside.is_some() || self.child || !same {
            return;
        }
        if self.mode == Mode::Cover {
            // 앱이 맨 위 합성 자리를 이미 쓰면(설정 같은 스토어 앱) 자식 창도 그 밑에 가려진다. 그때는 띠 창으로 덮는다.
            self.inside = inside::Inside::new(self.owner, self.strip);
        } else if let Ok(new) = strip(self.owner, self.mode, true) {
            unsafe {
                SetWindowLongPtrW(new, GWLP_USERDATA, self as *mut Frame as isize);
                SetWindowLongPtrW(self.strip, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.strip);
            }
            (self.strip, self.child, self.shown) = (new, true, None);
        }
    }
    /// 앱의 다른 자식 창이 띠 위로 올라왔는지
    fn covered(&self) -> bool {
        self.child && unsafe { GetTopWindow(Some(self.owner)) } != Ok(self.strip)
    }
    /// 띠를 화면 영역 `r`에 놓는다. 자식 창이면 항상 맨 위에 둔다.
    fn put(&self, r: &RECT) {
        let mut o = POINT::default();
        let mut flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        unsafe {
            if !self.covered() {
                flags |= SWP_NOZORDER;
            }
            if self.child {
                let _ = ClientToScreen(self.owner, &mut o);
            }
            let _ = SetWindowPos(self.strip, Some(HWND_TOP), r.left - o.x, r.top - o.y, r.right - r.left, r.bottom - r.top, flags);
        }
    }
    fn settle(&mut self) {
        if self.mode == Mode::Cover {
            self.buttons = self.probe();
            if !self.moving {
                self.sample();
            }
        }
        self.update();
    }

    /// 뜨는 도중에는 기본 제목 표시줄을 쓰다가 곧 직접 그리기 시작하는 앱이 있다. 그때는 단추 자리만 덮는 방식으로 바꾼다.
    fn adapt(&mut self) {
        if self.mode != Mode::Full {
            return;
        }
        unsafe {
            let (mut w, mut p) = (RECT::default(), POINT::default());
            let captioned = GetWindowLongPtrW(self.owner, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
            if !captioned || !IsWindowVisible(self.owner).as_bool() || IsIconic(self.owner).as_bool() || GetWindowRect(self.owner, &mut w).is_err() || !ClientToScreen(self.owner, &mut p).as_bool() {
                return;
            }
            if p.y - w.top < GetSystemMetricsForDpi(SM_CYCAPTION, GetDpiForWindow(self.owner)) / 2 {
                self.mode = Mode::Cover;
                self.enter();
                self.fresh = FRESH;
                (self.hover, self.over, self.pressed) = (false, None, None);
                SetTimer(Some(self.strip), T_FRESH, 700, None);
                self.later();
            }
        }
    }
    fn update(&mut self) {
        self.adapt();
        self.sync();
    }
    /// 띠를 지금 창에 맞춘다. 방식은 바꾸지 않는다.
    fn sync(&mut self) {
        unsafe {
            let Some(r) = self.area() else {
                self.shown = None;
                if let Some(i) = &mut self.inside {
                    i.place(None);
                }
                let _ = ShowWindow(self.strip, SW_HIDE);
                return;
            };
            if let Some(i) = &mut self.inside {
                i.place(Some((r.left, r.top)));
            }
            let look = self.look();
            let title = if self.mode == Mode::Full { self.title() } else { String::new() };
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            if let Some((l, t, old, back)) = &self.shown
                && *l == look && *back == self.back && *t == title && old.right - old.left == w && old.bottom - old.top == h {
                    if *old != r || self.covered() {
                        self.put(&r);
                        self.shown = Some((look, title, r, self.back));
                    }
                    return;
                }
            let Some(mut s) = Strip::new(w, h) else { return };
            let scale = self.scale();
            match (self.mode, self.buttons) {
                (Mode::Cover, Some((_, xs))) => {
                    s.fill(0, w, self.back);
                    s.lights(look, xs, h as f32 / 2.0, scale);
                }
                (Mode::Tabs, _) => {
                    let (cy, half) = (TABS / 2.0 * scale, 11.0 * scale);
                    s.touch(((8.0 * scale) as i32, (cy - half) as i32, (68.0 * scale) as i32, (cy + half) as i32));
                    s.lights(look, draw::left_centers(scale), cy, scale);
                    let (nw, nh) = self.native(&r);
                    s.fill_to(w - nw, w, nh.min(h), rules::strip(look.dark));
                }
                _ => s.paint(look, &title, scale),
            }
            // 창 안에 붙인 그림은 Windows가 창 모서리에 맞춰 자른다.
            if !look.maximized && self.inside.is_none() && !self.child {
                s.round_top(7.0 * scale, self.mode == Mode::Full, true);
            }
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
            let (size, zero) = (SIZE { cx: w, cy: h }, POINT::default());
            self.put(&r);
            let _ = UpdateLayeredWindow(self.strip, None, None, Some(&size), Some(s.dc), Some(&zero), COLORREF(0), Some(&blend), ULW_ALPHA);
            if !IsWindowVisible(self.strip).as_bool() {
                let _ = ShowWindow(self.strip, SW_SHOWNOACTIVATE);
            }
            self.shown = Some((look, title, r, self.back));
        }
    }
    fn button_at(&self, lp: LPARAM) -> Option<usize> {
        let r = self.shown.as_ref()?.2;
        let (x, y) = ((lp.0 & 0xFFFF) as i16 as i32, ((lp.0 >> 16) & 0xFFFF) as i16 as i32);
        let i = draw::hit(x - r.left, y - r.top, r.bottom - r.top, self.scale())?;
        self.look().enabled[i].then_some(i)
    }
    /// 띠 안쪽의 판정값. 위쪽 가장자리는 크기를 바꾸는 자리로 남긴다.
    fn code_at(&self, lp: LPARAM) -> Option<u32> {
        if let Some(i) = self.button_at(lp) {
            return Some(BUTTON_CODES[i]);
        }
        let r = self.shown.as_ref()?.2;
        let (x, y) = ((lp.0 & 0xFFFF) as i16 as i32, ((lp.0 >> 16) & 0xFFFF) as i16 as i32);
        let edge = (8.0 * self.scale()) as i32;
        (x >= r.left && x < r.right && y >= r.top + edge && y < r.bottom).then_some(HTCAPTION)
    }
    fn set_hover(&mut self, over: Option<usize>, near: bool) {
        // 확대 단추에 머물면 셸이 창 배치 메뉴를 띄운다. 단추를 직접 그린 앱에서는 Windows의 맞춤 레이아웃이 뜬다.
        if self.mode != Mode::Cover && over != self.over {
            unsafe {
                if over == Some(ZOOM) {
                    SetTimer(Some(self.strip), T_MENU, 650, None);
                } else {
                    let _ = KillTimer(Some(self.strip), T_MENU);
                }
            }
        }
        self.over = over;
        self.hover = near;
        self.update();
    }
    fn ask_menu(&self) {
        if self.over != Some(ZOOM) || self.pressed.is_some() {
            return;
        }
        unsafe {
            if let Ok(hub) = FindWindowW(w!("MacThemeHub"), None) {
                let mut pid = 0;
                GetWindowThreadProcessId(hub, Some(&mut pid));
                let _ = AllowSetForegroundWindow(pid);
                let _ = PostMessageW(Some(hub), WM_FRAME, WPARAM(self.owner.0 as usize), LPARAM(2));
            }
        }
    }
    /// 신호등 근처인지
    fn near(&self, lp: LPARAM) -> bool {
        let Some(r) = self.shown.as_ref().map(|s| s.2) else { return false };
        ((lp.0 & 0xFFFF) as i16 as i32 - r.left) < (72.0 * self.scale()) as i32
    }
    fn mouse(&mut self, strip: HWND, msg: u32, lp: LPARAM) {
        let (x, y) = ((lp.0 & 0xFFFF) as i16 as i32, ((lp.0 >> 16) & 0xFFFF) as i16 as i32);
        let on = draw::hit(x, y, (TABS * self.scale()) as i32, self.scale()).filter(|i| self.look().enabled[*i]);
        match msg {
            WM_MOUSELEAVE => {
                self.pressed = None;
                self.set_hover(None, false);
            }
            WM_LBUTTONDOWN => {
                self.pressed = on;
                self.set_hover(on, true);
            }
            WM_LBUTTONUP => {
                let was = self.pressed.take();
                self.set_hover(on, true);
                if let Some(i) = on.filter(|_| on == was) {
                    self.act(i);
                }
            }
            _ => {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: strip, dwHoverTime: 0 };
                let _ = unsafe { TrackMouseEvent(&mut t) };
                self.set_hover(on, true);
            }
        }
    }
    fn act(&self, i: usize) {
        let _ = unsafe { KillTimer(Some(self.strip), T_MENU) };
        let cmd = match i {
            CLOSE => SC_CLOSE,
            MINIMIZE => SC_MINIMIZE,
            _ if unsafe { IsZoomed(self.owner) }.as_bool() => SC_RESTORE,
            _ => SC_MAXIMIZE,
        };
        let _ = unsafe { PostMessageW(Some(self.owner), WM_SYSCOMMAND, WPARAM(cmd as usize), LPARAM(0)) };
    }
}

unsafe extern "system" fn strip_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // 탐색기에서만 여기로 마우스가 온다. 완전히 투명한 자리는 Windows가 아래 창으로 넘긴다.
        WM_NCHITTEST => {
            let on = guard(false, || unsafe { frame_of(h).is_some_and(|f| f.near(lp)) });
            LRESULT(if on { HTCLIENT } else { HTCAPTION } as isize)
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSELEAVE => {
            guard((), || unsafe {
                if let Some(f) = frame_of(h) {
                    f.mouse(h, msg, lp);
                }
            });
            LRESULT(0)
        }
        // 가려 둔 원래 단추 자리는 빈 제목 표시줄처럼 움직인다.
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK | WM_NCRBUTTONUP => {
            let owner = guard(None, || unsafe { frame_of(h).map(|f| f.owner) });
            if let Some(o) = owner {
                unsafe {
                    let _ = SetForegroundWindow(o);
                    SendMessageW(o, msg, Some(WPARAM(HTCAPTION as usize)), Some(lp));
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            guard((), || unsafe {
                if let Some(f) = frame_of(h) {
                    if wp.0 == T_FRESH {
                        f.moving = false;
                    }
                    if wp.0 == T_FRESH && f.fresh > 1 {
                        f.fresh -= 1;
                    } else {
                        let _ = KillTimer(Some(h), wp.0);
                    }
                    if wp.0 == T_MENU { f.ask_menu() } else { f.settle() }
                }
            });
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}

unsafe fn frame_of<'a>(strip: HWND) -> Option<&'a mut Frame> {
    unsafe { (GetWindowLongPtrW(strip, GWLP_USERDATA) as *mut Frame).as_mut() }
}

const BUTTON_CODES: [u32; 3] = [HTCLOSE, HTMINBUTTON, HTMAXBUTTON];
fn button(code: usize) -> Option<usize> {
    BUTTON_CODES.iter().position(|c| *c as usize == code)
}

unsafe extern "system" fn owner_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, data: usize) -> LRESULT {
    let frame = data as *mut Frame;
    let next = || unsafe { DefSubclassProc(h, msg, wp, lp) };
    if msg == message() {
        guard((), || unsafe {
            match wp.0 {
                DETACH => {
                    if (*frame).mode == Mode::Tabs {
                        xaml::restore();
                    }
                    detach(frame)
                }
                RECOLOR => {
                    (*frame).dark = lp.0 & 1 != 0;
                    if (*frame).mode == Mode::Tabs {
                        rules::DARK.store((*frame).dark, std::sync::atomic::Ordering::Relaxed);
                        xaml::reapply();
                    }
                    (*frame).update();
                    (*frame).later();
                }
                _ => {}
            }
        });
        // 같은 창에 붙은 아이콘 쪽도 받아야 한다.
        return next();
    }
    // 앱은 옮길 자리를 이미 확인했으므로, 묶어 옮기면서 한 번 더 묻는 것은 넘기지 않는다.
    if msg == WM_WINDOWPOSCHANGING && LEADING.get() == h {
        LEADING.set(HWND::default());
        return LRESULT(0);
    }
    if unsafe { (*frame).mode } == Mode::Cover {
        return unsafe { cover_proc(frame, h, msg, wp, lp) };
    }
    if unsafe { (*frame).mode } == Mode::Tabs && matches!(msg, WM_NCHITTEST | WM_NCMOUSEMOVE | WM_NCMOUSELEAVE | WM_MOUSELEAVE | WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK | WM_NCLBUTTONUP | WM_NCRBUTTONDOWN | WM_NCRBUTTONUP) {
        return next();
    }
    // DefSubclassProc가 도는 동안 같은 창의 메시지가 다시 들어올 수 있으므로, 그 사이에는 `frame`을 빌리지 않는다.
    match msg {
        WM_NCDESTROY => {
            guard((), || unsafe { detach(frame) });
            next()
        }
        WM_NCHITTEST => {
            // 띠 안쪽은 기본 처리에 묻지 않고 바로 답한다.
            if let Some(c) = guard(None, || unsafe { (*frame).code_at(lp) }) {
                return LRESULT(c as isize);
            }
            next()
        }
        // Windows는 표준 제목 표시줄의 위치를 창에 묻지 않고 스스로 판정하기도 한다. 그래서 wParam 대신 좌표로 단추를 찾는다.
        WM_NCMOUSEMOVE => {
            let near = guard(None, || unsafe {
                let near = (*frame).button_at(lp);
                if near.is_some() || (*frame).hover {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                    (*frame).set_hover(near, near.is_some());
                }
                near
            });
            // 단추 위 움직임을 기본 처리에 넘기면 Windows가 원래 단추를 덧그린다.
            if near.is_some() { LRESULT(0) } else { caption(h, msg, wp, lp) }
        }
        WM_NCMOUSELEAVE | WM_MOUSELEAVE => {
            guard((), || unsafe {
                (*frame).pressed = None;
                (*frame).set_hover(None, false);
            });
            next()
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
            let on = guard(None, || unsafe {
                let on = (*frame).button_at(lp);
                if on.is_some() {
                    (*frame).pressed = on;
                    (*frame).over = on;
                    (*frame).hover = true;
                    (*frame).update();
                }
                on
            });
            if on.is_some() { LRESULT(0) } else { caption(h, msg, wp, lp) }
        }
        WM_NCLBUTTONUP => {
            let on = guard(None, || unsafe {
                let (on, was) = ((*frame).button_at(lp), (*frame).pressed.take());
                (*frame).update();
                if let Some(i) = on.filter(|_| on == was) {
                    (*frame).act(i);
                }
                on
            });
            if on.is_some() { LRESULT(0) } else { caption(h, msg, wp, lp) }
        }
        WM_NCRBUTTONDOWN | WM_NCRBUTTONUP => caption(h, msg, wp, lp),
        WM_NCACTIVATE => {
            let r = next();
            guard((), || unsafe {
                (*frame).active = wp.0 != 0;
                (*frame).update();
            });
            r
        }
        WM_WINDOWPOSCHANGING => {
            let r = next();
            guard((), || unsafe { lead(frame, h, lp) });
            r
        }
        // 앱이 본문을 다시 그리는 동안 기다리지 않도록 띠부터 맞춘다. 최소화했다 돌아오는 중에는 본문 자리가 아직 정해지지 않아 방식은 판단하지 않는다.
        WM_WINDOWPOSCHANGED => {
            guard((), || unsafe { (*frame).sync() });
            let r = next();
            guard((), || unsafe { (*frame).update() });
            r
        }
        WM_SETTEXT | WM_STYLECHANGED | WM_DPICHANGED | WM_SHOWWINDOW | WM_DWMNCRENDERINGCHANGED | WM_THEMECHANGED | WM_SIZE => {
            let r = next();
            guard((), || unsafe { (*frame).update() });
            r
        }
        _ => next(),
    }
}

/// 화면이 곧 합성될 참이면 그 순간이 지나기를 잠깐(길어야 3ms) 기다린다. 창 둘을 옮기는 사이에 합성이 끼어들면 한 프레임이 어긋난다.
fn dodge() {
    let mut t = DWM_TIMING_INFO { cbSize: size_of::<DWM_TIMING_INFO>() as u32, ..Default::default() };
    let (mut now, mut freq) = (0i64, 0i64);
    unsafe {
        if DwmGetCompositionTimingInfo(HWND::default(), &mut t).is_err() || QueryPerformanceCounter(&mut now).is_err() || QueryPerformanceFrequency(&mut freq).is_err() {
            return;
        }
        let end = now + wait(now, t.qpcVBlank as i64, t.qpcRefreshPeriod as i64, freq);
        while now < end && QueryPerformanceCounter(&mut now).is_ok() {
            std::hint::spin_loop();
        }
    }
}
/// 다음 합성까지 한 주기의 1/7(적어도 1ms)보다 적게 남았으면 그만큼 기다린다.
fn wait(now: i64, sync: i64, period: i64, freq: i64) -> i64 {
    if period <= 0 {
        return 0;
    }
    let left = period - (now - sync).rem_euclid(period);
    if left < (period / 7).clamp(freq / 1000, freq * 3 / 1000) { left } else { 0 }
}

thread_local! {
    /// 띠와 묶어 옮기기 시작한 창
    static LEADING: std::cell::Cell<HWND> = const { std::cell::Cell::new(HWND(std::ptr::null_mut())) };
}
/// 창을 옮기기 직전에 창과 띠를 한 묶음으로 옮긴다. 따로 옮기면 그 사이에 화면이 그려져 띠가 늦게 따라온다.
/// 묶음을 옮기는 동안 같은 창의 메시지가 들어오므로, 그 전에 필요한 값을 모두 적어 둔다.
unsafe fn lead(frame: *mut Frame, h: HWND, lp: LPARAM) {
    unsafe {
        let p = &mut *(lp.0 as *mut WINDOWPOS);
        let mut w = RECT::default();
        if (*frame).inside.is_some() || (*frame).child || p.flags.0 & (SWP_NOMOVE | SWP_FRAMECHANGED | SWP_SHOWWINDOW | SWP_HIDEWINDOW).0 != 0 || GetWindowRect(h, &mut w).is_err() {
            return;
        }
        let (dx, dy) = (p.x - w.left, p.y - w.top);
        let sized = !p.flags.contains(SWP_NOSIZE) && (p.cx != w.right - w.left || p.cy != w.bottom - w.top);
        let shift = |r: RECT| RECT { left: r.left + dx, top: r.top + dy, right: r.right + dx, bottom: r.bottom + dy };
        // 다른 모니터로 넘어가면 배율이 바뀔 수 있어 Windows에 맡긴다.
        if (dx, dy) == (0, 0) || sized || IsIconic(h).as_bool() || MonitorFromRect(&shift(w), MONITOR_DEFAULTTONEAREST) != MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) {
            return;
        }
        let strip = (*frame).strip;
        let Some(to) = (*frame).shown.as_ref().map(|s| shift(s.2)) else { return };
        let keep = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        let Ok(d) = BeginDeferWindowPos(2) else { return };
        let Ok(d) = DeferWindowPos(d, h, None, p.x, p.y, 0, 0, keep | (p.flags & SWP_NOCOPYBITS)) else { return };
        let Ok(d) = DeferWindowPos(d, strip, None, to.left, to.top, 0, 0, keep) else { return };
        if let Some(s) = (*frame).shown.as_mut() {
            s.2 = to;
        }
        if let Some(b) = (*frame).buttons.as_mut() {
            b.0 = shift(b.0);
        }
        dodge();
        // 여기서 창이 없어질 수도 있으므로 뒤에는 `frame`을 쓰지 않는다.
        LEADING.set(h);
        let done = EndDeferWindowPos(d).is_ok();
        LEADING.set(HWND::default());
        if done {
            p.flags |= SWP_NOMOVE;
        }
    }
}

/// 보이지 않는 원래 단추 자리도 제목 표시줄처럼 움직이게 한다.
fn caption(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let hidden = button(wp.0).is_some() || wp.0 == HTSYSMENU as usize || wp.0 == HTHELP as usize;
    unsafe { DefSubclassProc(h, msg, if hidden { WPARAM(HTCAPTION as usize) } else { wp }, lp) }
}

/// 단추 자리의 마우스를 받는 자식 창. 메시지는 그대로 넘기고 마우스 위치만 본다.
unsafe extern "system" fn source_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, data: usize) -> LRESULT {
    guard((), || unsafe {
        let f = &mut *(data as *mut Frame);
        if msg == WM_NCDESTROY {
            f.follow(HWND::default());
        } else {
            f.track(h, msg, wp);
        }
    });
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

/// 단추 자리만 덮은 창. 모든 메시지를 앱에 그대로 넘기고, 보이는 상태만 따라간다.
unsafe fn cover_proc(frame: *mut Frame, h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY {
            guard((), || detach(frame));
            return DefSubclassProc(h, msg, wp, lp);
        }
        let before = (*frame).shown.as_ref().map(|s| s.2);
        let r = DefSubclassProc(h, msg, wp, lp);
        if msg == WM_WINDOWPOSCHANGING {
            guard((), || lead(frame, h, lp));
            return r;
        }
        guard((), || {
            let f = &mut *frame;
            match msg {
                WM_NCMOUSEMOVE | WM_NCMOUSELEAVE | WM_MOUSEMOVE | WM_MOUSELEAVE => f.track(h, msg, wp),
                WM_NCACTIVATE => {
                    f.active = wp.0 != 0;
                    f.update();
                    f.later();
                }
                WM_WINDOWPOSCHANGED => {
                    let p = &*(lp.0 as *const WINDOWPOS);
                    let moved = !p.flags.contains(SWP_NOMOVE) || !p.flags.contains(SWP_NOSIZE);
                    // 옮기거나 크기를 바꾸는 동안에는 오른쪽 위 모서리를 기준으로 따라가고, 멈추면 다시 찾는다.
                    if let (true, Some(_), Some((b, _))) = (moved, before, f.buttons.as_mut()) {
                        let mut w = RECT::default();
                        let ok = DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut w).cast(), size_of::<RECT>() as u32).is_ok() && !IsZoomed(h).as_bool();
                        if let (true, Some(w)) = (ok, seen(h, w)) {
                            let (dx, dy) = (w.right - 1 - b.right, w.top + 1 - b.top);
                            *b = RECT { left: b.left + dx, top: b.top + dy, right: b.right + dx, bottom: b.bottom + dy };
                        }
                    }
                    if moved {
                        (f.moving, f.fresh) = (true, f.fresh.max(2));
                        SetTimer(Some(f.strip), T_FRESH, 400, None);
                    }
                    f.update();
                    // 자리만 옮길 때는 단추 배치가 그대로라 다시 찾지 않는다. 끄는 도중에 찾으면 1~2픽셀씩 흔들린다.
                    if !moved || !p.flags.contains(SWP_NOSIZE) {
                        f.later();
                    }
                }
                WM_STYLECHANGED | WM_DPICHANGED | WM_SHOWWINDOW | WM_THEMECHANGED | WM_SETTINGCHANGE | WM_SETTEXT => f.later(),
                _ => {}
            }
        });
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rc(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }
    #[test]
    fn 합성_직전에만_잠깐_기다린다() {
        // 10MHz 시계, 144Hz 화면
        let (freq, p) = (10_000_000, 69_444);
        assert_eq!(wait(1_000_000, 1_000_000, p, freq), 0);
        assert_eq!(wait(1_000_000 + p - 5_000, 1_000_000, p, freq), 5_000);
        assert_eq!(wait(1_000_000 + 9 * p - 9_000, 1_000_000, p, freq), 9_000);
        assert_eq!(wait(1_000_000 + p - 20_000, 1_000_000, p, freq), 0);
        assert!(wait(1_000_000 + 999_000, 1_000_000, 1_000_000, freq) <= 30_000);
        assert_eq!(wait(5, 3, 0, freq), 0);
    }
    #[test]
    fn 배율을_모르는_창은_앱이_보는_좌표로_바꾼다() {
        let (real, seen) = (rc(180, 180, 1230, 810), rc(120, 120, 820, 540));
        assert_eq!(rescale(rc(180, 180, 1230, 810), &real, &seen), seen);
        assert_eq!(rescale(rc(195, 180, 1215, 795), &real, &seen), rc(130, 120, 810, 530));
        assert_eq!(rescale(rc(5, 6, 7, 8), &real, &real), rc(5, 6, 7, 8));
        assert_eq!(rescale(rc(5, 6, 7, 8), &rc(0, 0, 0, 0), &seen), rc(5, 6, 7, 8));
    }
}
