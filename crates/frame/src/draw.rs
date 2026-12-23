//! 제목 표시줄 띠를 메모리 비트맵에 그린다. 다른 프로그램 안에서 돌기 때문에 GDI만 쓰고 가볍게 유지한다.
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::SystemParametersInfoForDpi;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const CLOSE: usize = 0;
pub const MINIMIZE: usize = 1;
pub const ZOOM: usize = 2;

/// 단추 중심의 x좌표(96DPI). 순서는 닫기, 최소화, 확대.
const CENTERS: [f32; 3] = [18.0, 38.0, 58.0];
const RADIUS: f32 = 6.0;
/// 제목이 단추와 겹치지 않게 비워 두는 폭
const RESERVED: f32 = 78.0;

#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Look {
    pub dark: bool,
    pub active: bool,
    pub hover: bool,
    pub pressed: Option<usize>,
    /// 최소화·최대화 단추가 없는 창은 회색으로 보여 준다.
    pub enabled: [bool; 3],
    pub maximized: bool,
}

/// 왼쪽에 모아 둔 단추의 중심
pub fn left_centers(scale: f32) -> [f32; 3] {
    CENTERS.map(|c| c * scale)
}
/// 띠 안의 `(x, y)`에 있는 단추. 손이 가기 쉽도록 보이는 원보다 넓게 잡는다.
pub fn hit(x: i32, y: i32, height: i32, scale: f32) -> Option<usize> {
    let (x, y) = (x as f32 / scale, y as f32 / scale);
    let mid = height as f32 / scale / 2.0;
    ((y - mid).abs() <= 11.0).then(|| CENTERS.iter().position(|c| (x - c).abs() <= 10.0)).flatten()
}

type Rgb = (f32, f32, f32);
fn rgb(v: u32) -> Rgb {
    (((v >> 16) & 255) as f32, ((v >> 8) & 255) as f32, (v & 255) as f32)
}

pub fn bar_color(look: Look) -> u32 {
    match (look.dark, look.active) {
        (false, true) => 0xF4F4F6,
        (false, false) => 0xFAFAFB,
        (true, true) => 0x2B2B2E,
        (true, false) => 0x242427,
    }
}

pub struct Strip {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    pub w: i32,
    pub h: i32,
}
impl Strip {
    pub fn new(w: i32, h: i32) -> Option<Self> {
        if w <= 0 || h <= 0 || w > 32768 || h > 1024 {
            return None;
        }
        unsafe {
            let dc = CreateCompatibleDC(None);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let old = SelectObject(dc, bitmap.into());
            Some(Self { dc, bitmap, old, bits: bits.cast(), w, h })
        }
    }
    fn pixels(&mut self) -> &mut [u32] {
        // DIB는 w×h 32비트 픽셀이고 이 구조체가 살아 있는 동안 유효하다.
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }
    /// `coverage`(0~1)만큼 색을 섞는다.
    fn blend(&mut self, x: i32, y: i32, c: Rgb, coverage: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || coverage <= 0.0 {
            return;
        }
        let i = (y * self.w + x) as usize;
        let Some(p) = self.pixels().get_mut(i) else { return };
        let (b, k) = (rgb(*p), coverage.min(1.0));
        let m = |a: f32, z: f32| (a + (z - a) * k).round() as u32;
        *p = (m((*p >> 24) as f32, 255.0) << 24) | (m(b.0, c.0) << 16) | (m(b.1, c.1) << 8) | m(b.2, c.2);
    }
    /// 거리 함수로 모양을 부드럽게 채운다. `d`는 모양 바깥으로 떨어진 픽셀 수.
    fn shape(&mut self, cx: f32, cy: f32, r: f32, c: Rgb, d: impl Fn(f32, f32) -> f32) {
        for y in (cy - r - 1.0).floor() as i32..=(cy + r + 1.0).ceil() as i32 {
            for x in (cx - r - 1.0).floor() as i32..=(cx + r + 1.0).ceil() as i32 {
                let k = 0.5 - d(x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                self.blend(x, y, c, k.clamp(0.0, 1.0));
            }
        }
    }

    /// 눈에 보이지 않지만 마우스는 받는 자리. 완전히 투명한 픽셀에서는 아래 창이 마우스를 받는다.
    pub fn touch(&mut self, r: (i32, i32, i32, i32)) {
        let (w, h) = (self.w, self.h);
        for y in r.1.max(0)..r.3.min(h) {
            for x in r.0.max(0)..r.2.min(w) {
                self.pixels()[(y * w + x) as usize] = 0x01000000;
            }
        }
    }
    pub fn fill_to(&mut self, x0: i32, x1: i32, bottom: i32, color: u32) {
        let w = self.w;
        for row in self.pixels().chunks_mut(w as usize).take(bottom.max(0) as usize) {
            for p in row.iter_mut().take(x1.max(0) as usize).skip(x0.max(0) as usize) {
                *p = 0xFF000000 | color;
            }
        }
    }
    pub fn fill(&mut self, x0: i32, x1: i32, color: u32) {
        let w = self.w;
        for row in self.pixels().chunks_mut(w as usize) {
            for p in row.iter_mut().take(x1.max(0) as usize).skip(x0.max(0) as usize) {
                *p = 0xFF000000 | color;
            }
        }
    }
    /// 표준 제목 표시줄 전체를 그린다.
    pub fn paint(&mut self, look: Look, title: &str, scale: f32) {
        self.fill(0, self.w, bar_color(look));
        self.title(look, title, scale);
        // GDI 글자는 알파를 0으로 남긴다.
        for p in self.pixels() {
            *p |= 0xFF000000;
        }
        self.lights(look, left_centers(scale), self.h as f32 / 2.0, scale);
    }
    /// 닫기, 최소화, 확대 단추를 `xs`에 그린다. 바탕은 먼저 칠해 두어야 한다.
    pub fn lights(&mut self, look: Look, xs: [f32; 3], cy: f32, scale: f32) {
        let colors = [(0xFF5F57, 0xE14942), (0xFEBC2E, 0xDFA023), (0x28C840, 0x1DAD2B)];
        for (i, (fill, line)) in colors.into_iter().enumerate() {
            let on = look.enabled[i] && (look.active || look.hover);
            let (mut fill, mut line) = if on { (rgb(fill), rgb(line)) } else if look.dark { (rgb(0x4E4E53), rgb(0x5A5A5F)) } else { (rgb(0xD5D5DA), rgb(0xC4C4C9)) };
            if on && look.pressed == Some(i) {
                let dim = |c: Rgb| (c.0 * 0.78, c.1 * 0.78, c.2 * 0.78);
                (fill, line) = (dim(fill), dim(line));
            }
            let (cx, r) = (xs[i], RADIUS * scale);
            if !cx.is_finite() {
                continue;
            }
            self.shape(cx, cy, r, line, |x, y| x.hypot(y) - r);
            let inner = r - 0.6 * scale;
            self.shape(cx, cy, inner, fill, |x, y| x.hypot(y) - inner);
            if on && look.hover {
                self.glyph(i, cx, cy, scale, look.maximized);
            }
        }
    }
    /// 창의 둥근 위쪽 모서리에 맞춰 바깥 픽셀을 투명하게 만든다.
    pub fn round_top(&mut self, r: f32, left: bool, right: bool) {
        let n = r.ceil() as i32;
        let (w, h) = (self.w, self.h);
        for y in 0..n.min(h) {
            for x in 0..n.min(w / 2) {
                let d = (r - x as f32 - 0.5).hypot(r - y as f32 - 0.5) - r;
                let k = (0.5 - d).clamp(0.0, 1.0);
                for px in [left.then_some(x), right.then_some(w - 1 - x)].into_iter().flatten() {
                    if let Some(p) = self.pixels().get_mut((y * w + px) as usize) {
                        let c = rgb(*p);
                        let m = |v: f32| (v * k).round() as u32;
                        *p = (m(255.0) << 24) | (m(c.0) << 16) | (m(c.1) << 8) | m(c.2);
                    }
                }
            }
        }
    }
    fn glyph(&mut self, i: usize, cx: f32, cy: f32, s: f32, maximized: bool) {
        let ink = [rgb(0x7D1A14), rgb(0x8A5A0A), rgb(0x0B5E17)][i];
        let half = 0.75 * s;
        // 선분까지의 거리
        let seg = move |ax: f32, ay: f32, bx: f32, by: f32| {
            move |x: f32, y: f32| {
                let (dx, dy) = (bx - ax, by - ay);
                let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                (x - ax - t * dx).hypot(y - ay - t * dy) - half
            }
        };
        let d = 2.4 * s;
        match i {
            CLOSE => {
                let (a, b) = (seg(-d, -d, d, d), seg(-d, d, d, -d));
                self.shape(cx, cy, 5.0 * s, ink, move |x, y| a(x, y).min(b(x, y)));
            }
            MINIMIZE => self.shape(cx, cy, 5.0 * s, ink, seg(-3.2 * s, 0.0, 3.2 * s, 0.0)),
            _ => {
                // 마주 보는 세모 두 개. 최대화된 창에서는 안쪽을 향한다.
                let e = 3.2 * s;
                let gap = 1.1 * s;
                self.shape(cx, cy, 5.0 * s, ink, move |x, y| {
                    let (x, y) = (x, -y);
                    let cut = (x - y).abs() / std::f32::consts::SQRT_2;
                    if maximized {
                        let k = 0.9 * s;
                        let a = (k - x).max(k + y).max((x - y) / std::f32::consts::SQRT_2 - e);
                        let b = (k + x).max(k - y).max((y - x) / std::f32::consts::SQRT_2 - e);
                        a.min(b)
                    } else {
                        (x.abs().max(y.abs()) - e).max(gap - cut)
                    }
                });
            }
        }
    }
    fn title(&mut self, look: Look, title: &str, scale: f32) {
        unsafe {
            let mut m = NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
            let dpi = (scale * 96.0).round() as u32;
            if SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, m.cbSize, Some((&raw mut m).cast()), 0, dpi).is_err() {
                return;
            }
            let mut lf = m.lfCaptionFont;
            lf.lfHeight = -(13.0 * scale).round() as i32;
            lf.lfWeight = 600;
            // 투명도가 없는 바탕이지만 회색조가 다른 화면의 글자와 잘 어울린다.
            lf.lfQuality = ANTIALIASED_QUALITY;
            let font = CreateFontIndirectW(&lf);
            let old = SelectObject(self.dc, font.into());
            SetBkMode(self.dc, TRANSPARENT);
            let ink = match (look.dark, look.active) {
                (false, true) => 0x262626,
                (false, false) => 0xA5A5A5,
                (true, true) => 0xE6E6E6,
                (true, false) => 0x7C7C7C,
            };
            SetTextColor(self.dc, COLORREF(ink));
            let mut text: Vec<u16> = title.encode_utf16().collect();
            let side = (RESERVED * scale) as i32;
            let mut size = SIZE::default();
            let _ = GetTextExtentPoint32W(self.dc, &text, &mut size);
            // 창 가운데에 두되, 길면 단추 오른쪽부터 남은 자리를 모두 쓴다.
            let mut r = if size.cx <= self.w - side * 2 {
                RECT { left: side, top: 0, right: self.w - side, bottom: self.h }
            } else {
                RECT { left: side, top: 0, right: self.w - (12.0 * scale) as i32, bottom: self.h }
            };
            if r.right > r.left {
                DrawTextW(self.dc, &mut text, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
            }
            SelectObject(self.dc, old);
            let _ = DeleteObject(font.into());
        }
    }
}
impl Drop for Strip {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 단추_위치를_배율에_맞춰_찾는다() {
        assert_eq!(hit(18, 15, 31, 1.0), Some(CLOSE));
        assert_eq!(hit(57, 23, 46, 1.5), Some(MINIMIZE));
        assert_eq!(hit(58, 15, 31, 1.0), Some(ZOOM));
        assert_eq!(hit(120, 15, 31, 1.0), None);
        assert_eq!(hit(18, 2, 31, 1.0), None);
    }
    #[test]
    fn 띠_전체를_불투명하게_채우고_단추_색을_칠한다() {
        let mut s = Strip::new(400, 31).unwrap();
        let look = Look { active: true, enabled: [true; 3], ..Default::default() };
        s.paint(look, "제목 Title", 1.0);
        let w = s.w;
        let px = s.pixels();
        assert!(px.iter().all(|p| p >> 24 == 0xFF));
        let at = |x: i32, y: i32| px[(y * w + x) as usize] & 0xFFFFFF;
        assert_eq!((at(18, 15), at(38, 15), at(58, 15)), (0xFF5F57, 0xFEBC2E, 0x28C840));
        assert_eq!(at(390, 4), 0xF4F4F6);
    }
    #[test]
    fn 말도_안_되는_크기는_거절한다() {
        assert!(Strip::new(0, 31).is_none() && Strip::new(100_000, 31).is_none());
    }
}
