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
/// 배경화면에서 화면의 `area`(0~1 비율: 왼쪽, 위, 오른쪽, 아래) 뒤에 놓이는 부분을 작고 흐리게 만든다.
/// GPU가 없거나 배터리 절약 모드라 Windows가 뒤 배경을 흐려 주지 못할 때 유리 뒤에 깐다. 투명 효과를 직접 껐으면 쓰지 않는다.
pub fn still(m: &Monitor, theme: &kit::theme::Theme, area: [f32; 4]) -> Option<kit::glass::Still> {
    if theme.clear || !kit::theme::transparency() {
        return None;
    }
    soft(m, area)
}
/// 화면 전체 크기의 흐린 배경화면. Launchpad가 바로 뜨도록 마지막 결과를 기억한다.
pub fn backdrop(m: &Monitor) -> Option<kit::glass::Still> {
    type Key = (Option<std::path::PathBuf>, Option<std::time::SystemTime>, Option<[u8; 3]>, RECT);
    static LAST: std::sync::Mutex<Option<(Key, kit::glass::Still)>> = std::sync::Mutex::new(None);
    let file = crate::state::wallpaper_path();
    let time = file.as_ref().and_then(|f| std::fs::metadata(f).ok()?.modified().ok());
    let key = (file, time, crate::state::wallpaper_color(), m.rect);
    let mut last = LAST.lock().unwrap();
    if last.as_ref().is_none_or(|l| l.0 != key) {
        *last = Some((key, soft(m, [0.0, 0.0, 1.0, 1.0])?));
    }
    last.as_ref().map(|l| l.1.clone())
}
fn soft(m: &Monitor, area: [f32; 4]) -> Option<kit::glass::Still> {
    let (w, h) = (192usize, (192 * (m.rect.bottom - m.rect.top) / m.width().max(1)).max(1) as usize);
    let px = match crate::state::wallpaper_path() {
        Some(f) => kit::image::cover(&f, w as u32, h as u32).ok()?,
        None => crate::state::wallpaper_color().map(|[r, g, b]| [b, g, r, 255].repeat(w * h))?,
    };
    let at = |v: f32, n: usize| ((v * n as f32) as usize).min(n - 1);
    let (l, t) = (at(area[0], w), at(area[1], h));
    let (r, b) = (at(area[2], w).max(l + 1), at(area[3], h).max(t + 1));
    Some(kit::glass::Still { px: soften(&px, w, h, [l, t, r, b]), w: (r - l) as u32, h: (b - t) as u32 })
}
/// `r`(왼쪽, 위, 오른쪽, 아래) 안을 상자 흐림 세 번으로 흐린다. 둘레의 픽셀도 섞는다.
fn soften(px: &[u8], w: usize, h: usize, r: [usize; 4]) -> Vec<u8> {
    const N: isize = 4;
    let mut a = px.to_vec();
    for _ in 0..3 {
        for (step, len, lines) in [(1isize, w, h), (w as isize, h, w)] {
            let src = a.clone();
            for line in 0..lines {
                let start = if step == 1 { line * w } else { line };
                for i in 0..len {
                    for c in 0..4 {
                        let sum: u32 = (-N..=N).map(|d| src[(start + (i as isize + d).clamp(0, len as isize - 1) as usize * step as usize) * 4 + c] as u32).sum();
                        a[(start + i * step as usize) * 4 + c] = (sum / (2 * N as u32 + 1)) as u8;
                    }
                }
            }
        }
    }
    (r[1]..r[3]).flat_map(|y| a[(y * w + r[0]) * 4..(y * w + r[2]) * 4].to_vec()).collect()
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
    fn 흐린_조각은_크기가_맞고_단색을_바꾸지_않는다() {
        let px = [10, 200, 90, 255].repeat(20 * 12);
        assert_eq!(super::soften(&px, 20, 12, [4, 8, 16, 12]), [10, 200, 90, 255].repeat(12 * 4));
    }
    #[test]
    fn 밝기는_검정_0_하양_1이다() {
        assert_eq!(super::luma(&[0, 0, 0, 255]), Some(0.0));
        assert!((super::luma(&[255; 8]).unwrap() - 1.0).abs() < 1e-4);
        assert_eq!(super::luma(&[]), None);
    }
}
