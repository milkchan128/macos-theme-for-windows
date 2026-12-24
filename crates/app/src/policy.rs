//! 다른 프로그램에 들어가도 되는지 판단한다. 조금이라도 의심스러우면 건드리지 않는다.
//! 여기 있는 규칙은 충돌을 피하려는 것이며, 탐지를 피하는 기능은 만들지 않는다.
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::System::Diagnostics::ToolHelp::*;
use kit::windows::Win32::System::Registry::HKEY_CURRENT_USER;
use kit::{paths, reg};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::time::{Duration, Instant};

/// 화면에서 확인을 마친 Windows 빌드. 목록에 없는 빌드에서는 주입만 끄고 나머지 기능은 그대로 쓴다.
pub const VERIFIED: [u32; 3] = [26100, 26200, 26300];

pub fn build() -> u32 {
    let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    reg::string(kit::windows::Win32::System::Registry::HKEY_LOCAL_MACHINE, key, "CurrentBuildNumber").and_then(|s| s.parse().ok()).unwrap_or(0)
}
pub fn verified() -> bool {
    VERIFIED.contains(&build())
}

/// 로그인, 보안 확인, 셸 자체처럼 멈추면 PC를 쓰기 어려워지는 프로세스와 우리가 다루지 않는 창 틀.
const SYSTEM: &[&str] = &[
    "consent", "credentialuibroker", "csrss", "ctfmon", "dwm", "explorer", "fontdrvhost", "lockapp", "logonui", "lsass",
    "macos-theme", "msmpeng", "mpcmdrun", "runtimebroker", "searchhost", "securityhealthservice", "securityhealthsystray", "securityhealthui", "services",
    "shellexperiencehost", "shellhost", "sihost", "smartscreen", "smss", "startmenuexperiencehost", "svchost", "taskmgr", "textinputhost",
    "vmwp", "vmconnect", "wininit", "winlogon", "wudfhost",
];
/// 게임이 설치되는 폴더
const GAMES: &[&str] = &[
    r"\steamapps\", r"\riot games\", r"\epic games\", r"\ubisoft\", r"\battle.net\", r"\blizzard", r"\ea games\", r"\origin games\", r"\xboxgames\",
    r"\gog galaxy\games\", r"\gog games\", r"\nexon\", r"\nexon games\", r"\netmarble\", r"\plaync\", r"\ncsoft\", r"\smilegate\", r"\pearlabyss\", r"\kakaogames\",
    r"\hoyoplay\", r"\rockstar games\", r"\wargaming.net\", r"\minecraft",
];
/// 백신과 금융 보안 프로그램
const SECURITY: &[&str] = &[
    r"\windows defender", r"\ahnlab\", r"\inca internet", r"\nprotect", r"\raonsecure\", r"\wizvera\", r"\softforum\", r"\touchen", r"\ipinside", r"\alyac",
    r"\avast", r"\avg\", r"\bitdefender", r"\eset\", r"\kaspersky", r"\malwarebytes", r"\mcafee", r"\norton", r"\sophos", r"\trend micro", r"\360\",
];
/// 실행 파일 옆이나 한 단계 위에 있으면 보호받는 게임으로 본다.
const PROTECTED: &[&str] = &["easyanticheat", "easyanticheat_eos", "battleye", "gameguard", "xigncode", "hshield", "anticheatexpert", "nprotect"];
/// 게임을 하는 동안에만 도는 안티치트 프로세스. 하나라도 있으면 새 주입을 멈춘다.
const WATCHERS: &[&str] = &["vgc.exe", "easyanticheat", "beservice", "bedaisy", "gamemon.des", "gamemon64.des", "xhunter", "faceit", "aceservice", "sguard"];

fn stem(exe: &str) -> String {
    Path::new(exe).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}
/// 사용자가 추가한 제외 목록까지 포함한 정적 규칙. 파일을 읽지 않는다.
pub fn blocked_by_name(exe: &str, excluded: &[String]) -> bool {
    let low = exe.to_lowercase();
    let name = stem(&low);
    SYSTEM.contains(&name.as_str())
        || GAMES.iter().chain(SECURITY).any(|g| low.contains(g))
        || excluded.iter().any(|x| {
            let x = x.trim().to_lowercase();
            !x.is_empty() && (stem(&x) == name || x == low)
        })
}
/// Windows 폴더에 있는 진짜 탐색기인지 본다.
pub fn is_explorer(exe: &str) -> bool {
    std::env::var("SystemRoot").is_ok_and(|w| exe.eq_ignore_ascii_case(&format!(r"{w}\explorer.exe")))
}
fn beside_protection(exe: &Path) -> bool {
    exe.ancestors().skip(1).take(2).filter_map(|d| std::fs::read_dir(d).ok()).any(|d| {
        d.flatten().take(4000).any(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            PROTECTED.iter().any(|p| n.starts_with(p))
        })
    })
}
/// Windows 게임 모드가 게임으로 기억한 실행 파일인지 본다.
fn known_game(exe: &str) -> bool {
    let root = r"System\GameConfigStore\Children";
    reg::subkeys(HKEY_CURRENT_USER, root)
        .iter()
        .any(|k| reg::string(HKEY_CURRENT_USER, &format!(r"{root}\{k}"), "MatchedExeFullPath").is_some_and(|p| p.eq_ignore_ascii_case(exe)))
}

thread_local! {
    static CACHE: RefCell<HashMap<String, bool>> = Default::default();
    static WATCH: RefCell<Option<(Instant, bool)>> = const { RefCell::new(None) };
}
pub fn forget() {
    CACHE.take();
}
/// 이 실행 파일의 창을 꾸며도 되는지. 파일 검사 결과는 셸이 도는 동안 기억한다.
pub fn allowed(exe: &str, excluded: &[String]) -> bool {
    if blocked_by_name(exe, excluded) || Path::new(exe).starts_with(paths::install_dir()) {
        return false;
    }
    if let Some(v) = CACHE.with_borrow(|c| c.get(exe).copied()) {
        return v;
    }
    let ok = !known_game(exe) && !beside_protection(Path::new(exe));
    CACHE.with_borrow_mut(|c| c.insert(exe.into(), ok));
    ok
}

/// 안티치트가 도는 게임을 하는 중인지. 창이 잇달아 열려도 5초에 한 번만 살핀다.
pub fn paused() -> bool {
    if let Some((at, v)) = WATCH.with_borrow(|w| *w)
        && at.elapsed() < Duration::from_secs(5) {
            return v;
        }
    let v = processes().iter().any(|n| WATCHERS.iter().any(|w| n.starts_with(w)));
    WATCH.set(Some((Instant::now(), v)));
    v
}
fn processes() -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let Ok(s) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            out.push(String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase());
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 게임과_보안_프로그램과_시스템은_건드리지_않는다() {
        let no = |p: &str| blocked_by_name(p, &[]);
        assert!(no(r"C:\Riot Games\VALORANT\live\VALORANT.exe"));
        assert!(no(r"D:\SteamLibrary\steamapps\common\Rust\Rust.exe"));
        assert!(no(r"C:\Program Files\AhnLab\Safe Transaction\Astx.exe"));
        assert!(no(r"C:\Windows\System32\lsass.exe") && no(r"C:\Windows\explorer.exe"));
        assert!(!no(r"C:\Program Files\Notepad++\notepad++.exe"));
    }
    #[test]
    fn 사용자가_뺀_앱은_이름과_경로_모두로_찾는다() {
        let list = ["KakaoTalk.exe".to_string(), r"C:\Tools\a.exe".into(), " ".into()];
        assert!(blocked_by_name(r"C:\Program Files\Kakao\KakaoTalk\kakaotalk.exe", &list));
        assert!(blocked_by_name(r"c:\tools\A.exe", &list));
        assert!(!blocked_by_name(r"C:\Windows\regedit.exe", &list));
    }
    #[test]
    fn 안티치트_폴더가_옆에_있으면_게임으로_본다() {
        let d = std::env::temp_dir().join(format!("mtw-policy-{}", std::process::id()));
        std::fs::create_dir_all(d.join("bin")).unwrap();
        assert!(!beside_protection(&d.join("bin").join("game.exe")));
        std::fs::create_dir_all(d.join("EasyAntiCheat")).unwrap();
        assert!(beside_protection(&d.join("bin").join("game.exe")));
        std::fs::remove_dir_all(d).unwrap();
    }
}
