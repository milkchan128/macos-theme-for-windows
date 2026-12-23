//! GitHub Releases에서 새 버전을 찾아 받아 둔다. 설치는 `install::apply_update`가 맡는다.
use crate::install::{self, VERSION};
use crate::{state, watchdog};
use kit::paths::local_dir;
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::{LogErr, http, log, sign};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant, SystemTime};

pub const REPO: &str = "https://github.com/milkchan128/macos-theme-for-windows";
const SETUP: &str = "macos-theme-for-windows-setup.exe";
const LIMIT: usize = 128 << 20;

fn dir() -> PathBuf {
    local_dir().join("update")
}

pub fn newer(a: &str, b: &str) -> bool {
    let p = |s: &str| -> Option<Vec<u32>> { s.trim().trim_start_matches('v').split('.').map(|n| n.parse().ok()).collect() };
    matches!((p(a), p(b)), (Some(a), Some(b)) if a > b)
}

pub struct Release {
    pub version: String,
    signature: Vec<u8>,
}
/// 새 버전이 없으면 `Ok(None)`.
pub fn check() -> Result<Option<Release>, String> {
    let _ = std::fs::write(local_dir().join("last-check"), "");
    let body = match http::get(&format!("{REPO}/releases/latest/download/latest.json"), 64 << 10, |_| {}) {
        Ok(b) => b,
        // 아직 공개한 릴리스가 없다.
        Err(e) if e.code() == http::NOT_FOUND => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let v: serde_json::Value = serde_json::from_slice(&body).map_err(|e| e.to_string())?;
    let field = |k: &str| v[k].as_str().map(String::from).ok_or(format!("{k} 없음"));
    let version = field("version")?;
    let signature = sign::from_hex(&field("signature")?).ok_or("서명 형식 오류")?;
    Ok(newer(&version, VERSION).then_some(Release { version, signature }))
}
pub fn download(r: &Release, progress: impl FnMut(f32)) -> Result<(), String> {
    let data = http::get(&format!("{REPO}/releases/download/v{}/{SETUP}", r.version), LIMIT, progress).map_err(|e| e.to_string())?;
    if !sign::verify(&sign::update_key(), &data, &r.signature) {
        return Err("서명이 맞지 않아 버렸습니다".into());
    }
    let save = || -> std::io::Result<()> {
        std::fs::create_dir_all(dir())?;
        let _ = std::fs::remove_file(dir().join("rollback"));
        std::fs::write(dir().join(SETUP), data)?;
        std::fs::write(dir().join("signature"), sign::to_hex(&r.signature))?;
        std::fs::write(dir().join("version"), &r.version)
    };
    save().map_err(|e| e.to_string())
}
pub fn staged_files() -> Option<(PathBuf, Vec<u8>)> {
    let sig = sign::from_hex(&std::fs::read_to_string(dir().join("signature")).ok()?)?;
    Some((dir().join(SETUP), sig))
}
/// 받아 두고 아직 설치하지 않은 버전.
pub fn staged() -> Option<String> {
    let v = std::fs::read_to_string(dir().join("version")).ok()?;
    (newer(&v, VERSION) && dir().join(SETUP).exists()).then_some(v)
}
fn clear() {
    let _ = std::fs::remove_dir_all(dir());
}

/// 되돌린 적이 있어 자동으로는 다시 받지 않는 버전.
const SKIP: &str = "skip-version";

/// 하루에 한 번만 확인한다.
pub fn due() -> bool {
    let recent = std::fs::metadata(local_dir().join("last-check"))
        .and_then(|m| m.modified())
        .is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|d| d < Duration::from_secs(23 * 3600)));
    !recent && staged().is_none()
}
/// `--check-update`: 잠깐 떴다 사라지는 프로세스에서 조용히 받아 둔다.
pub fn background() -> i32 {
    match check() {
        Ok(Some(r)) if std::fs::read_to_string(local_dir().join(SKIP)).is_ok_and(|v| v == r.version) => {}
        Ok(Some(r)) => {
            log(&format!("새 버전 {} 발견", r.version));
            download(&r, |_| {}).log("업데이트 내려받기");
        }
        Ok(None) => {}
        Err(e) => log(&format!("업데이트 확인 실패: {e}")),
    }
    0
}

pub const JUST_UPDATED: &str = "just-updated";

/// `--finish-update`: 새 버전으로 바꾸고 셸을 다시 시작한다.
pub fn finish() -> i32 {
    let ok = match install::run_update_task() {
        Ok(v) => {
            log(&format!("업데이트 완료: {v}"));
            state::set_flag(JUST_UPDATED, true);
            true
        }
        Err(e) => {
            log(&format!("업데이트 실패: {e}"));
            false
        }
    };
    clear();
    stop_shell();
    Command::new(install::exe()).spawn().log("다시 시작");
    !ok as i32
}
/// 새 버전이 계속 실패할 때 감시 프로세스가 부른다. 되돌렸으면 true.
pub fn roll_back() -> bool {
    if !state::flag(JUST_UPDATED) {
        return false;
    }
    state::set_flag(JUST_UPDATED, false);
    let _ = std::fs::write(local_dir().join(SKIP), VERSION);
    let _ = std::fs::create_dir_all(dir());
    let _ = std::fs::write(dir().join("rollback"), "");
    let r = install::run_update_task();
    clear();
    log(&format!("이전 버전으로 되돌리기: {r:?}"));
    r.is_ok()
}

/// 셸과 감시 프로세스가 모두 끝날 때까지 기다린다.
pub fn stop_shell() {
    let Some(h) = watchdog::hub() else { return };
    let _ = unsafe { PostMessageW(Some(h), crate::shell::WM_STOP, WPARAM(0), LPARAM(0)) };
    let until = Instant::now() + Duration::from_secs(4);
    while Instant::now() < until && watchdog::running() {
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::newer;
    #[test]
    fn 버전을_숫자로_비교한다() {
        assert!(newer("0.10.0", "0.9.9") && newer("v1.0.0", "0.9.0"));
        assert!(!newer("0.1.0", "0.1.0") && !newer("0.0.9", "0.1.0") && !newer("abc", "0.1.0"));
    }
}
