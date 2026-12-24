//! 색과 크기 토큰.
use crate::config::{Appearance, Config};
use crate::gfx::Rgba;
use windows::core::w;

pub const PANEL_RADIUS: f32 = 16.0;
pub const WINDOW_RADIUS: f32 = 16.0;
pub const CONTROL_RADIUS: f32 = 7.0;
pub const CLOSE: Rgba = Rgba::hex(0xFF5F57);
pub const MINIMIZE: Rgba = Rgba::hex(0xFEBC2E);
pub const ZOOM: Rgba = Rgba::hex(0x28C840);

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Theme {
    pub dark: bool,
    /// 0은 완전 투명, 1은 완전히 물든 유리.
    pub tint: f32,
    pub accent: Rgba,
    /// 뒤 배경을 흐려 비출 수 있는지. 아니면 유리 대신 불투명한 색을 쓴다.
    pub clear: bool,
}

impl Theme {
    pub fn load(c: &Config) -> Self {
        let dark = match c.appearance {
            Appearance::Light => false,
            Appearance::Dark => true,
            Appearance::Auto => system_dark(),
        };
        Self { dark, tint: c.glass_tint.clamp(0.0, 1.0), accent: c.accent.color(dark), clear: transparency_on() }
    }
    /// 글이 많은 메뉴와 창에 쓰는, 조금 더 짙은 유리
    pub fn dense(self) -> Self {
        Self { tint: self.tint.max(0.55), ..self }
    }
    /// 뒤 배경이 어두우면 흰 글자, 밝으면 검은 글자를 쓴다. 불투명하게 그릴 때는 설정한 색을 그대로 둔다.
    pub fn over(self, brightness: Option<f32>) -> Self {
        match brightness {
            Some(b) if self.clear => Self { dark: b < 0.62, ..self },
            _ => self,
        }
    }
    /// 재질과 상관없이 배경 밝기에만 맞춘다.
    pub fn on(self, brightness: Option<f32>) -> Self {
        Self { dark: brightness.map_or(self.dark, |b| b < 0.62), ..self }
    }
    fn pick(&self, light: Rgba, dark: Rgba) -> Rgba {
        if self.dark { dark } else { light }
    }
    pub fn text(&self) -> Rgba {
        self.pick(Rgba::hexa(0x000000, 0.86), Rgba::hexa(0xFFFFFF, 0.92))
    }
    pub fn text2(&self) -> Rgba {
        self.pick(Rgba::hexa(0x000000, 0.55), Rgba::hexa(0xFFFFFF, 0.58))
    }
    pub fn separator(&self) -> Rgba {
        self.pick(Rgba::hexa(0x000000, 0.10), Rgba::hexa(0xFFFFFF, 0.12))
    }
    pub fn fill(&self) -> Rgba {
        self.pick(Rgba::hexa(0x000000, 0.06), Rgba::hexa(0xFFFFFF, 0.10))
    }
    pub fn window(&self) -> Rgba {
        self.pick(Rgba::hex(0xF6F6F8), Rgba::hex(0x1E1E20))
    }
    pub fn card(&self) -> Rgba {
        self.pick(Rgba::hex(0xFFFFFF), Rgba::hex(0x2A2A2D))
    }
    pub fn sidebar(&self) -> Rgba {
        self.pick(Rgba::hexa(0xEDEDF1, 0.72), Rgba::hexa(0x28282B, 0.66))
    }
    /// 유리 위에 덮는 색. 슬라이더 값에 따라 비침이 달라진다.
    pub fn glass(&self) -> Rgba {
        // 뒤의 무늬가 은은하게만 비치도록 바닥에 옅은 색을 깔고, 끝으로 갈수록 빠르게 짙어진다.
        let t = self.tint.powf(1.5);
        self.pick(Rgba::hexa(0xFAFAFC, 0.20 + 0.72 * t), Rgba::hexa(0x1C1C1F, 0.22 + 0.68 * t))
    }
}

pub fn system_dark() -> bool {
    crate::reg::user_dword(w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("AppsUseLightTheme")) == Some(0)
}
/// "투명 효과"를 껐거나, 배터리 절약 모드이거나, GPU가 없으면 Windows가 배경 흐림을 회색으로 바꿔 버린다.
fn transparency_on() -> bool {
    !crate::motion::saving() && !crate::gfx::gfx().software && transparency()
}
/// Windows 설정의 "투명 효과"
pub fn transparency() -> bool {
    crate::reg::user_dword(w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("EnableTransparency")) != Some(0)
}
