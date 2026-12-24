//! 우리가 바꾸기 전의 Windows 상태와 실행 표시 파일.
use kit::config::Appearance;
use kit::paths::{exe_dir, local_dir};
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::System::Com::*;
use kit::windows::Win32::System::Registry::HKEY_CURRENT_USER;
use kit::windows::Win32::UI::Shell::{DesktopWallpaper, IDesktopWallpaper};
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use kit::{LogErr, reg, w};
use std::path::PathBuf;

/// 처음 한 번만 기록한다. 우리가 바꾼 값을 원래 값으로 착각하지 않기 위해서다.
fn remember(name: &str, value: impl FnOnce() -> String) {
    let f = local_dir().join(name);
    if !f.exists() {
        std::fs::write(f, value()).log("원래 상태 저장");
    }
}
fn recall(name: &str) -> Option<String> {
    std::fs::read_to_string(local_dir().join(name)).ok()
}

// ── 작업 표시줄 ──
pub fn remember_taskbar(autohide: bool) {
    remember("original-taskbar", || (autohide as u8).to_string());
}
pub fn original_autohide() -> bool {
    recall("original-taskbar").is_some_and(|s| s.trim() == "1")
}

// ── 안전 모드, 첫 실행 ──
pub fn flag(name: &str) -> bool {
    local_dir().join(name).exists()
}
pub fn set_flag(name: &str, on: bool) {
    let f = local_dir().join(name);
    if on {
        std::fs::write(f, "").log("표시 파일");
    } else {
        let _ = std::fs::remove_file(f);
    }
}
pub const SAFE_MODE: &str = "safe-mode";
pub const FIRST_RUN: &str = "first-run";

// ── 배경화면 ──
pub const WALLPAPERS: [&str; 3] = ["sunset", "night", "strata"];

fn desktop() -> Result<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}
fn current_wallpaper() -> String {
    unsafe {
        let Ok(p) = desktop().and_then(|d| d.GetWallpaper(None)) else { return String::new() };
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        s
    }
}
pub fn wallpaper_file(i: usize) -> PathBuf {
    exe_dir().join("wallpapers").join(format!("{}.jpg", WALLPAPERS[i]))
}
/// 지금 화면에 보이는 배경화면 파일
pub fn wallpaper_path() -> Option<PathBuf> {
    Some(PathBuf::from(current_wallpaper())).filter(|p| p.is_file())
}
/// 그림 없이 단색만 쓸 때의 바탕색 (R, G, B)
pub fn wallpaper_color() -> Option<[u8; 3]> {
    let c = unsafe { desktop().ok()?.GetBackgroundColor().ok()? }.0;
    Some([c as u8, (c >> 8) as u8, (c >> 16) as u8])
}
/// 지금 쓰는 배경화면 번호. 우리 것이 아니면 3.
pub fn wallpaper_index() -> usize {
    let now = current_wallpaper().to_lowercase();
    WALLPAPERS.iter().position(|n| now.contains(kit::paths::APP_ID) && now.ends_with(&format!("{n}.jpg"))).unwrap_or(WALLPAPERS.len())
}
/// `path`는 설치된 그림 파일. 번호가 범위를 넘으면 원래 배경화면으로 되돌린다.
pub fn set_wallpaper(i: usize, dir: PathBuf) {
    if wallpaper_index() == WALLPAPERS.len() {
        remember("original-wallpaper", current_wallpaper);
    }
    let path = match WALLPAPERS.get(i) {
        Some(n) => dir.join("wallpapers").join(format!("{n}.jpg")).to_string_lossy().into_owned(),
        None => match recall("original-wallpaper") {
            Some(p) => p,
            None => return,
        },
    };
    unsafe {
        desktop().and_then(|d| d.SetWallpaper(None, &HSTRING::from(path))).log("배경화면");
    }
    if i >= WALLPAPERS.len() {
        let _ = std::fs::remove_file(local_dir().join("original-wallpaper"));
    }
}

// ── 라이트·다크 ──
const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
fn light(name: PCWSTR) -> u32 {
    reg::user_dword(w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), name).unwrap_or(1)
}
fn write_theme(apps: u32, system: u32) {
    reg::set_dword(HKEY_CURRENT_USER, PERSONALIZE, "AppsUseLightTheme", apps).log("테마");
    reg::set_dword(HKEY_CURRENT_USER, PERSONALIZE, "SystemUsesLightTheme", system).log("테마");
    let name = w!("ImmersiveColorSet");
    unsafe {
        SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(name.0 as isize), SMTO_ABORTIFHUNG, 200, None);
    }
}
/// 라이트·다크를 고르면 Windows 앱에도 같이 적용한다. 자동은 원래 설정으로 돌아간다.
pub fn set_appearance(a: Appearance) {
    match a {
        Appearance::Auto => {
            if let Some((apps, system)) = recall("original-theme").as_deref().and_then(|s| s.split_once(',')) {
                write_theme(apps.parse().unwrap_or(1), system.parse().unwrap_or(1));
                let _ = std::fs::remove_file(local_dir().join("original-theme"));
            }
        }
        _ => {
            remember("original-theme", || format!("{},{}", light(w!("AppsUseLightTheme")), light(w!("SystemUsesLightTheme"))));
            let v = (a == Appearance::Light) as u32;
            write_theme(v, v);
        }
    }
}
