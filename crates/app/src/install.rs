//! 관리자 권한이 필요한 설치·제거·업데이트 작업.
use crate::fonts;
use crate::frames::{DLL, NAMED, named};
use kit::paths::{APP_ID, PUBLISHER, install_dir, local_dir, machine_dir, start_menu, system_tool};
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use kit::windows::Win32::Security::*;
use kit::windows::Win32::System::Com::*;
use kit::windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use kit::windows::Win32::System::Threading::*;
use kit::windows::Win32::UI::Shell::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use kit::{LogErr, archive, i18n::t, log, reg, sign};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const EXE: &str = "macos-theme.exe";
/// 설치 화면에 진행 상황을 알린다. wParam은 0~100, lParam은 단계 번호.
pub const WM_PROGRESS: u32 = WM_APP + 20;
const UNINSTALL: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\macos-theme-for-windows";
const TASK_START: &str = "macos-theme-for-windows Start";
const TASK_UPDATE: &str = "macos-theme-for-windows Update";

type Res<T = ()> = std::result::Result<T, String>;
fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub fn exe() -> PathBuf {
    install_dir().join(EXE)
}
pub fn own_bytes() -> Res<Vec<u8>> {
    std::fs::read(std::env::current_exe().map_err(text)?).map_err(text)
}

fn schtasks(args: &[&str]) -> Res {
    use std::os::windows::process::CommandExt;
    let o = Command::new(system_tool("schtasks.exe")).args(args).creation_flags(CREATE_NO_WINDOW.0).output().map_err(text)?;
    if o.status.success() { Ok(()) } else { Err(format!("schtasks {}: {} {}", args[0], o.status, String::from_utf8_lossy(&o.stderr).trim())) }
}

/// 실행 중인 파일은 덮어쓸 수 없으므로 이름을 바꿔 두고 새로 쓴다.
fn replace(path: &Path, data: &[u8]) -> Res {
    if std::fs::read(path).is_ok_and(|old| old == data) {
        return Ok(());
    }
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(text)?;
    }
    if path.exists() {
        let old = path.with_extension("old");
        fonts::remove_later(&old);
        std::fs::rename(path, &old).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    std::fs::write(path, data).map_err(|e| {
        let _ = std::fs::rename(path.with_extension("old"), path);
        format!("{}: {e}", path.display())
    })
}

/// 설치 파일 내용을 설치 폴더에 푼다.
fn unpack(setup: &[u8], progress: &dyn Fn(u32, u32)) -> Res {
    let mut files = archive::read(setup).map_err(|_| "설치 파일이 손상되었습니다".to_string())?;
    // 묶음 안에서만 쓰는 값이다. 풀어 두면 되돌린 뒤 실제 버전과 어긋난다.
    files.retain(|f| f.0 != "version");
    let dir = install_dir();
    let n = files.len() as u32;
    for (i, (name, data)) in files.iter().enumerate() {
        let to = dir.join(name);
        replace(&to, data)?;
        if name != DLL {
            fonts::remove_later(&to.with_extension("old"));
        }
        progress(5 + 35 * (i as u32 + 1) / n, 1);
    }
    name_dll()?;
    // 실행 파일은 마지막에 바꿔, 중간에 끊겨도 이전 버전이 그대로 동작하게 한다.
    replace(&exe(), archive::executable(setup))
}

/// 지금 DLL의 사본을 내용에 맞는 이름으로 두고, 다른 버전의 사본은 치운다.
fn name_dll() -> Res {
    let dir = install_dir();
    let Some(now) = named(&dir) else { return Ok(()) };
    if !now.exists() {
        std::fs::copy(dir.join(DLL), &now).map_err(text)?;
    }
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with(NAMED) && name.ends_with(".dll") && e.path() != now {
            fonts::remove_later(&e.path());
        }
    }
    Ok(())
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
fn task(name: &str, user: &str, elevated: bool, args: &str) -> Res {
    let (user, exe) = (escape(user), escape(&exe().to_string_lossy()));
    let trigger = if elevated { String::new() } else { format!("<LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger>") };
    let level = if elevated { "HighestAvailable" } else { "LeastPrivilege" };
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
<RegistrationInfo><Author>{PUBLISHER}</Author></RegistrationInfo>
<Triggers>{trigger}</Triggers>
<Principals><Principal id="A"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>{level}</RunLevel></Principal></Principals>
<Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>4</Priority><AllowStartOnDemand>true</AllowStartOnDemand></Settings>
<Actions Context="A"><Exec><Command>{exe}</Command><Arguments>{args}</Arguments></Exec></Actions>
</Task>"#
    );
    let file = machine_dir().join("task.xml");
    std::fs::create_dir_all(machine_dir()).map_err(text)?;
    let bytes: Vec<u8> = [0xFEFFu16].into_iter().chain(xml.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    std::fs::write(&file, bytes).map_err(text)?;
    let r = schtasks(&["/create", "/f", "/tn", name, "/xml", &file.to_string_lossy()]);
    let _ = std::fs::remove_file(file);
    r
}

fn shortcut() -> PathBuf {
    start_menu().join("macOS Theme.lnk")
}
fn make_shortcut() -> Result<()> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(exe().as_os_str()))?;
        l.SetArguments(h!("--settings"))?;
        l.SetDescription(&HSTRING::from(t("테마 설정", "Theme Settings")))?;
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(shortcut().as_os_str()), true)
    }
}

/// 업데이트 뒤에도 다시 불러, 새 버전이 요구하는 등록 상태로 맞춘다.
pub fn register(user: &str) -> Res {
    task(TASK_START, user, false, "--autostart")?;
    task(TASK_UPDATE, user, true, "--apply-update")?;
    make_shortcut().map_err(text)?;
    let e = exe();
    let e = e.to_string_lossy();
    for (k, v) in [
        ("DisplayName", APP_ID.to_string()),
        ("DisplayVersion", VERSION.into()),
        ("Publisher", PUBLISHER.into()),
        ("DisplayIcon", format!("{e},0")),
        ("InstallLocation", install_dir().to_string_lossy().into()),
        ("UninstallString", format!("\"{e}\" --uninstall")),
        ("URLInfoAbout", crate::update::REPO.into()),
        ("InstallUser", user.into()),
    ] {
        reg::set_string(HKEY_LOCAL_MACHINE, UNINSTALL, k, &v).map_err(text)?;
    }
    for (k, v) in [("NoModify", 1), ("NoRepair", 1), ("EstimatedSize", 12 * 1024)] {
        reg::set_dword(HKEY_LOCAL_MACHINE, UNINSTALL, k, v).map_err(text)?;
    }
    Ok(())
}
fn installed_user() -> Option<String> {
    reg::string(HKEY_LOCAL_MACHINE, UNINSTALL, "InstallUser")
}

fn notifier(hwnd: isize) -> impl Fn(u32, u32) {
    move |p, step| {
        if hwnd != 0 {
            let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_PROGRESS, WPARAM(p as usize), LPARAM(step as isize)) };
        }
    }
}

/// `--install-machine <창> <사용자 SID> <글꼴 0/1>`
pub fn install(args: &[String]) -> i32 {
    let hwnd = args.first().and_then(|s| s.parse().ok()).unwrap_or(0);
    let user = args.get(1).cloned().unwrap_or_default();
    let with_fonts = args.get(2).is_some_and(|s| s == "1");
    let p = notifier(hwnd);
    let run = || -> Res {
        p(3, 1);
        unpack(&own_bytes()?, &p)?;
        p(50, 2);
        register(&user)?;
        p(62, 3);
        if with_fonts {
            fonts::apply(&install_dir())?;
        }
        p(92, 4);
        Ok(())
    };
    finish("설치", run())
}

/// `--uninstall-machine <창>`
pub fn uninstall(args: &[String]) -> i32 {
    let p = notifier(args.first().and_then(|s| s.parse().ok()).unwrap_or(0));
    let run = || -> Res {
        p(15, 1);
        // 글꼴을 되돌리지 못하면 백업과 프로그램을 지우지 않고 멈춘다.
        fonts::restore()?;
        p(50, 2);
        for n in [TASK_START, TASK_UPDATE] {
            let _ = schtasks(&["/delete", "/f", "/tn", n]);
        }
        let _ = std::fs::remove_file(shortcut());
        reg::delete_tree(HKEY_LOCAL_MACHINE, UNINSTALL);
        p(70, 3);
        remove_dir(&install_dir());
        p(95, 4);
        Ok(())
    };
    finish("제거", run())
}
/// 우리 폴더 안의 파일을 지우고, 실행 중인 것은 재부팅 때 지우도록 예약한다.
fn remove_dir(dir: &Path) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) { remove_dir(&p) } else { fonts::remove_later(&p) }
    }
    if std::fs::remove_dir(dir).is_err() {
        fonts::remove_later(dir);
    }
}

/// `--register`: 업데이트 뒤 새 버전이 등록 정보를 다시 쓴다.
pub fn reregister() -> i32 {
    finish("등록 갱신", installed_user().ok_or("설치 정보가 없습니다".into()).and_then(|u| register(&u)))
}

fn finish(what: &str, r: Res) -> i32 {
    match r {
        Ok(()) => {
            log(&format!("{what} 완료"));
            0
        }
        Err(e) => {
            log(&format!("{what} 실패: {e}"));
            1
        }
    }
}

/// `--fonts on|off`
pub fn switch_fonts(on: bool) -> i32 {
    finish("글꼴 변경", if on { fonts::apply(&install_dir()) } else { fonts::restore() })
}

// ── 업데이트 (예약 작업이 관리자 권한으로 실행) ──

fn result_file() -> PathBuf {
    machine_dir().join("update-result")
}
/// 방금 바꿔 넣은 버전의 코드로 등록 정보를 맞춘다.
fn register_with_new() {
    if !Command::new(exe()).arg("--register").status().is_ok_and(|s| s.success()) {
        log("등록 정보를 갱신하지 못했습니다");
    }
}
/// 일반 권한 프로세스가 만든 파일은 믿지 않는다. 한 번에 읽어 서명을 확인한 그 내용만 설치한다.
pub fn apply_update() -> i32 {
    let run = || -> Res<String> {
        if local_dir().join("update").join("rollback").exists() {
            for (i, file) in [exe(), install_dir().join(DLL)].into_iter().enumerate() {
                let data = match std::fs::read(file.with_extension("old")) {
                    Ok(d) => d,
                    // DLL은 두 버전이 같으면 이전 파일이 없다.
                    Err(_) if i > 0 => continue,
                    Err(_) => return Err("이전 버전이 없습니다".into()),
                };
                let broken = file.with_extension("bad");
                let _ = std::fs::remove_file(&broken);
                std::fs::rename(&file, &broken).map_err(text)?;
                std::fs::write(&file, data).map_err(text)?;
                fonts::remove_later(&broken);
            }
            name_dll()?;
            register_with_new();
            return Ok("rollback".into());
        }
        let (file, signature) = crate::update::staged_files().ok_or("받아 둔 업데이트가 없습니다")?;
        let data = std::fs::read(file).map_err(text)?;
        if !sign::verify(&sign::update_key(), &data, &signature) {
            return Err("업데이트 서명이 올바르지 않습니다".into());
        }
        let files = archive::read(&data).map_err(text)?;
        let version = files.iter().find(|f| f.0 == "version").and_then(|f| String::from_utf8(f.1.clone()).ok()).ok_or("버전 정보가 없습니다")?;
        if !crate::update::newer(&version, VERSION) {
            return Err(format!("{version}은 현재 버전보다 새롭지 않습니다"));
        }
        unpack(&data, &|_, _| {})?;
        register_with_new();
        Ok(version)
    };
    let _ = std::fs::create_dir_all(machine_dir());
    let r = run();
    let line = match &r {
        Ok(v) => format!("ok {v}"),
        Err(e) => format!("error {e}"),
    };
    log(&format!("업데이트 적용: {line}"));
    let _ = std::fs::write(result_file(), line);
    r.is_err() as i32
}
/// 예약 작업을 실행하고 끝날 때까지 기다린다. 일반 권한에서 부른다.
pub fn run_update_task() -> Res<String> {
    let stamp = || std::fs::metadata(result_file()).and_then(|m| m.modified()).ok();
    let before = stamp();
    if schtasks(&["/run", "/tn", TASK_UPDATE]).is_err() {
        elevate(&["--apply-update"])?;
    }
    for _ in 0..150 {
        if stamp() != before {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let s = std::fs::read_to_string(result_file()).map_err(text)?;
            return s.strip_prefix("ok ").map(String::from).ok_or(s);
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Err("업데이트가 제시간에 끝나지 않았습니다".into())
}

/// 관리자 권한으로 자신을 다시 실행하고 끝날 때까지 기다린다.
pub fn elevate(args: &[&str]) -> Res {
    let exe = HSTRING::from(std::env::current_exe().map_err(text)?.as_os_str());
    let line = HSTRING::from(args.iter().map(|a| if a.is_empty() || a.contains(' ') { format!("\"{a}\"") } else { a.to_string() }).collect::<Vec<_>>().join(" "));
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(line.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut i).map_err(|_| t("관리자 권한이 필요합니다.", "Administrator permission is required.").to_string())?;
        WaitForSingleObject(i.hProcess, INFINITE);
        let mut code = 1;
        GetExitCodeProcess(i.hProcess, &mut code).log("종료 코드");
        let _ = CloseHandle(i.hProcess);
        if code == 0 {
            Ok(())
        } else {
            log(&format!("관리자 작업 실패: 종료 코드 {code:#x}"));
            Err(t("작업을 마치지 못했습니다. 로그를 확인해 주세요.", "The task did not finish. Please check the log.").into())
        }
    }
}
/// 현재 사용자의 SID. PC나 계정 이름을 바꿔도 달라지지 않는다.
pub fn user_sid() -> String {
    let get = || -> Result<String> {
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
            // SID 최대 길이보다 넉넉한, 8바이트로 정렬된 공간.
            let mut b = [0u64; 32];
            let mut n = 0;
            let r = GetTokenInformation(token, TokenUser, Some(b.as_mut_ptr().cast()), size_of_val(&b) as u32, &mut n);
            let _ = CloseHandle(token);
            r?;
            let mut p = PWSTR::null();
            ConvertSidToStringSidW((*b.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut p)?;
            let s = p.to_string().unwrap_or_default();
            LocalFree(Some(HLOCAL(p.0.cast())));
            Ok(s)
        }
    };
    get().log("사용자 SID").unwrap_or_default()
}

pub fn restart_windows() {
    Command::new(system_tool("shutdown.exe")).args(["/r", "/t", "0"]).spawn().log("다시 시작");
}
/// 설치 프로그램을 관리자로 실행했더라도 셸은 일반 권한으로 띄운다.
pub fn launch_as_user() {
    let mut c = if unsafe { IsUserAnAdmin() }.as_bool() {
        let mut c = Command::new(kit::paths::windows_dir().join("explorer.exe"));
        c.arg(exe());
        c
    } else {
        Command::new(exe())
    };
    c.spawn().log("테마 시작");
}
