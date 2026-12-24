//! 다른 앱의 트레이 아이콘을 메뉴 막대로 가져온다.
//! 같은 이름의 창을 앞에 세워 `Shell_NotifyIcon` 메시지를 먼저 받고, 원래 트레이에도 그대로 넘긴다.
use crate::apps::{self, Pixels};
use crate::shell;
use kit::window::{Handler, Spec, Window};
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::Graphics::Gdi::*;
use kit::windows::Win32::System::DataExchange::COPYDATASTRUCT;
use kit::windows::Win32::UI::Shell::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use std::cell::RefCell;
use std::rc::{Rc, Weak};

pub const TITLE: &str = "macos-theme-tray";
const SIGNATURE: u32 = 0x3475_3423;

/// 보내는 쪽이 32비트든 64비트든 항상 이 32비트 배치로 온다.
#[repr(C)]
#[derive(Clone, Copy)]
struct Wire {
    signature: u32,
    message: u32,
    size: u32,
    hwnd: u32,
    uid: u32,
    flags: u32,
    callback: u32,
    hicon: u32,
    tip: [u16; 128],
    state: u32,
    state_mask: u32,
    info: [u16; 256],
    version: u32,
    info_title: [u16; 64],
    info_flags: u32,
    guid: [u8; 16],
    balloon_icon: u32,
}

#[derive(Clone)]
pub struct TrayIcon {
    pub hwnd: HWND,
    pub uid: u32,
    guid: Option<[u8; 16]>,
    callback: u32,
    pub image: Option<Rc<Pixels>>,
    pub tip: String,
    version: u32,
    pub hidden: bool,
    /// 그림이 바뀔 때마다 올라가는 번호
    pub revision: u32,
}

pub struct Tray {
    window: Window,
    icons: RefCell<Vec<TrayIcon>>,
}

fn text(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}
fn handle(v: u32) -> *mut core::ffi::c_void {
    v as i32 as isize as *mut _
}

/// 짧은 구조체를 보내는 옛 앱도 있으므로, 온 만큼만 복사하고 나머지는 0으로 둔다.
fn parse(bytes: &[u8]) -> Option<Wire> {
    if bytes.len() < 32 {
        return None;
    }
    let mut w: Wire = unsafe { std::mem::zeroed() };
    let n = bytes.len().min(size_of::<Wire>());
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), (&raw mut w).cast(), n) };
    (w.signature == SIGNATURE).then_some(w)
}

impl Tray {
    pub fn new() -> Result<Rc<Self>> {
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let tray = Rc::new_cyclic(|me: &Weak<Tray>| Tray {
            window: Window::new(
                Spec {
                    class: "Shell_TrayWnd",
                    title: TITLE,
                    ex: WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                    style: WS_POPUP | WS_CLIPCHILDREN,
                    rect: RECT { left: 0, top: h, right: w, bottom: h + 1 },
                    parent: None,
                    visual: false,
                },
                me.clone(),
            )
            .expect("트레이 창"),
            icons: RefCell::new(vec![]),
        });
        // 일부 앱은 이 자식 창이 있어야 트레이가 있다고 본다.
        unsafe {
            let _ = CreateWindowExW(Default::default(), w!("Static"), w!("TrayNotifyWnd"), WS_CHILD, 0, 0, 0, 0, Some(tray.window.hwnd), None, None, None);
        }
        tray.raise();
        Ok(tray)
    }
    /// 메시지는 Z순서에서 앞선 창이 받으므로 탐색기의 트레이보다 앞에 둔다.
    pub fn raise(&self) {
        unsafe {
            let _ = SetWindowPos(self.window.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
    /// 탐색기가 자기 트레이를 앞으로 올렸으면 되돌린다. 바로잡았으면 true.
    pub fn keep_front(&self) -> bool {
        let front = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.unwrap_or_default();
        let lost = front != self.window.hwnd;
        if lost {
            for h in crate::taskbar::native() {
                let _ = unsafe { SetWindowPos(h, Some(HWND_NOTOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) };
            }
            self.raise();
        }
        lost
    }
    /// 이미 실행 중인 앱에 아이콘을 다시 등록하라고 알린다.
    pub fn announce(&self) {
        unsafe {
            let m = RegisterWindowMessageW(w!("TaskbarCreated"));
            let _ = SendNotifyMessageW(HWND_BROADCAST, m, WPARAM(0), LPARAM(0));
        }
    }
    pub fn icons(&self) -> Vec<TrayIcon> {
        let mut v = self.icons.borrow_mut();
        // 인사 없이 종료된 앱의 아이콘을 치운다.
        v.retain(|i| unsafe { IsWindow(Some(i.hwnd)) }.as_bool());
        v.iter().filter(|i| !i.hidden && i.image.is_some()).cloned().collect()
    }

    fn find(&self, w: &Wire) -> Option<usize> {
        let guid = (w.flags & NIF_GUID.0 != 0).then_some(w.guid);
        let hwnd = HWND(handle(w.hwnd));
        self.icons.borrow().iter().position(|i| match (guid, i.guid) {
            (Some(a), Some(b)) => a == b,
            _ => i.hwnd == hwnd && i.uid == w.uid,
        })
    }

    fn receive(&self, w: &Wire) {
        let at = self.find(w);
        let mut icons = self.icons.borrow_mut();
        match NOTIFY_ICON_MESSAGE(w.message) {
            NIM_ADD | NIM_MODIFY => {
                let i = match at {
                    Some(i) => i,
                    None => {
                        let hwnd = HWND(handle(w.hwnd));
                        let exe = apps::identity(hwnd).exe.and_then(|e| e.rsplit('\\').next().map(|s| s.to_lowercase())).unwrap_or_default();
                        // 볼륨·네트워크처럼 메뉴 막대가 직접 그리는 항목은 탐색기 것을 쓰지 않는다.
                        if exe == "explorer.exe" {
                            return;
                        }
                        icons.push(TrayIcon {
                            hwnd,
                            uid: w.uid,
                            guid: (w.flags & NIF_GUID.0 != 0).then_some(w.guid),
                            callback: 0,
                            image: None,
                            tip: String::new(),
                            version: 0,
                            hidden: false,
                            revision: 0,
                        });
                        icons.len() - 1
                    }
                };
                let icon = &mut icons[i];
                if w.flags & NIF_MESSAGE.0 != 0 {
                    icon.callback = w.callback;
                }
                if w.flags & NIF_ICON.0 != 0 {
                    icon.image = icon_pixels(HICON(handle(w.hicon))).map(Rc::new);
                    icon.revision += 1;
                }
                if w.flags & NIF_TIP.0 != 0 {
                    icon.tip = text(&{ w.tip });
                }
                if w.flags & NIF_STATE.0 != 0 && w.state_mask & NIS_HIDDEN.0 != 0 {
                    icon.hidden = w.state & NIS_HIDDEN.0 != 0;
                }
            }
            NIM_DELETE => {
                if let Some(i) = at {
                    icons.remove(i);
                }
            }
            NIM_SETVERSION => {
                if let Some(i) = at {
                    icons[i].version = w.version;
                }
                return;
            }
            _ => return,
        }
        drop(icons);
        shell::bars_dirty();
    }
}

fn icon_pixels(icon: HICON) -> Option<Pixels> {
    const N: i32 = 32;
    if icon.is_invalid() {
        return None;
    }
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: N, biHeight: -N, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(Some(screen), &bi, DIB_RGB_COLORS, &mut bits, None, 0);
        ReleaseDC(None, screen);
        let mut out = None;
        if let Ok(bmp) = bmp {
            let old = SelectObject(dc, HGDIOBJ(bmp.0));
            if DrawIconEx(dc, 0, 0, icon, N, N, 0, None, DI_NORMAL).is_ok() {
                out = apps::bitmap_pixels(bmp);
            }
            SelectObject(dc, old);
            let _ = DeleteObject(HGDIOBJ(bmp.0));
        }
        let _ = DeleteDC(dc);
        out
    }
}

impl TrayIcon {
    fn send(&self, msg: u32, at: POINT) {
        let (wp, lp) = if self.version >= 4 {
            (((at.y as u16 as usize) << 16) | at.x as u16 as usize, ((self.uid as isize) << 16) | msg as isize)
        } else {
            (self.uid as usize, msg as isize)
        };
        unsafe {
            let _ = SendNotifyMessageW(self.hwnd, self.callback, WPARAM(wp), LPARAM(lp));
        }
    }
    pub fn click(&self, right: bool, double: bool, at: POINT) {
        unsafe {
            // 메뉴를 띄운 앱이 앞으로 나올 수 있어야 바깥을 눌렀을 때 메뉴가 닫힌다.
            let _ = AllowSetForegroundWindow(apps::pid(self.hwnd));
        }
        if right {
            self.send(WM_RBUTTONDOWN, at);
            self.send(WM_RBUTTONUP, at);
            if self.version >= 3 {
                self.send(WM_CONTEXTMENU, at);
            }
        } else if double {
            self.send(WM_LBUTTONDBLCLK, at);
            self.send(WM_LBUTTONUP, at);
        } else {
            self.send(WM_LBUTTONDOWN, at);
            self.send(WM_LBUTTONUP, at);
            if self.version >= 3 {
                self.send(NIN_SELECT, at);
            }
        }
    }
}

impl Handler for Tray {
    fn message(&self, _: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        if msg == WM_COPYDATA {
            let d = unsafe { &*(lp.0 as *const COPYDATASTRUCT) };
            if d.dwData == 1 && !d.lpData.is_null() {
                let bytes = unsafe { std::slice::from_raw_parts(d.lpData.cast::<u8>(), d.cbData as usize) };
                if let Some(w) = parse(bytes) {
                    self.receive(&w);
                }
            }
        }
        // 작업 표시줄에 묻는 나머지 메시지는 탐색기가 답하게 한다.
        if (msg == WM_COPYDATA || msg >= WM_USER)
            && let Some(real) = crate::taskbar::native().first() {
                // 기다리지 않고 보낸 메시지는 넘길 때도 기다리지 않는다. 탐색기가 시작하면서 자기에게 부친 메시지를
                // SendMessage로 넘기면, 탐색기는 그 안에서 COM을 부르지 못해(RPC_E_CANTCALLOUT_ININPUTSYNCCALL) 죽는다.
                if unsafe { InSendMessageEx(None) } & ISMEX_SEND == 0 {
                    let _ = unsafe { PostMessageW(Some(*real), msg, wp, lp) };
                    return Some(LRESULT(0));
                }
                let mut r = 0usize;
                unsafe { SendMessageTimeoutW(*real, msg, wp, lp, SMTO_ABORTIFHUNG, 1000, Some(&mut r)) };
                return Some(LRESULT(r as isize));
            }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 전송_형식의_크기가_맞다() {
        // 서명 4 + 명령 4 + 32비트 NOTIFYICONDATAW 956바이트
        assert_eq!(size_of::<Wire>(), 964);
    }
    #[test]
    fn 짧은_메시지와_잘못된_서명을_거른다() {
        assert!(parse(&[0; 16]).is_none());
        assert!(parse(&[0; 964]).is_none());
        let mut b = SIGNATURE.to_le_bytes().to_vec();
        b.resize(200, 0);
        b[16] = 7;
        assert_eq!(parse(&b).unwrap().uid, 7);
    }
}
