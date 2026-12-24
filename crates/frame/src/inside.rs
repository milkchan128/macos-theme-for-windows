//! 띠를 앱 창 자체의 합성 그림으로 붙인다. 창과 한 몸이라 옮기거나 최대화할 때 어긋나지 않는다.
//! 띠 창은 화면에서 숨기고(cloak) 그 그림만 빌려 쓰므로 그래픽 장치를 따로 만들지 않는다.
//! 앱의 본문 영역 안에만 나오므로 제목 표시줄까지 본문인 앱에만 쓴다.
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::LibraryLoader::*;
use windows::core::*;

pub struct Inside {
    strip: HWND,
    owner: HWND,
    dev: IDCompositionDevice,
    target: IDCompositionTarget,
    visual: IDCompositionVisual,
    /// 지금 보이는 자리(본문 기준). 숨겼으면 None.
    at: Option<(i32, i32)>,
}
impl Inside {
    /// 앱이 이미 맨 위 합성 자리를 쓰고 있으면 실패한다. 그때는 띠 창을 그대로 쓴다.
    pub fn new(owner: HWND, strip: HWND) -> Option<Self> {
        type Create = unsafe extern "system" fn(*mut core::ffi::c_void, *const GUID, *mut *mut core::ffi::c_void) -> HRESULT;
        unsafe {
            // 필요한 앱에서만 싣는다. 한번 실으면 앱이 끝날 때까지 둔다.
            let m = LoadLibraryExW(w!("dcomp.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            let create: Create = std::mem::transmute(GetProcAddress(m, s!("DCompositionCreateDevice"))?);
            let mut raw = std::ptr::null_mut();
            create(std::ptr::null_mut(), &IDCompositionDevice::IID, &mut raw).ok().ok()?;
            let dev = IDCompositionDevice::from_raw(raw);
            let target = dev.CreateTargetForHwnd(owner, true).ok()?;
            let visual = dev.CreateVisual().ok()?;
            visual.SetContent(&dev.CreateSurfaceFromHwnd(strip).ok()?).ok()?;
            cloak(strip, true).ok()?;
            Some(Self { strip, owner, dev, target, visual, at: None })
        }
    }
    /// 화면 좌표 `at`에 놓거나 숨긴다.
    pub fn place(&mut self, at: Option<(i32, i32)>) {
        let mut o = POINT::default();
        let _ = unsafe { ClientToScreen(self.owner, &mut o) };
        let at = at.map(|(x, y)| (x - o.x, y - o.y));
        if at == self.at {
            return;
        }
        unsafe {
            if let Some((x, y)) = at {
                let _ = self.visual.SetOffsetX2(x as f32);
                let _ = self.visual.SetOffsetY2(y as f32);
            }
            if at.is_some() != self.at.is_some() {
                let _ = if at.is_some() { self.target.SetRoot(&self.visual) } else { self.target.SetRoot(None) };
            }
            let _ = self.dev.Commit();
        }
        self.at = at;
    }
}
impl Drop for Inside {
    fn drop(&mut self) {
        unsafe {
            let _ = self.target.SetRoot(None);
            let _ = self.dev.Commit();
        }
        let _ = cloak(self.strip, false);
    }
}
fn cloak(h: HWND, on: bool) -> Result<()> {
    let on = BOOL::from(on);
    unsafe { DwmSetWindowAttribute(h, DWMWA_CLOAK, (&raw const on).cast(), 4) }
}
