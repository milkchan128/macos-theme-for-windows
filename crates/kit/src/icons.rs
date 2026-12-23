//! 직접 그린 24×24 선 아이콘과 제품 로고. 모두 SVG 문자열이다.
use crate::gfx::Rgba;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon {
    Logo,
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
            // 다리 주탑 사이로 해가 걸린 형태. Apple 로고와 무관한 자체 도안이다.
            Self::Logo => format!(
                "{}{}",
                line(r#"<path d="M3 17.5h18M7.5 20.5V5M16.5 20.5V5M3 13.5C5 12.5 6.8 9.6 7.5 6c1.2 5 3 7.4 4.5 7.4S15.300 11 16.500 6c.7 3.600 2.500 6.500 4.500 7.500"/>"#),
                solid(r#"<circle cx="12" cy="7" r="2.100"/>"#)
            ),
            Self::Gear => line(
                r#"<circle cx="12" cy="12" r="3.200"/><path d="M12 3.200v2.300M12 18.500v2.300M3.200 12h2.300M18.500 12h2.300M5.800 5.800l1.600 1.600M16.600 16.600l1.600 1.600M18.200 5.800l-1.600 1.600M7.400 16.600l-1.600 1.600"/><circle cx="12" cy="12" r="6.500"/>"#,
            ),
            Self::Palette => format!(
                "{}{}",
                line(r#"<circle cx="12" cy="12" r="8.500"/>"#),
                solid(r#"<path d="M12 3.500a8.500 8.500 0 0 1 0 17z"/>"#)
            ),
            Self::Dock => format!(
                "{}{}",
                line(r#"<rect x="3" y="4.500" width="18" height="15" rx="3"/>"#),
                solid(r#"<rect x="6" y="13.500" width="3.200" height="3.200" rx="0.900"/><rect x="10.400" y="13.500" width="3.200" height="3.200" rx="0.900"/><rect x="14.800" y="13.500" width="3.200" height="3.200" rx="0.900"/>"#)
            ),
            Self::MenuBar => format!(
                "{}{}",
                line(r#"<rect x="3" y="4.500" width="18" height="15" rx="3"/>"#),
                solid(r#"<path d="M6 4.500h12a3 3 0 0 1 3 3v1.500H3V7.500a3 3 0 0 1 3-3z"/>"#)
            ),
            Self::Text => line(r#"<path d="M4 18.500L9 5.500l5 13M5.800 14h6.400M16 18.500v-6M20 12.500v6"/><circle cx="18" cy="15.500" r="2.800"/>"#),
            Self::Update => line(r#"<path d="M12 7.500v7M9 11.800l3 3 3-3"/><circle cx="12" cy="12" r="8.500"/>"#),
            Self::Info => format!("{}{}", line(r#"<circle cx="12" cy="12" r="8.500"/><path d="M12 11v5.300"/>"#), solid(r#"<circle cx="12" cy="7.900" r="1.100"/>"#)),
            Self::Battery(p, charging) => {
                let w = 14.0 * p.min(100) as f32 / 100.0;
                let mut s = format!(
                    "{}{}",
                    line(r#"<rect x="2" y="7.500" width="18" height="9.500" rx="3"/>"#),
                    solid(&format!(r#"<rect x="4" y="9.500" width="{w:.1}" height="5.500" rx="1.300"/><path d="M21.500 10.500c1 .3 1.500.9 1.500 1.750s-.5 1.450-1.500 1.750z"/>"#))
                );
                if charging {
                    s += r##"<path d="M12 5.500l-4 7h3l-1 6 4.500-7.500h-3z" fill="#34c759"/>"##;
                }
                s
            }
            Self::Wifi => format!(
                "{}{}",
                line(r#"<path d="M3 9.500a13 13 0 0 1 18 0M6 12.900a8.700 8.700 0 0 1 12 0M9 16.100a4.400 4.400 0 0 1 6 0"/>"#),
                solid(r#"<circle cx="12" cy="18.900" r="1.200"/>"#)
            ),
            Self::WifiOff => line(r#"<path d="M3 9.500a13 13 0 0 1 18 0M6 12.900a8.700 8.700 0 0 1 12 0M9 16.100a4.400 4.400 0 0 1 6 0M4.500 4.500l15 15"/>"#),
            Self::Ethernet => line(r#"<rect x="8.500" y="3.500" width="7" height="5.500" rx="1.500"/><rect x="3" y="15" width="7" height="5.500" rx="1.500"/><rect x="14" y="15" width="7" height="5.500" rx="1.500"/><path d="M12 9v3M6.500 15v-1.500A1.500 1.500 0 0 1 8 12h8a1.500 1.500 0 0 1 1.500 1.500V15"/>"#),
            Self::Speaker(level) => {
                let waves = match level {
                    0 => r#"<path d="M15.500 9.500l5 5M20.500 9.500l-5 5"/>"#,
                    1..=33 => r#"<path d="M15 9.700a3.300 3.300 0 0 1 0 4.600"/>"#,
                    34..=66 => r#"<path d="M15 9.700a3.300 3.300 0 0 1 0 4.600M17.300 7.400a6.500 6.500 0 0 1 0 9.200"/>"#,
                    _ => r#"<path d="M15 9.700a3.300 3.300 0 0 1 0 4.600M17.300 7.400a6.500 6.500 0 0 1 0 9.200M19.600 5.100a9.800 9.800 0 0 1 0 13.800"/>"#,
                };
                format!("{}{}", solid(r#"<path d="M3 9.800A1.300 1.300 0 0 1 4.300 8.500H7l4-3.600a.8.8 0 0 1 1.300.6v13a.8.8 0 0 1-1.300.6l-4-3.600H4.300A1.300 1.300 0 0 1 3 14.200z"/>"#), line(waves))
            }
            Self::Controls => format!(
                "{}{}",
                line(r#"<rect x="3" y="4.500" width="18" height="6.500" rx="3.250"/><rect x="3" y="13.500" width="18" height="6.500" rx="3.250"/>"#),
                solid(r#"<circle cx="17.500" cy="7.750" r="2"/><circle cx="6.500" cy="16.750" r="2"/>"#)
            ),
            Self::Check => line(r#"<path d="M5.500 12.500l4.300 4.300 8.700-9.300"/>"#),
            Self::ChevronRight => line(r#"<path d="M9.500 6l6 6-6 6"/>"#),
            Self::Search => line(r#"<circle cx="10.500" cy="10.500" r="6"/><path d="M15 15l5 5"/>"#),
            Self::Warning => format!("{}{}", line(r#"<path d="M12 4l9 15.500H3zM12 10v4.500"/>"#), solid(r#"<circle cx="12" cy="17" r="1"/>"#)),
        };
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{body}</svg>"#)
    }
}
