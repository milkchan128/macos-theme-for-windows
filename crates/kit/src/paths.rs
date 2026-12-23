use std::path::PathBuf;
use std::sync::OnceLock;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::*;
use windows::core::GUID;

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
static ELEVATED: OnceLock<()> = OnceLock::new();
/// 관리자 권한으로 도는 역할은 사용자가 바꿔치기할 수 있는 폴더에 로그를 쓰지 않는다.
pub fn use_machine_log() {
    let _ = ELEVATED.set(());
}
pub fn log_file() -> PathBuf {
    if ELEVATED.get().is_some() { ensure(machine_dir()).join("admin.log") } else { local_dir().join("app.log") }
}
/// 환경 변수는 일반 권한에서 바꿀 수 있으므로 시스템 위치는 Windows에 직접 묻는다.
fn known(id: &GUID, fallback: &str) -> PathBuf {
    unsafe {
        let Ok(p) = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) else { return fallback.into() };
        let s = p.to_string().unwrap_or_else(|_| fallback.into());
        CoTaskMemFree(Some(p.0.cast()));
        s.into()
    }
}
pub fn install_dir() -> PathBuf {
    known(&FOLDERID_ProgramFiles, r"C:\Program Files").join(APP_ID)
}
/// 설치 상태와 원래 설정 백업. Program Files 아래라 관리자만 쓸 수 있다.
pub fn machine_dir() -> PathBuf {
    install_dir().join("state")
}
pub fn windows_dir() -> PathBuf {
    known(&FOLDERID_Windows, r"C:\Windows")
}
pub fn system_tool(name: &str) -> PathBuf {
    known(&FOLDERID_System, r"C:\Windows\System32").join(name)
}
pub fn start_menu() -> PathBuf {
    known(&FOLDERID_CommonPrograms, r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs")
}
pub fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)).unwrap_or_default()
}
