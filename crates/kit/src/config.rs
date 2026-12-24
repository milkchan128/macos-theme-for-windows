use crate::gfx::Rgba;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, Default)]
pub enum Appearance {
    #[default]
    Auto,
    Light,
    Dark,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, Default)]
pub enum Accent {
    #[default]
    Blue,
    Purple,
    Pink,
    Red,
    Orange,
    Yellow,
    Green,
    Graphite,
}
impl Accent {
    pub const ALL: [Accent; 8] =
        [Self::Blue, Self::Purple, Self::Pink, Self::Red, Self::Orange, Self::Yellow, Self::Green, Self::Graphite];
    pub fn color(self, dark: bool) -> Rgba {
        let (l, d) = match self {
            Self::Blue => (0x0A7AFF, 0x2F8FFF),
            Self::Purple => (0x9A4DB0, 0xB45FCB),
            Self::Pink => (0xF04F9A, 0xF766A8),
            Self::Red => (0xE0383E, 0xFF5A5F),
            Self::Orange => (0xF07F1A, 0xF79433),
            Self::Yellow => (0xE5B000, 0xFFCB2E),
            Self::Green => (0x54B045, 0x68C15A),
            Self::Graphite => (0x7D7D82, 0x98989D),
        };
        Rgba::hex(if dark { d } else { l })
    }
}

/// 폴더, 드라이브, 휴지통 같은 시스템 아이콘
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, Default)]
pub enum Icons {
    #[default]
    Mac,
    /// 사용자가 불러온 7TSP 팩
    Pack,
    Windows,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct IconPack {
    /// 화면에 보여 줄 이름
    pub name: String,
    /// 팩을 풀어 둔 폴더 이름
    pub id: String,
}

/// Dock에 고정한 앱.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Pin {
    /// 실행 파일 경로 또는 `shell:AppsFolder\\...`.
    pub launch: String,
    pub args: String,
    /// 실행 중인 창과 짝지을 때 쓰는 앱 ID.
    pub aumid: Option<String>,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub appearance: Appearance,
    pub accent: Accent,
    pub glass_tint: f32,
    pub reduce_motion: bool,
    pub dock_size: f32,
    pub dock_magnify: bool,
    pub dock_magnify_size: f32,
    pub dock_autohide: bool,
    pub dock_all_monitors: bool,
    /// 고정하지 않은 앱을 닫은 뒤에도 Dock에 잠시 남겨 둔다.
    pub dock_recents: bool,
    /// 처음 배치를 정한 방식. 이전 버전에서 온 설정은 0이다.
    pub dock_layout: u32,
    /// 비어 있으면 첫 실행에서 기존 작업 표시줄 고정 목록을 가져온다.
    pub dock_pins: Option<Vec<Pin>>,
    /// Windows 키로 시작 메뉴 대신 Launchpad를 연다.
    pub win_key: bool,
    pub menubar_date: bool,
    pub menubar_seconds: bool,
    pub menubar_battery_percent: bool,
    /// 일반 앱 창에 신호등 단추를 입힌다.
    pub titlebars: bool,
    /// 신호등을 쓰지 않을 실행 파일 이름이나 경로
    pub titlebar_exclude: Vec<String>,
    /// 파일 탐색기 창을 꾸민다.
    pub explorer: bool,
    pub icons: Icons,
    pub icon_pack: Option<IconPack>,
    /// Windows 알림 배너를 오른쪽 위로 옮긴다.
    pub banners_top: bool,
    pub auto_update: bool,
    /// 로그인할 때 셸을 자동으로 시작한다.
    pub autostart: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            appearance: Appearance::Auto,
            accent: Accent::Blue,
            glass_tint: 0.35,
            reduce_motion: false,
            dock_size: 52.0,
            dock_magnify: true,
            dock_magnify_size: 80.0,
            dock_autohide: false,
            dock_all_monitors: false,
            dock_recents: true,
            dock_layout: 0,
            dock_pins: None,
            win_key: true,
            menubar_date: true,
            menubar_seconds: false,
            menubar_battery_percent: true,
            titlebars: true,
            titlebar_exclude: vec![],
            explorer: true,
            icons: Icons::Mac,
            icon_pack: None,
            banners_top: true,
            auto_update: true,
            autostart: true,
        }
    }
}

fn file() -> PathBuf {
    crate::paths::config_dir().join("config.json")
}
impl Config {
    /// 파일이 없거나 깨졌으면 기본값을 쓴다. 깨진 파일은 옆에 남겨 둔다.
    pub fn load() -> Self {
        let Ok(s) = std::fs::read_to_string(file()) else { return Self::default() };
        serde_json::from_str::<Self>(&s).map(Self::sane).unwrap_or_else(|e| {
            crate::log(&format!("설정 파일을 읽지 못해 기본값을 씁니다: {e}"));
            let _ = std::fs::rename(file(), file().with_extension("broken.json"));
            Self::default()
        })
    }
    /// 손으로 고친 값이 화면을 망가뜨리지 않게 범위를 맞춘다.
    fn sane(mut self) -> Self {
        let fix = |v: f32, lo: f32, hi: f32, d: f32| if v.is_finite() { v.clamp(lo, hi) } else { d };
        self.glass_tint = fix(self.glass_tint, 0.0, 1.0, 0.35);
        self.dock_size = fix(self.dock_size, 32.0, 96.0, 52.0);
        self.dock_magnify_size = fix(self.dock_magnify_size, self.dock_size, 128.0, 80.0);
        // 폴더 이름은 우리가 만든 16진수만 쓴다. 다른 값이면 엉뚱한 폴더를 가리킬 수 있다.
        self.icon_pack = self.icon_pack.filter(|p| !p.id.is_empty() && p.id.chars().all(|c| c.is_ascii_hexdigit()));
        self
    }
    /// 쓰는 도중 꺼져도 기존 파일이 남도록 임시 파일을 거쳐 바꾼다.
    pub fn save(&self) -> std::io::Result<()> {
        let tmp = file().with_extension("tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(tmp, file())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 알_수_없는_항목과_빠진_항목을_견딘다() {
        let c: Config = serde_json::from_str(r#"{"dock_size":40,"future":1}"#).unwrap();
        assert_eq!(c.dock_size, 40.0);
        assert!(c.auto_update);
    }
    #[test]
    fn 범위를_벗어난_값을_되돌린다() {
        let c = Config { dock_size: 5000.0, dock_magnify_size: 1.0, glass_tint: f32::NAN, ..Default::default() }.sane();
        assert_eq!((c.dock_size, c.dock_magnify_size, c.glass_tint), (96.0, 96.0, 0.35));
    }
}
