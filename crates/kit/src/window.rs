//! Composition 내용을 올리는 최소 창 래퍼.
use crate::gfx::gfx;
use std::rc::{Rc, Weak};
use windows::UI::Composition::ContainerVisual;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;
use windows_numerics::Vector3;

pub trait Handler {
    /// 처리했으면 `Some`. `None`이면 기본 동작으로 넘어간다.
    fn message(&self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT>;
}

pub struct Window {
    pub hwnd: HWND,
    /// 이 아래는 모두 DIP 좌표계다.
    pub root: ContainerVisual,
    _target: Option<DesktopWindowTarget>,
}

pub fn hinst() -> HINSTANCE {
    unsafe { GetModuleHandleW(None) }.map(|m| HINSTANCE(m.0)).unwrap_or_default()
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            let cs = &*(lp.0 as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
        }
        let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Weak<dyn Handler>;
        if msg == WM_NCDESTROY && !p.is_null() {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(p.cast_mut()));
        } else if let Some(r) = p.as_ref().and_then(Weak::upgrade).and_then(|h| h.message(hwnd, msg, wp, lp)) {
            return r;
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

pub struct Spec<'a> {
    pub class: &'a str,
    pub title: &'a str,
    pub ex: WINDOW_EX_STYLE,
    pub style: WINDOW_STYLE,
    pub rect: RECT,
    pub parent: Option<HWND>,
    /// false면 입력만 받는 보이지 않는 창.
    pub visual: bool,
}

impl Window {
    pub fn new(spec: Spec, handler: Weak<dyn Handler>) -> Result<Self> {
        unsafe {
            let class = HSTRING::from(spec.class);
            // 이미 등록된 이름이면 실패하는데, 같은 절차를 쓰므로 무시해도 된다.
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: CS_DBLCLKS,
                lpfnWndProc: Some(wndproc),
                hInstance: hinst(),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                hIcon: LoadIconW(Some(hinst()), PCWSTR(1 as _)).unwrap_or_default(),
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            });
            let r = spec.rect;
            let hwnd = CreateWindowExW(
                spec.ex | WS_EX_NOREDIRECTIONBITMAP,
                &class,
                &HSTRING::from(spec.title),
                spec.style,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                spec.parent,
                None,
                Some(hinst()),
                Some(Box::into_raw(Box::new(handler)).cast()),
            )?;
            let root = gfx().container()?;
            let target = if spec.visual {
                let on = BOOL(1);
                DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, (&raw const on).cast(), 4)?;
                let t = gfx().compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, true)?;
                t.SetRoot(&root)?;
                Some(t)
            } else {
                None
            };
            let w = Self { hwnd, root, _target: target };
            w.rescale()?;
            Ok(w)
        }
    }
    pub fn scale(&self) -> f32 {
        unsafe { GetDpiForWindow(self.hwnd) as f32 / 96.0 }
    }
    /// 모니터 배율이 바뀌었을 때 DIP 좌표계를 다시 맞춘다.
    pub fn rescale(&self) -> Result<()> {
        let s = self.scale();
        self.root.SetScale(Vector3 { x: s, y: s, z: 1.0 })
    }
    /// 화면 픽셀 좌표로 옮긴다.
    pub fn place(&self, x: i32, y: i32, w: i32, h: i32, above: Option<HWND>) {
        unsafe {
            let _ = SetWindowPos(self.hwnd, above, x, y, w, h, SWP_NOACTIVATE | if above.is_none() { SWP_NOZORDER } else { Default::default() });
        }
    }
    pub fn show(&self, on: bool) {
        unsafe {
            let _ = ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// `Rc<T>`를 창 처리기용 약한 참조로 바꾼다.
pub fn weak<T: Handler + 'static>(rc: &Rc<T>) -> Weak<dyn Handler> {
    let w: Weak<T> = Rc::downgrade(rc);
    w
}

/// 마우스 메시지의 클라이언트 좌표(픽셀).
pub fn point(lp: LPARAM) -> (i32, i32) {
    ((lp.0 & 0xFFFF) as i16 as i32, ((lp.0 >> 16) & 0xFFFF) as i16 as i32)
}

pub fn run_loop() {
    let mut m = MSG::default();
    unsafe {
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}
