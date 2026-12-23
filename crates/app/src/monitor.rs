use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::Graphics::Gdi::*;
use kit::windows::Win32::UI::HiDpi::*;
use kit::windows::core::BOOL;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Monitor {
    pub handle: HMONITOR,
    pub rect: RECT,
    pub work: RECT,
    pub primary: bool,
    pub scale: f32,
}
impl Monitor {
    pub fn width(&self) -> i32 {
        self.rect.right - self.rect.left
    }
    pub fn from(handle: HMONITOR) -> Option<Self> {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let (mut x, mut y) = (96, 96);
        unsafe {
            if !GetMonitorInfoW(handle, &mut i).as_bool() {
                return None;
            }
            let _ = GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        }
        Some(Self { handle, rect: i.rcMonitor, work: i.rcWork, primary: i.dwFlags & 1 != 0, scale: x as f32 / 96.0 })
    }
    /// 주 모니터가 맨 앞에 온다.
    pub fn all() -> Vec<Self> {
        unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> BOOL {
            if let Some(m) = Monitor::from(m) {
                unsafe { (*(lp.0 as *mut Vec<Monitor>)).push(m) };
            }
            true.into()
        }
        let mut v: Vec<Self> = vec![];
        let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM((&raw mut v) as isize)) };
        v.sort_by_key(|m| !m.primary);
        v
    }
}
