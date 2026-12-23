//! 시스템 글꼴 교체와 복원. 관리자 권한에서 실행된다.
use kit::fontpack;
use kit::gfx::gfx;
use kit::paths::{machine_dir, windows_dir};
use kit::text::{self, Weight};
use kit::windows::Win32::Graphics::DirectWrite::*;
use kit::windows::Win32::Storage::FileSystem::*;
use kit::windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use kit::windows::core::*;
use kit::{log, reg};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts";
const OURS: &str = "macos-theme UI (TrueType)";
/// 우리 묶음이 대신하는 등록 항목. 얇은 굵기와 기울임꼴은 원래 것을 그대로 둔다.
const REPLACED: [&str; 6] = [
    "Segoe UI (TrueType)",
    "Segoe UI Bold (TrueType)",
    "Segoe UI Semibold (TrueType)",
    "Segoe UI Variable (TrueType)",
    "Malgun Gothic (TrueType)",
    "Malgun Gothic Bold (TrueType)",
];

fn backup_file() -> PathBuf {
    machine_dir().join("fonts-backup.json")
}
fn fonts_dir() -> PathBuf {
    windows_dir().join("Fonts")
}
pub fn applied() -> bool {
    reg::string(HKEY_LOCAL_MACHINE, KEY, OURS).is_some()
}

/// 설치된 글꼴의 실제 파일을 읽는다.
fn installed_file(family: &str, weight: Weight) -> Option<Vec<u8>> {
    let w = match weight {
        Weight::Regular => 400,
        Weight::Medium => 500,
        Weight::Semibold => 600,
        Weight::Bold => 700,
    };
    unsafe {
        let mut col = None;
        gfx().dwrite.cast::<IDWriteFactory>().ok()?.GetSystemFontCollection(&mut col, false).ok()?;
        let col: IDWriteFontCollection = col?;
        let (mut i, mut found) = (0, BOOL(0));
        col.FindFamilyName(&HSTRING::from(family), &mut i, &mut found).ok()?;
        let font = col.GetFontFamily(i).ok()?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT(w), DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).ok()?;
        let face = font.CreateFontFace().ok()?;
        let mut n = 1;
        let mut file = None;
        face.GetFiles(&mut n, Some(&mut file)).ok()?;
        let file: IDWriteFontFile = file?;
        let (mut key, mut len) = (std::ptr::null_mut(), 0);
        file.GetReferenceKey(&mut key, &mut len).ok()?;
        let local: IDWriteLocalFontFileLoader = file.GetLoader().ok()?.cast().ok()?;
        let mut path = vec![0u16; local.GetFilePathLengthFromKey(key, len).ok()? as usize + 1];
        local.GetFilePathFromKey(key, len, &mut path).ok()?;
        std::fs::read(String::from_utf16_lossy(&path[..path.len() - 1])).ok()
    }
}

/// 이 PC에 Apple SD Gothic Neo가 있으면 그것으로, 없으면 함께 설치한 Pretendard로 만든다.
fn build(dir: &Path) -> Option<(Vec<u8>, &'static str)> {
    let faces = fontpack::system_faces();
    if let Some(names) = text::apple_family() {
        let pick = |w: Weight| names.iter().find(|n| n.0 == w).and_then(|n| installed_file(&n.1, w));
        let files: Option<Vec<_>> = [Weight::Regular, Weight::Semibold, Weight::Bold].into_iter().map(pick).collect();
        if let Some(p) = files.and_then(|f| fontpack::build(&f, &faces)) {
            return Some((p, "Apple SD Gothic Neo"));
        }
        log("설치된 Apple 글꼴 파일 형식을 읽지 못해 Pretendard를 씁니다");
    }
    let files: Option<Vec<_>> = ["Regular", "SemiBold", "Bold"].iter().map(|w| std::fs::read(dir.join(format!("fonts/Pretendard-{w}.otf"))).ok()).collect();
    fontpack::build(&files?, &faces).map(|p| (p, "Pretendard"))
}

/// 재부팅 뒤에 적용된다.
pub fn apply(dir: &Path) -> std::result::Result<(), String> {
    let (pack, name) = build(dir).ok_or("글꼴 묶음을 만들지 못했습니다")?;
    let id = kit::sign::sha256(&pack).map_err(|e| e.to_string())?;
    let before = reg::string(HKEY_LOCAL_MACHINE, KEY, OURS);
    let id = format!("macos-theme-{}", kit::sign::to_hex(&id[..4]));
    if before.as_ref().is_some_and(|b| b.starts_with(&id) && fonts_dir().join(b).exists()) {
        return Ok(());
    }
    // 재부팅 때 지우도록 예약해 둔 예전 파일과 이름이 겹치면 새 글꼴이 사라지므로 매번 다른 이름을 쓴다.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let file = format!("{id}-{now:x}.ttc");
    std::fs::write(fonts_dir().join(&file), pack).map_err(|e| format!("글꼴 저장: {e}"))?;
    if !backup_file().exists() {
        let old: BTreeMap<&str, String> = REPLACED.iter().filter_map(|n| Some((*n, reg::string(HKEY_LOCAL_MACHINE, KEY, n)?))).collect();
        let json = serde_json::to_string_pretty(&old).map_err(|e| e.to_string())?;
        // 백업을 남기지 못하면 등록을 바꾸지 않는다.
        std::fs::create_dir_all(machine_dir()).and_then(|_| std::fs::write(backup_file(), json)).map_err(|e| format!("글꼴 백업: {e}"))?;
    }
    // 새 글꼴을 먼저 등록한 뒤에 원래 항목을 비운다.
    reg::set_string(HKEY_LOCAL_MACHINE, KEY, OURS, &file).map_err(|e| e.to_string())?;
    for n in REPLACED {
        reg::set_string(HKEY_LOCAL_MACHINE, KEY, n, "").map_err(|e| e.to_string())?;
    }
    if let Some(b) = before.filter(|b| *b != file) {
        remove_later(&fonts_dir().join(b));
    }
    log(&format!("시스템 글꼴: {name} ({file})"));
    Ok(())
}

pub fn restore() -> std::result::Result<(), String> {
    let Some(ours) = reg::string(HKEY_LOCAL_MACHINE, KEY, OURS) else { return Ok(()) };
    let json = std::fs::read_to_string(backup_file()).map_err(|e| format!("글꼴 백업 읽기: {e}"))?;
    let old: BTreeMap<String, String> = serde_json::from_str(&json).map_err(|e| e.to_string())?;
    for (n, v) in &old {
        reg::set_string(HKEY_LOCAL_MACHINE, KEY, n, v).map_err(|e| e.to_string())?;
    }
    for n in REPLACED.iter().filter(|n| !old.contains_key(**n)) {
        reg::delete_value(HKEY_LOCAL_MACHINE, KEY, n);
    }
    reg::delete_value(HKEY_LOCAL_MACHINE, KEY, OURS);
    remove_later(&fonts_dir().join(ours));
    let _ = std::fs::remove_file(backup_file());
    Ok(())
}

/// 쓰는 중이라 지울 수 없는 파일은 다음 부팅 때 지운다.
pub fn remove_later(p: &Path) {
    if std::fs::remove_file(p).is_ok() || !p.exists() {
        return;
    }
    // 재부팅 전에 다시 설치해도 새 파일이 지워지지 않도록 이름을 바꾼 뒤 예약한다.
    let aside = p.with_extension(format!("{}.del", std::process::id()));
    let target = if p.is_file() && std::fs::rename(p, &aside).is_ok() { aside.as_path() } else { p };
    let _ = unsafe { MoveFileExW(&HSTRING::from(target.as_os_str()), None, MOVEFILE_DELAY_UNTIL_REBOOT) };
}
