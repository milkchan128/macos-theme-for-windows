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

fn luma(px: &[u8]) -> Option<f32> {
    let n = px.len() / 4;
    let sum: f32 = px.as_chunks::<4>().0.iter().map(|p| p[2] as f32 * 0.2126 + p[1] as f32 * 0.7152 + p[0] as f32 * 0.0722).sum();
    (n > 0).then(|| sum / n as f32 / 255.0)
}
/// 화면의 한 부분이 얼마나 밝은지. 0은 검정, 1은 하양. 작게 줄여 평균만 내므로 화면 내용은 남지 않는다.
pub fn brightness(r: &RECT) -> Option<f32> {
    const N: i32 = 16;
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, N, N);
        let old = SelectObject(dc, HGDIOBJ(bmp.0));
        SetStretchBltMode(dc, HALFTONE);
        let ok = StretchBlt(dc, 0, 0, N, N, Some(screen), r.left, r.top, r.right - r.left, r.bottom - r.top, SRCCOPY).as_bool();
        SelectObject(dc, old);
        let mut px = vec![0u8; (N * N * 4) as usize];
        let mut i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: N, biHeight: -N, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let lines = GetDIBits(dc, bmp, 0, N as u32, Some(px.as_mut_ptr().cast()), &mut i, DIB_RGB_COLORS);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        (ok && lines == N).then(|| luma(&px)).flatten()
    }
}
/// 배경화면 맨 위 `height` DIP 줄의 밝기. 메뉴 막대 아래에는 늘 배경화면만 있으므로 화면 대신 그림 파일을 읽는다.
pub fn wallpaper_brightness(m: &Monitor, height: f32) -> Option<f32> {
    let Some(file) = crate::state::wallpaper_path() else {
        return crate::state::wallpaper_color().and_then(|[r, g, b]| luma(&[b, g, r, 255]));
    };
    let (w, h) = (160u32, (160 * (m.rect.bottom - m.rect.top) / m.width().max(1)).max(1) as u32);
    let px = kit::image::cover(&file, w, h).ok()?;
    let rows = ((height * m.scale) * h as f32 / (m.rect.bottom - m.rect.top) as f32).ceil().max(1.0) as usize;
    luma(&px[..(rows * w as usize * 4).min(px.len())])
}

#[cfg(test)]
mod tests {
    #[test]
    fn 밝기는_검정_0_하양_1이다() {
        assert_eq!(super::luma(&[0, 0, 0, 255]), Some(0.0));
        assert!((super::luma(&[255; 8]).unwrap() - 1.0).abs() < 1e-4);
        assert_eq!(super::luma(&[]), None);
    }
}
