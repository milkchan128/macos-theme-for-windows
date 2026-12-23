//! 우리가 바꾸기 전의 Windows 상태와 안전 모드 표시.
use kit::paths::local_dir;
use std::path::PathBuf;

fn taskbar_file() -> PathBuf {
    local_dir().join("taskbar-autohide")
}
/// 처음 숨길 때의 값만 기록한다. 우리가 바꾼 값을 원래 값으로 착각하지 않기 위해서다.
pub fn remember_taskbar(autohide: bool) {
    if !taskbar_file().exists() {
        let _ = std::fs::write(taskbar_file(), if autohide { "1" } else { "0" });
    }
}
pub fn original_autohide() -> bool {
    std::fs::read_to_string(taskbar_file()).is_ok_and(|s| s.trim() == "1")
}

fn safe_file() -> PathBuf {
    local_dir().join("safe-mode")
}
pub fn safe_mode() -> bool {
    safe_file().exists()
}
pub fn set_safe_mode(on: bool) {
    if on {
        let _ = std::fs::write(safe_file(), "");
    } else {
        let _ = std::fs::remove_file(safe_file());
    }
}
