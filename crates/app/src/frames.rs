//! 일반 앱 창에 신호등 단추를 입힌다. 창이 뜰 때 그 창의 스레드에만 잠깐 훅을 걸어 DLL을 넣고, 붙은 뒤에는 바로 푼다.
//! 전역 훅을 쓰지 않으므로 규칙에서 뺀 프로그램에는 DLL이 전혀 들어가지 않는다.
use crate::{apps, policy, shell};
use kit::config::Config;
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::System::Diagnostics::Debug::*;
use kit::windows::Win32::System::LibraryLoader::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use kit::{LogErr, paths};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const DLL: &str = "macos-theme-frame.dll";
pub const NAMED: &str = "macos-theme-frame-";
/// DLL과 약속한 메시지. wParam: 1 붙이기, 2 떼기, 3 색 갱신. lParam: 비트 0 어두운 모드, 1 파일 탐색기, 2 단추 자리만 덮기
const MESSAGE: PCWSTR = w!("macos-theme.Frame.1");

/// 실제로 넣을 DLL. 이전 DLL을 아직 물고 있는 프로그램에서 새 DLL과 섞이면 엉뚱한 주소가 불리므로, 내용이 다르면 이름도 다르게 쓴다.
/// 설치하지 않고 실행할 때는 이름을 바꾼 사본이 없어 원래 파일을 쓴다.
pub fn named(dir: &Path) -> Option<PathBuf> {
    let hash = kit::sign::sha256(&std::fs::read(dir.join(DLL)).ok()?).ok()?;
    Some(dir.join(format!("{}{}.dll", NAMED, kit::sign::to_hex(&hash[..6]))))
}
fn file(dir: &Path) -> PathBuf {
    named(dir).filter(|p| p.exists()).unwrap_or_else(|| dir.join(DLL))
}

pub struct Frames {
    module: HMODULE,
    hook: HOOKPROC,
    message: u32,
    pending: RefCell<Vec<(HWND, HHOOK, Instant)>>,
    attached: RefCell<HashSet<isize>>,
    /// 아직 제목 표시줄을 만들지 못한 창과 확인한 횟수
    later: RefCell<Vec<(HWND, u8)>>,
    excluded: Vec<String>,
    /// (일반 앱, 파일 탐색기)
    on: (bool, bool),
    look: Cell<LPARAM>,
}

/// 이 PC의 모든 창에서 신호등을 뗀다. 셸이 비정상 종료한 뒤에도 쓸 수 있도록 목록에 기대지 않는다.
pub fn release() {
    unsafe extern "system" fn each(w: HWND, m: LPARAM) -> BOOL {
        let _ = unsafe { PostMessageW(Some(w), m.0 as u32, WPARAM(2), LPARAM(0)) };
        true.into()
    }
    let _ = unsafe { EnumWindows(Some(each), LPARAM(RegisterWindowMessageW(MESSAGE) as isize)) };
}

impl Frames {
    /// 설정에서 껐거나 확인하지 않은 Windows 빌드면 None.
    pub fn start(cfg: &Config, dark: bool) -> Option<Self> {
        if !cfg.titlebars && !cfg.explorer {
            return None;
        }
        if !policy::verified() {
            kit::log(&format!("확인하지 않은 Windows 빌드({})라 제목 표시줄은 바꾸지 않습니다", policy::build()));
            return None;
        }
        policy::forget();
        unsafe {
            // 싣지 못했을 때 Windows가 오류 창을 띄워 셸을 멈추게 하지 않는다.
            let mut old = THREAD_ERROR_MODE::default();
            let _ = SetThreadErrorMode(SEM_FAILCRITICALERRORS, Some(&mut old));
            let module = LoadLibraryW(&HSTRING::from(file(&paths::exe_dir()).as_os_str())).log("제목 표시줄 DLL");
            let _ = SetThreadErrorMode(old, None);
            let module = module?;
            let hook: HOOKPROC = std::mem::transmute(GetProcAddress(module, s!("frame_hook")));
            hook?;
            Some(Self {
                module,
                hook,
                message: RegisterWindowMessageW(MESSAGE),
                pending: Default::default(),
                attached: Default::default(),
                later: Default::default(),
                excluded: cfg.titlebar_exclude.clone(),
                on: (cfg.titlebars, cfg.explorer),
                look: Cell::new(LPARAM(dark as isize)),
            })
        }
    }
    pub fn all(&self) {
        for w in apps::windows() {
            self.consider(w);
        }
    }
    /// 새로 보인 창. 메시지는 비동기로 보내므로 멈춘 프로그램이 있어도 셸이 기다리지 않는다.
    pub fn consider(&self, w: HWND) {
        self.attempt(w, 0);
    }
    /// 창이 뜬 직후에는 단추가 아직 없는 앱이 많아 조금 뒤에 다시 본다.
    pub fn retry(&self) {
        for (w, n) in self.later.take() {
            self.attempt(w, n);
        }
    }
    fn attempt(&self, w: HWND, tried: u8) {
        self.expire();
        if self.attached.borrow().contains(&(w.0 as isize)) || self.pending.borrow().iter().any(|p| p.0 == w) {
            return;
        }
        let explorer = self.on.1 && apps::class_name(w) == "CabinetWClass";
        let standard = !explorer && standard_frame(w);
        // 앱이 창 단추 자리를 알려 주는지는 들어가기 전에 밖에서 먼저 물어본다.
        if !explorer && !(self.on.0 && (standard || has_buttons(w))) {
            let mut later = self.later.borrow_mut();
            if self.on.0 && tried < 6 && apps::is_app_window(w) && !later.iter().any(|l| l.0 == w) {
                later.push((w, tried + 1));
                // 느린 PC에서는 창이 다 뜨기까지 오래 걸리므로 간격을 늘려 가며 15초쯤 지켜본다.
                unsafe { SetTimer(shell::hub(), shell::T_FRAMES, 700 * (tried as u32 + 1), None) };
            }
            return;
        }
        let Some(exe) = apps::identity(w).exe else { return };
        let ok = if explorer { policy::is_explorer(&exe) } else { policy::allowed(&exe, &self.excluded) };
        if !ok || policy::paused() {
            return;
        }
        unsafe {
            let thread = GetWindowThreadProcessId(w, None);
            // 권한이 더 높거나 비트 수가 다른 프로그램은 여기서 실패하고, 그대로 둔다.
            let Ok(h) = SetWindowsHookExW(WH_GETMESSAGE, self.hook, Some(HINSTANCE(self.module.0)), thread) else { return };
            self.pending.borrow_mut().push((w, h, Instant::now()));
            let _ = PostMessageW(Some(w), self.message, WPARAM(1), LPARAM(self.look.get().0 | ((explorer as isize) << 1) | (((!explorer && !standard) as isize) << 2)));
        }
    }
    /// DLL이 창에 붙었다고 알려 왔다.
    pub fn done(&self, w: HWND) {
        self.attached.borrow_mut().insert(w.0 as isize);
        self.unhook(|p| p.0 == w);
    }
    pub fn gone(&self, w: HWND) {
        self.attached.borrow_mut().remove(&(w.0 as isize));
        self.unhook(|p| p.0 == w);
    }
    fn expire(&self) {
        self.unhook(|p| p.2.elapsed() > Duration::from_secs(5));
    }
    fn unhook(&self, which: impl Fn(&(HWND, HHOOK, Instant)) -> bool) {
        self.pending.borrow_mut().retain(|p| {
            let out = which(p);
            if out {
                let _ = unsafe { UnhookWindowsHookEx(p.1) };
            }
            !out
        });
    }
    pub fn same(&self, cfg: &Config) -> bool {
        self.on == (cfg.titlebars, cfg.explorer) && cfg.titlebar_exclude == self.excluded
    }
    pub fn recolor(&self, dark: bool) {
        let look = LPARAM(dark as isize);
        if self.look.replace(look) == look {
            return;
        }
        for w in self.attached.borrow().iter() {
            unsafe {
                let _ = PostMessageW(Some(HWND(*w as _)), self.message, WPARAM(3), look);
            }
        }
    }
}
impl Drop for Frames {
    fn drop(&mut self) {
        self.unhook(|_| true);
        let _ = unsafe { FreeLibrary(self.module) };
    }
}

/// Windows가 그려 주는 표준 제목 표시줄을 쓰는 창인지. 직접 그리는 앱(브라우저, 최신 앱)은 건드리지 않는다.
fn standard_frame(w: HWND) -> bool {
    unsafe {
        let style = WINDOW_STYLE(GetWindowLongPtrW(w, GWL_STYLE) as u32);
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(w, GWL_EXSTYLE) as u32);
        if style & WS_CAPTION != WS_CAPTION || !style.contains(WS_SYSMENU) || style.contains(WS_CHILD) || ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_LAYOUTRTL) || IsIconic(w).as_bool() {
            return false;
        }
        let (mut r, mut p) = (RECT::default(), POINT::default());
        if GetWindowRect(w, &mut r).is_err() || !kit::windows::Win32::Graphics::Gdi::ClientToScreen(w, &mut p).as_bool() {
            return false;
        }
        let dpi = kit::windows::Win32::UI::HiDpi::GetDpiForWindow(w);
        let caption = kit::windows::Win32::UI::HiDpi::GetSystemMetricsForDpi(SM_CYCAPTION, dpi);
        p.y - r.top >= caption && apps::pid(w) != std::process::id() && w != shell::hub().unwrap_or_default()
    }
}

/// 제목 표시줄을 직접 그리지만 창 단추가 어디인지 Windows에 알려 주는 앱인지 본다.
fn has_buttons(w: HWND) -> bool {
    unsafe {
        let style = WINDOW_STYLE(GetWindowLongPtrW(w, GWL_STYLE) as u32);
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(w, GWL_EXSTYLE) as u32);
        if !style.contains(WS_THICKFRAME) || style.contains(WS_CHILD) || ex.contains(WS_EX_TOOLWINDOW) || IsIconic(w).as_bool() || apps::pid(w) == std::process::id() {
            return false;
        }
        let mut r = RECT::default();
        if GetWindowRect(w, &mut r).is_err() {
            return false;
        }
        let s = kit::windows::Win32::UI::HiDpi::GetDpiForWindow(w).max(96) as f32 / 96.0;
        let (x, y) = (r.right - (30.0 * s) as i32, r.top + (16.0 * s) as i32);
        let close = |h: HWND| {
            let mut hit = 0usize;
            let lp = LPARAM(((y as u16 as u32) << 16 | x as u16 as u32) as isize);
            SendMessageTimeoutW(h, WM_NCHITTEST, WPARAM(0), lp, SMTO_ABORTIFHUNG | SMTO_BLOCK, 60, Some(&mut hit));
            hit == HTCLOSE as usize
        };
        if close(w) {
            return true;
        }
        // 마우스를 자식 창이 받는 앱
        let mut p = POINT { x, y };
        let _ = kit::windows::Win32::Graphics::Gdi::ScreenToClient(w, &mut p);
        let child = ChildWindowFromPointEx(w, p, CWP_SKIPINVISIBLE | CWP_SKIPDISABLED | CWP_SKIPTRANSPARENT);
        !child.is_invalid() && child != w && close(child)
    }
}
