//! 글꼴 선택과 텍스트 배치.
use crate::gfx::{Canvas, Rgba, gfx};
use std::cell::RefCell;
use windows::UI::Composition::SpriteVisual;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::*;
use windows_numerics::Vector2;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Weight {
    Regular,
    Medium,
    Semibold,
    Bold,
}
impl Weight {
    fn dwrite(self) -> DWRITE_FONT_WEIGHT {
        DWRITE_FONT_WEIGHT(match self {
            Self::Regular => 400,
            Self::Medium => 500,
            Self::Semibold => 600,
            Self::Bold => 700,
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

struct Fonts {
    /// None이면 시스템 글꼴 모음을 쓴다.
    collection: Option<IDWriteFontCollection>,
    /// (굵기, 글꼴 이름). 굵기별로 이름이 나뉜 글꼴도 다룬다.
    names: [(Weight, String); 4],
}

thread_local! {
    static FONTS: RefCell<Option<Fonts>> = const { RefCell::new(None) };
    static FONT_DATA: RefCell<Vec<Vec<u8>>> = const { RefCell::new(vec![]) };
}

/// 설치 프로그램처럼 글꼴 파일이 옆에 없을 때 메모리에서 바로 쓴다. 지정하지 않으면 실행 파일 옆 `fonts`를 읽는다.
pub fn set_font_data(files: Vec<Vec<u8>>) {
    FONT_DATA.set(files);
    FONTS.set(None);
}

pub fn has_family(name: &str) -> bool {
    unsafe {
        let mut col = None;
        let _ = gfx().dwrite.cast::<IDWriteFactory>().and_then(|f| f.GetSystemFontCollection(&mut col, false));
        let (mut i, mut found) = (0, BOOL(0));
        col.is_some_and(|c: IDWriteFontCollection| c.FindFamilyName(&HSTRING::from(name), &mut i, &mut found).is_ok() && found.as_bool())
    }
}

/// 이 PC에 있는 Apple SD Gothic Neo의 굵기별 글꼴 이름. 배포본마다 이름 규칙이 달라 둘 다 확인한다.
pub fn apple_family() -> Option<[(Weight, String); 4]> {
    use Weight::*;
    let same = |n: &str| [Regular, Medium, Semibold, Bold].map(|w| (w, n.to_string()));
    for n in ["Apple SD Gothic Neo", "AppleSDGothicNeo"] {
        if has_family(n) {
            return Some(same(n));
        }
    }
    let first = |c: &[&str]| c.iter().map(|s| format!("AppleSDGothicNeo{s}00")).find(|n| has_family(n));
    let regular = first(&["R", "M"])?;
    let medium = first(&["M"]).unwrap_or_else(|| regular.clone());
    let semibold = first(&["SB", "B"]).unwrap_or_else(|| medium.clone());
    let bold = first(&["B", "EB"]).unwrap_or_else(|| semibold.clone());
    Some([(Regular, regular), (Medium, medium), (Semibold, semibold), (Bold, bold)])
}

/// 이 PC에 설치된 Apple 글꼴에 로고 글자(U+F8FF)가 있으면 그 글꼴 이름. 로고 그림은 이 프로그램에 들어 있지 않다.
pub fn apple_logo() -> bool {
    thread_local!(static HAS: std::cell::OnceCell<bool> = const { std::cell::OnceCell::new() });
    let find = || -> Option<bool> {
        let name = apple_family()?.into_iter().find(|n| n.0 == Weight::Bold)?.1;
        unsafe {
            let mut col = None;
            gfx().dwrite.cast::<IDWriteFactory>().ok()?.GetSystemFontCollection(&mut col, false).ok()?;
            let col: IDWriteFontCollection = col?;
            let (mut i, mut found) = (0, BOOL(0));
            col.FindFamilyName(&HSTRING::from(name.as_str()), &mut i, &mut found).ok()?;
            let font = col.GetFontFamily(i).ok()?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).ok()?;
            Some(found.as_bool() && font.HasCharacter(0xF8FF).ok()?.as_bool())
        }
    };
    HAS.with(|h| *h.get_or_init(|| find().unwrap_or(false)))
}

fn load() -> Fonts {
    use Weight::*;
    if let Some(names) = apple_family() {
        return Fonts { collection: None, names };
    }
    let same = |n: &str| [Regular, Medium, Semibold, Bold].map(|w| (w, n.to_string()));
    let dir = crate::paths::exe_dir().join("fonts");
    let memory = |files: &[Vec<u8>]| -> Result<IDWriteFontCollection> {
        let f = &gfx().dwrite;
        unsafe {
            let loader = f.CreateInMemoryFontFileLoader()?;
            f.cast::<IDWriteFactory>()?.RegisterFontFileLoader(&loader)?;
            let b: IDWriteFontSetBuilder1 = f.CreateFontSetBuilder()?;
            for d in files {
                b.AddFontFile(&loader.CreateInMemoryFontFileReference(&f.cast::<IDWriteFactory>()?, d.as_ptr().cast(), d.len() as u32, None)?)?;
            }
            f.CreateFontCollectionFromFontSet(&b.CreateFontSet()?)?.cast()
        }
    };
    let files = || -> Result<IDWriteFontCollection> {
        FONT_DATA.with_borrow(|d| if d.is_empty() { Err(Error::empty()) } else { memory(d) })
    };
    let private = || -> Result<IDWriteFontCollection> {
        let f = &gfx().dwrite;
        unsafe {
            let b = f.CreateFontSetBuilder()?;
            let mut any = false;
            for e in std::fs::read_dir(&dir).map_err(|_| Error::empty())?.flatten() {
                if e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("otf") || x.eq_ignore_ascii_case("ttf")) {
                    b.AddFontFile(&f.CreateFontFileReference(&HSTRING::from(e.path().as_os_str()), None)?)?;
                    any = true;
                }
            }
            if !any {
                return Err(Error::empty());
            }
            f.CreateFontCollectionFromFontSet(&b.CreateFontSet()?)?.cast()
        }
    };
    match files().or_else(|_| private()) {
        Ok(c) => Fonts { collection: Some(c), names: same("Pretendard") },
        Err(_) if has_family("Pretendard") => Fonts { collection: None, names: same("Pretendard") },
        Err(_) => Fonts { collection: None, names: same("Malgun Gothic") },
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub size: f32,
    pub weight: Weight,
    pub color: Rgba,
}
pub fn style(size: f32, weight: Weight, color: Rgba) -> Style {
    Style { size, weight, color }
}

/// 한글은 음절 사이 어디서나 줄이 바뀌므로, 글자 사이에 보이지 않는 연결 문자를 넣어 띄어쓰기에서만 바뀌게 한다.
fn keep_words(s: &str) -> String {
    let hangul = |c: char| ('가'..='힣').contains(&c);
    let mut out = String::with_capacity(s.len() * 2);
    let mut last = ' ';
    for c in s.chars() {
        if (hangul(c) && !last.is_whitespace()) || (hangul(last) && !c.is_whitespace()) {
            out.push('\u{2060}');
        }
        out.push(c);
        last = c;
    }
    out
}

pub fn layout(s: &str, st: Style, max_w: f32, align: Align, wrap: bool) -> Result<IDWriteTextLayout> {
    FONTS.with_borrow_mut(|f| {
        let f = f.get_or_insert_with(load);
        let name = &f.names.iter().find(|n| n.0 == st.weight).unwrap().1;
        let dw = &gfx().dwrite;
        unsafe {
            let fmt = dw.cast::<IDWriteFactory>()?.CreateTextFormat(
                &HSTRING::from(name.as_str()),
                f.collection.as_ref(),
                st.weight.dwrite(),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                st.size,
                w!("ko-KR"),
            )?;
            let utf16: Vec<u16> = if wrap { keep_words(s) } else { s.into() }.encode_utf16().collect();
            let l = dw.CreateTextLayout(&utf16, &fmt, max_w.max(1.0), 4000.0)?;
            l.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            if !wrap {
                l.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let sign = dw.CreateEllipsisTrimmingSign(&fmt)?;
                let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                l.SetTrimming(&trim, &sign)?;
            }
            Ok(l)
        }
    })
}

/// (너비, 높이) DIP.
pub fn measure(s: &str, st: Style, max_w: f32, wrap: bool) -> (f32, f32) {
    let mut m = DWRITE_TEXT_METRICS::default();
    match layout(s, st, max_w, Align::Left, wrap) {
        Ok(l) if unsafe { l.GetMetrics(&mut m) }.is_ok() => (m.widthIncludingTrailingWhitespace.ceil(), m.height.ceil()),
        _ => (0.0, st.size * 1.3),
    }
}

impl Canvas<'_> {
    /// `(x, y)`는 글상자의 왼쪽 위.
    pub fn text(&self, s: &str, st: Style, x: f32, y: f32, max_w: f32, align: Align, wrap: bool) -> Result<()> {
        let l = layout(s, st, max_w, align, wrap)?;
        let b = self.brush(st.color)?;
        let target: &ID2D1RenderTarget = self.dc;
        unsafe { target.DrawTextLayout(Vector2 { x, y }, &l, &b, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) };
        Ok(())
    }
}

/// 텍스트 한 덩어리를 표면에 그린 시각 요소. 폭을 지정하지 않으면 내용에 맞춘다.
pub fn label(s: &str, st: Style, width: Option<f32>, align: Align, wrap: bool, scale: f32) -> Result<(SpriteVisual, f32, f32)> {
    let (tw, h) = measure(s, st, width.unwrap_or(4000.0), wrap);
    let w = width.unwrap_or(tw + 1.0);
    let v = gfx().sprite(w, h)?;
    v.SetBrush(&gfx().paint(w, h, scale, |c| c.text(s, st, 0.0, 0.0, w, align, wrap))?)?;
    Ok((v, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 띄어쓰기에서만_줄이_바뀐다() {
        assert_eq!(keep_words("할 수 A씨."), "할 수 A\u{2060}씨\u{2060}.");
        assert_eq!(keep_words("plain text"), "plain text");
    }
}
