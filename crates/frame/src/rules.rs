//! 탐색기에서 무엇을 어떻게 바꿀지 적은 표.
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

pub static DARK: AtomicBool = AtomicBool::new(false);
/// 문제를 찾을 때만 쓰는 기록. `%TEMP%\macos-theme-xaml.log` 파일이 이미 있을 때만 적는다.
pub fn note(s: &str) {
    let path = std::env::temp_dir().join("macos-theme-xaml.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(path) {
        let _ = writeln!(f, "{s}");
    }
}
pub fn dump(chain: &[(String, String)]) {
    let me = chain.first().map(|c| format!("{} {}#{}", chain.len(), c.0, c.1)).unwrap_or_default();
    let up: String = chain.iter().skip(1).take(7).map(|c| format!(" < {}#{}", c.0.rsplit('.').next().unwrap_or(""), c.1)).collect();
    note(&(me + &up));
}

/// 탭 줄과 도구 막대의 색. 탭 줄 오른쪽 끝의 원래 단추를 가릴 때도 같은 색을 쓴다.
pub const fn strip(dark: bool) -> u32 {
    if dark { 0x232326 } else { 0xE8E8EC }
}

/// 도구 막대와 선택한 탭의 색
pub const fn bar(dark: bool) -> &'static str {
    if dark { "#FF2E2E32" } else { "#FFF6F6F8" }
}

struct Rule {
    /// 요소 형식의 마지막 이름과 요소 이름. 이름이 비어 있으면 형식만 본다.
    at: (&'static str, &'static str),
    /// 이 요소를 품은 요소의 형식. 비어 있으면 어디에 있든 맞는다.
    inside: &'static str,
    /// `형식.속성`으로 적어야 찾을 수 있다.
    property: &'static str,
    kind: &'static str,
    /// 밝은 값, 어두운 값
    value: (&'static str, &'static str),
}
const fn rule(kind: &'static str, name: &'static str, inside: &'static str, property: &'static str, value: &'static str, light: &'static str, dark: &'static str) -> Rule {
    Rule { at: (kind, name), inside, property, kind: value, value: (light, dark) }
}
pub const BRUSH: &str = "Microsoft.UI.Xaml.Media.SolidColorBrush";
const THICK: &str = "Microsoft.UI.Xaml.Thickness";
const ROUND: &str = "Microsoft.UI.Xaml.CornerRadius";
const RULES: &[Rule] = &[
    rule("Grid", "TabContainerGrid", "", "Grid.Background", BRUSH, "#FFE8E8EC", "#FF232326"),
    // 신호등이 들어갈 만큼 탭을 민다.
    rule("Grid", "TabContainerGrid", "", "Grid.Padding", THICK, "76,3,0,0", "76,3,0,0"),
    rule("Path", "SelectedBackgroundPath", "", "Shape.Fill", BRUSH, bar(false), bar(true)),
    rule("Grid", "NavigationBarControlGrid", "", "Grid.Background", BRUSH, bar(false), bar(true)),
    rule("Grid", "CommandBarControlRootGrid", "", "Grid.Background", BRUSH, bar(false), bar(true)),
    rule("CommandBar", "FileExplorerCommandBar", "", "Control.Background", BRUSH, "#00FFFFFF", "#00FFFFFF"),
    rule("CommandBar", "FileExplorerSecondaryCommandBar", "", "Control.Background", BRUSH, "#00FFFFFF", "#00FFFFFF"),
    // 주소 표시줄과 검색창은 양 끝이 둥근 모양으로
    rule("Grid", "PART_LayoutRoot", "AddressBarControl", "Grid.CornerRadius", ROUND, "15", "15"),
    rule("Border", "BorderElement", "AutoSuggestBox", "Border.CornerRadius", ROUND, "15", "15"),
];

/// `chain`은 요소 자신부터 부모 쪽으로 이어진 (형식, 이름) 목록이다.
pub fn matching(chain: &[(String, String)]) -> Vec<(&'static str, &'static str, &'static str)> {
    let short = |k: &str| k.rsplit('.').next().unwrap_or_default().to_string();
    let Some((kind, name)) = chain.first().map(|c| (short(&c.0), &c.1)) else { return vec![] };
    let dark = DARK.load(Ordering::Relaxed);
    let hit = |r: &&Rule| kind == r.at.0 && (r.at.1.is_empty() || name == r.at.1) && (r.inside.is_empty() || chain[1..].iter().any(|c| short(&c.0) == r.inside));
    RULES.iter().filter(hit).map(|r| (r.property, r.kind, if dark { r.value.1 } else { r.value.0 })).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 규칙은_부모까지_맞아야_적용된다() {
        let c = |v: &[(&str, &str)]| v.iter().map(|(a, b)| (format!("Microsoft.UI.Xaml.Controls.{a}"), b.to_string())).collect::<Vec<_>>();
        assert_eq!(matching(&c(&[("Border", "BorderElement"), ("Grid", ""), ("AutoSuggestBox", "Search")])).len(), 1);
        assert!(matching(&c(&[("Border", "BorderElement"), ("Grid", "")])).is_empty());
        assert_eq!(matching(&c(&[("Grid", "TabContainerGrid")])).len(), 2);
    }
    #[test]
    fn 가리는_색과_탭_줄_색이_같다() {
        let bar = &RULES[0].value;
        assert_eq!((bar.0, bar.1), (format!("#FF{:06X}", strip(false)).as_str(), format!("#FF{:06X}", strip(true)).as_str()));
    }
}
