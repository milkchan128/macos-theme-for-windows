use std::path::PathBuf;

pub const APP_ID: &str = "macos-theme-for-windows";
pub const PUBLISHER: &str = "MLKC-STUDIO";

fn env_dir(var: &str) -> PathBuf {
    std::env::var_os(var).map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}
fn ensure(p: PathBuf) -> PathBuf {
    let _ = std::fs::create_dir_all(&p);
    p
}
/// 사용자 설정. 로밍되어도 되는 값만 둔다.
pub fn config_dir() -> PathBuf {
    ensure(env_dir("APPDATA").join(APP_ID))
}
/// 로그, 아이콘 캐시, 충돌 기록처럼 이 PC에만 의미가 있는 값.
pub fn local_dir() -> PathBuf {
    ensure(env_dir("LOCALAPPDATA").join(APP_ID))
}
pub fn log_file() -> PathBuf {
    local_dir().join("app.log")
}
pub fn install_dir() -> PathBuf {
    env_dir("ProgramFiles").join(APP_ID)
}
/// 관리자만 쓸 수 있는 설치 상태와 원래 설정 백업.
pub fn machine_dir() -> PathBuf {
    env_dir("ProgramData").join(APP_ID)
}
pub fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_default()
}
