//! 직접 그린 24×24 선 아이콘과 제품 로고. 모두 SVG 문자열이다.
use crate::gfx::{Canvas, Rgba, rect};
use windows::Win32::Graphics::Direct2D::ID2D1Geometry;
use windows::core::{Interface, Result};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon {
    Logo,
    /// 메뉴 막대 왼쪽 끝에만 쓴다. Apple Inc.의 상표이며 제품 로고가 아니다.
    Apple,
    Gear,
    Palette,
    Dock,
    MenuBar,
    Text,
    Update,
    Info,
    Battery(u8, bool),
    Wifi,
    WifiOff,
    Ethernet,
    Speaker(u8),
    Controls,
    Check,
    ChevronRight,
    Search,
    Warning,
    Window,
    Folder,
    Bluetooth,
    Moon,
    Sun,
    Capture,
    Lock,
    Project,
    Play,
    Pause,
    Previous,
    Next,
    Close,
    Music,
    ChevronLeft,
    Share,
    Stage,
    Calculator,
    Timer,
    Output,
}

impl Icon {
    pub fn svg(self, c: Rgba) -> String {
        let col = c.css();
        let a = c.3;
        // 선 두께와 끝 모양을 한곳에서 정해 모든 아이콘의 무게를 맞춘다.
        let line = |d: &str| {
            format!(r#"<g fill="none" stroke="{col}" stroke-opacity="{a}" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">{d}</g>"#)
        };
        let solid = |d: &str| format!(r#"<g fill="{col}" fill-opacity="{a}">{d}</g>"#);
        let body = match self {
            Self::Apple => solid(r#"<path d="M12.152 6.896c-.948 0-2.415-1.078-3.96-1.04-2.04.027-3.91 1.183-4.961 3.014-2.117 3.675-.546 9.103 1.519 12.09 1.013 1.454 2.208 3.09 3.792 3.039 1.52-.065 2.09-.987 3.935-.987 1.831 0 2.35.987 3.96.948 1.637-.026 2.676-1.48 3.676-2.948 1.156-1.688 1.636-3.325 1.662-3.415-.039-.013-3.182-1.221-3.22-4.857-.026-3.04 2.48-4.494 2.597-4.559-1.429-2.09-3.623-2.324-4.39-2.376-2-.156-3.675 1.09-4.61 1.09zM15.53 3.83c.843-1.012 1.4-2.427 1.245-3.83-1.207.052-2.662.805-3.532 1.818-.78.896-1.454 2.338-1.273 3.714 1.338.104 2.715-.688 3.559-1.701"/>"#),
            // 다리 주탑 사이로 해가 걸린 형태. Apple 로고와 무관한 자체 도안이다.
            Self::Logo => format!(
                "{}{}",
                solid(r#"<rect x="6.3" y="3.5" width="2.6" height="17" rx="1.3"/><rect x="15.1" y="3.5" width="2.6" height="17" rx="1.3"/><rect x="1.5" y="15" width="21" height="2.5" rx="1.25"/>"#),
                line(r#"<path d="M2 12.5C4.5 11.5 6.6 9 7.6 5.5 9 10 10.5 11.8 12 11.8S15 10 16.4 5.5c1 3.5 3.1 6 5.6 7"/>"#)
            ),
            Self::Gear => line(
                r#"<circle cx="12" cy="12" r="3.2"/><path d="M12 3.2v2.3M12 18.5v2.3M3.2 12h2.3M18.5 12h2.3M5.8 5.8l1.6 1.6M16.6 16.6l1.6 1.6M18.2 5.8l-1.6 1.6M7.4 16.6l-1.6 1.6"/><circle cx="12" cy="12" r="6.5"/>"#,
            ),
            Self::Palette => format!(
                "{}{}",
                line(r#"<circle cx="12" cy="12" r="8.5"/>"#),
                solid(r#"<path d="M12 3.5a8.5 8.5 0 0 1 0 17z"/>"#)
            ),
            Self::Dock => format!(
                "{}{}",
                line(r#"<rect x="3" y="4.5" width="18" height="15" rx="3"/>"#),
                solid(r#"<rect x="6" y="13.5" width="3.2" height="3.2" rx="0.9"/><rect x="10.4" y="13.5" width="3.2" height="3.2" rx="0.9"/><rect x="14.8" y="13.5" width="3.2" height="3.2" rx="0.9"/>"#)
            ),
            Self::MenuBar => format!(
                "{}{}",
                line(r#"<rect x="3" y="4.5" width="18" height="15" rx="3"/>"#),
                solid(r#"<path d="M6 4.5h12a3 3 0 0 1 3 3v1.5H3V7.5a3 3 0 0 1 3-3z"/>"#)
            ),
            Self::Text => line(r#"<path d="M4 18.5L9 5.5l5 13M5.8 14h6.4M16 18.5v-6M20 12.5v6"/><circle cx="18" cy="15.5" r="2.8"/>"#),
            Self::Update => line(r#"<path d="M12 7.5v7M9 11.8l3 3 3-3"/><circle cx="12" cy="12" r="8.5"/>"#),
            Self::Info => format!("{}{}", line(r#"<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5.3"/>"#), solid(r#"<circle cx="12" cy="7.9" r="1.1"/>"#)),
            Self::Battery(p, charging) => {
                let w = 14.0 * p.min(100) as f32 / 100.0;
                let mut s = format!(
                    "{}{}",
                    line(r#"<rect x="2" y="7.5" width="18" height="9.5" rx="3"/>"#),
                    solid(&format!(r#"<rect x="4" y="9.5" width="{w:.1}" height="5.5" rx="1.3"/><path d="M21.5 10.5c1 .3 1.5.9 1.5 1.75s-.5 1.45-1.5 1.75z"/>"#))
                );
                if charging {
                    s += r##"<path d="M12 5.5l-4 7h3l-1 6 4.5-7.5h-3z" fill="#34c759"/>"##;
                }
                s
            }
            Self::Wifi => format!(
                "{}{}",
                line(r#"<path d="M3 9.5a13 13 0 0 1 18 0M6 12.9a8.7 8.7 0 0 1 12 0M9 16.1a4.4 4.4 0 0 1 6 0"/>"#),
                solid(r#"<circle cx="12" cy="18.9" r="1.2"/>"#)
            ),
            Self::WifiOff => line(r#"<path d="M3 9.5a13 13 0 0 1 18 0M6 12.9a8.7 8.7 0 0 1 12 0M9 16.1a4.4 4.4 0 0 1 6 0M4.5 4.5l15 15"/>"#),
            Self::Ethernet => line(r#"<rect x="8.5" y="3.5" width="7" height="5.5" rx="1.5"/><rect x="3" y="15" width="7" height="5.5" rx="1.5"/><rect x="14" y="15" width="7" height="5.5" rx="1.5"/><path d="M12 9v3M6.5 15v-1.5A1.5 1.5 0 0 1 8 12h8a1.5 1.5 0 0 1 1.5 1.5V15"/>"#),
            Self::Speaker(level) => {
                let waves = match level {
                    0 => r#"<path d="M15.5 9.5l5 5M20.5 9.5l-5 5"/>"#,
                    1..=33 => r#"<path d="M15 9.7a3.3 3.3 0 0 1 0 4.6"/>"#,
                    34..=66 => r#"<path d="M15 9.7a3.3 3.3 0 0 1 0 4.6M17.3 7.4a6.5 6.5 0 0 1 0 9.2"/>"#,
                    _ => r#"<path d="M15 9.7a3.3 3.3 0 0 1 0 4.6M17.3 7.4a6.5 6.5 0 0 1 0 9.2M19.6 5.1a9.8 9.8 0 0 1 0 13.8"/>"#,
                };
                format!("{}{}", solid(r#"<path d="M3 9.8A1.3 1.3 0 0 1 4.3 8.5H7l4-3.6a.8.8 0 0 1 1.3.6v13a.8.8 0 0 1-1.3.6l-4-3.6H4.3A1.3 1.3 0 0 1 3 14.2z"/>"#), line(waves))
            }
            Self::Controls => format!(
                "{}{}",
                line(r#"<rect x="3" y="4.5" width="18" height="6.5" rx="3.25"/><rect x="3" y="13.5" width="18" height="6.5" rx="3.25"/>"#),
                solid(r#"<circle cx="17.5" cy="7.75" r="2"/><circle cx="6.5" cy="16.75" r="2"/>"#)
            ),
            Self::Check => line(r#"<path d="M5.5 12.5l4.3 4.3 8.7-9.3"/>"#),
            Self::ChevronRight => line(r#"<path d="M9.5 6l6 6-6 6"/>"#),
            Self::Search => line(r#"<circle cx="10.5" cy="10.5" r="6"/><path d="M15 15l5 5"/>"#),
            Self::Window => format!(
                "{}{}",
                line(r#"<rect x="3" y="4.500" width="18" height="15" rx="3"/><path d="M3 10h18"/>"#),
                solid(r#"<circle cx="6.500" cy="7.300" r="1"/><circle cx="9.700" cy="7.300" r="1"/><circle cx="12.900" cy="7.300" r="1"/>"#)
            ),
            Self::Folder => line(r#"<path d="M3 7.500A2.500 2.500 0 0 1 5.500 5h3.300a2 2 0 0 1 1.500.700l1.200 1.300h7A2.500 2.500 0 0 1 21 9.500v7a2.500 2.500 0 0 1-2.500 2.500h-13A2.500 2.500 0 0 1 3 16.500zM3 10.500h18"/>"#),
            Self::Bluetooth => line(r#"<path d="M7 8l10 8-5 4.500V3.500L17 8 7 16"/>"#),
            Self::Moon => solid(r#"<path d="M20 14.300A8.600 8.600 0 0 1 9.700 4a.7.7 0 0 0-1-.8A9.400 9.400 0 1 0 20.800 15.300a.7.7 0 0 0-.8-1z"/>"#),
            Self::Sun => format!(
                "{}{}",
                solid(r#"<circle cx="12" cy="12" r="4"/>"#),
                line(r#"<path d="M12 3v1.700M12 19.300V21M3 12h1.700M19.300 12H21M5.600 5.600l1.200 1.200M17.200 17.200l1.200 1.200M18.400 5.600l-1.200 1.200M6.800 17.200l-1.200 1.200"/>"#)
            ),
            Self::Capture => format!("{}{}", line(r#"<path d="M4 8V6a2 2 0 0 1 2-2h2M16 4h2a2 2 0 0 1 2 2v2M20 16v2a2 2 0 0 1-2 2h-2M8 20H6a2 2 0 0 1-2-2v-2"/>"#), solid(r#"<circle cx="12" cy="12" r="3.400"/>"#)),
            Self::Lock => format!("{}{}", line(r#"<path d="M8 11V8a4 4 0 0 1 8 0v3"/>"#), solid(r#"<rect x="5.500" y="10.500" width="13" height="9.500" rx="2.500"/>"#)),
            Self::Project => line(r#"<rect x="7.500" y="9" width="13.500" height="10" rx="2.500"/><path d="M4.800 14.800A2.300 2.300 0 0 1 3 12.500V7.500A2.500 2.500 0 0 1 5.500 5H14a2.500 2.500 0 0 1 2.400 1.800"/>"#),
            Self::Play => solid(r#"<path d="M7 5.300v13.400a1 1 0 0 0 1.500.9l11-6.700a1 1 0 0 0 0-1.800l-11-6.700a1 1 0 0 0-1.500.9z"/>"#),
            Self::Pause => solid(r#"<rect x="6.500" y="5" width="4" height="14" rx="1.300"/><rect x="13.500" y="5" width="4" height="14" rx="1.300"/>"#),
            Self::Previous => solid(r#"<path d="M12 7.300v9.400a.8.8 0 0 1-1.200.7l-7.600-4.700a.8.8 0 0 1 0-1.400l7.600-4.700a.8.8 0 0 1 1.200.7z"/><path d="M21 7.300v9.400a.8.8 0 0 1-1.200.7l-7.600-4.700a.8.8 0 0 1 0-1.400l7.600-4.700a.8.8 0 0 1 1.200.7z"/>"#),
            Self::Next => solid(r#"<path d="M12 7.300v9.400a.8.8 0 0 0 1.200.7l7.600-4.700a.8.8 0 0 0 0-1.400l-7.600-4.700a.8.8 0 0 0-1.200.7z"/><path d="M3 7.300v9.400a.8.8 0 0 0 1.200.7l7.600-4.700a.8.8 0 0 0 0-1.400L4.200 6.600a.8.8 0 0 0-1.200.7z"/>"#),
            Self::Share => format!("{}{}", line(r#"<path d="M8.6 15.4a4.8 4.8 0 1 1 6.800 0M6.200 18a8.300 8.300 0 1 1 11.600 0"/>"#), solid(r#"<circle cx="12" cy="12" r="1.900"/>"#)),
            Self::Stage => format!("{}{}", line(r#"<rect x="8.500" y="6" width="12.500" height="12" rx="2.500"/>"#), solid(r#"<rect x="3" y="6" width="3" height="3" rx="1"/><rect x="3" y="10.500" width="3" height="3" rx="1"/><rect x="3" y="15" width="3" height="3" rx="1"/>"#)),
            Self::Calculator => format!(r#"<path fill="{col}" fill-opacity="{a}" fill-rule="evenodd" d="M7.500 2.800h9a2.200 2.200 0 0 1 2.200 2.200v14a2.200 2.200 0 0 1-2.200 2.200h-9A2.200 2.200 0 0 1 5.300 19V5a2.200 2.200 0 0 1 2.200-2.200zM7.600 5.300v3h8.800v-3zM7.600 10.800v2h2v-2zM11 10.800v2h2v-2zM14.400 10.800v2h2v-2zM7.600 14v2h2v-2zM11 14v2h2v-2zM14.400 14v4.900h2V14zM7.600 17v1.900h2V17zM11 17v1.900h2V17z"/>"#),
            Self::Timer => line(r#"<path d="M12 3.500a8.500 8.500 0 1 1-6.600 3.200M12 3.500v3.200M12 12.500L8 8.200"/>"#),
            Self::Output => format!("{}{}", line(r#"<path d="M8.300 14.800a4.800 4.800 0 1 1 7.400 0M6.300 17.700a8.300 8.300 0 1 1 11.400 0"/>"#), solid(r#"<path d="M12 14.500l4.500 5.700h-9z"/>"#)),
            Self::Close => line(r#"<path d="M7 7l10 10M17 7L7 17"/>"#),
            Self::Music => format!("{}{}", line(r#"<path d="M9 17V6l10-2v11"/>"#), solid(r#"<circle cx="6.800" cy="17" r="2.600"/><circle cx="16.800" cy="15" r="2.600"/>"#)),
            Self::ChevronLeft => line(r#"<path d="M14.500 6l-6 6 6 6"/>"#),
            Self::Warning => format!("{}{}", line(r#"<path d="M12 4l9 15.5H3zM12 10v4.5"/>"#), solid(r#"<circle cx="12" cy="17" r="1"/>"#)),
        };
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{body}</svg>"#)
    }
}

/// 앱 아이콘. `(x, y)`에서 `size` 크기로 주황색 판 위에 로고를 그린다.
pub fn tile(c: &Canvas, x: f32, y: f32, size: f32) -> Result<()> {
    let geo: ID2D1Geometry = c.squircle(rect(x, y, size, size))?.cast()?;
    let base = c.gradient((x, y), (x, y + size), &[(0.0, Rgba::hex(0xFFA24F)), (0.55, Rgba::hex(0xF0603A)), (1.0, Rgba::hex(0xC93A35))])?;
    let white = |a| Rgba::hexa(0xFFFFFF, a);
    let edge = c.gradient((x, y), (x + size * 0.6, y + size), &[(0.0, white(0.7)), (0.4, white(0.08)), (1.0, white(0.3))])?;
    unsafe { c.dc.FillGeometry(&geo, &base, None) };
    c.svg(&Icon::Logo.svg(Rgba::hex(0xFFFFFF)), 24.0, (x + size * 0.17, y + size * 0.17), size * 0.66)?;
    c.clipped(&geo, || {
        unsafe { c.dc.DrawGeometry(&geo, &edge, size * 0.025, None) };
        Ok(())
    })
}
