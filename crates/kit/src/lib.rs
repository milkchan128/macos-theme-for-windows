//! 셸, 설정, 설치 화면이 함께 쓰는 렌더링·창·설정 공통부.
pub mod archive;
pub mod config;
pub mod fontpack;
pub mod gfx;
pub mod glass;
pub mod http;
pub mod i18n;
pub mod icons;
pub mod image;
pub mod motion;
pub mod paths;
pub mod reg;
pub mod sign;
pub mod text;
pub mod theme;
pub mod window;

pub use windows;
pub use windows::core::{Result, w};
pub use windows_numerics::{Matrix3x2, Vector2, Vector3};

/// 실패해도 화면이 계속 떠 있어야 하는 호출의 오류를 로그로만 남긴다.
pub trait LogErr<T> {
    fn log(self, what: &str) -> Option<T>;
}
impl<T, E: std::fmt::Display> LogErr<T> for std::result::Result<T, E> {
    fn log(self, what: &str) -> Option<T> {
        match self {
            Ok(v) => Some(v),
            Err(e) => {
                log(&format!("{what}: {e}"));
                None
            }
        }
    }
}

/// `%LOCALAPPDATA%` 아래 로그 파일에 한 줄 추가한다. 시각은 KST로 고정한다.
pub fn log(msg: &str) {
    use std::io::Write;
    let path = paths::log_file();
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 512 * 1024) {
        let _ = std::fs::rename(&path, path.with_extension("old.log"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} [{}] {msg}", i18n::kst_stamp(), std::process::id());
    }
}
