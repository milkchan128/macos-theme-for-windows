//! Dock에 올릴 앱 그림과 macOS 기본 배치. 그림은 `icons\dock\<이름>.png`이다.
use crate::apps::{self, APPS, Identity, Pixels};
use kit::config::{Config, Icons, Pin};
use kit::windows::Win32::UI::Shell::*;
use kit::windows::core::*;
use std::path::Path;

/// (앱을 알아보는 이름들, 그림). 이름은 앱 ID 전체, 스토어 패키지 이름, 실행 파일 이름 가운데 하나이고 모두 소문자다.
const LOOKS: &[(&[&str], &str)] = &[
    (&[APPS], "apps"),
    (&["microsoft.windows.explorer", "explorer.exe"], "file-manager"),
    (&["msedge", "msedge.exe"], "microsoft-edge"),
    (&["chrome", "chrome.exe"], "google-chrome"),
    (&["308046b0af4a39cb", "firefox.exe"], "firefox"),
    (&["brave", "brave.exe"], "brave"),
    (&["operastable", "opera.exe"], "opera"),
    (&["vivaldi", "vivaldi.exe"], "vivaldi"),
    (&["microsoft.outlookforwindows", "microsoft.windowscommunicationsapps", "olk.exe"], "internet-mail"),
    (&["microsoft.office.outlook.exe.15", "outlook.exe"], "ms-outlook"),
    (&["microsoft.office.winword.exe.15", "winword.exe"], "ms-word"),
    (&["microsoft.office.excel.exe.15", "excel.exe"], "ms-excel"),
    (&["microsoft.office.powerpnt.exe.15", "powerpnt.exe"], "ms-powerpoint"),
    (&["microsoft.office.onenote.exe.15", "onenote.exe"], "ms-onenote"),
    (&["microsoft.microsoftofficehub"], "ms-office"),
    (&["msteams", "ms-teams.exe"], "teams-for-linux"),
    (&["microsoft.windows.photos", "photos.exe"], "shotwell"),
    (&["microsoft.windowscamera", "windowscamera.exe"], "accessories-camera"),
    (&["microsoft.yourphone", "phoneexperiencehost.exe"], "preferences-kde-connect"),
    (&["microsoft.todos", "todo.exe"], "gnome-todo"),
    (&["microsoft.microsoftstickynotes", "microsoft.notes.exe"], "notes"),
    (&["microsoft.zunemusic", "microsoft.media.player.exe"], "gnome-music"),
    (&["microsoft.gamingapp", "xboxpcapp.exe"], "applications-games"),
    (&["microsoft.windowsstore", "winstore.app.exe"], "softwarecenter"),
    (&["windows.immersivecontrolpanel", "systemsettings.exe"], "preferences-system"),
    (&["microsoft.windowscalculator", "calculatorapp.exe"], "calc"),
    (&["microsoft.windowsalarms", "time.exe"], "preferences-system-time"),
    (&["microsoft.bingweather"], "indicator-weather"),
    (&["microsoft.bingnews"], "newsflash"),
    (&["microsoft.windowsterminal", "windowsterminal.exe", "cmd.exe", "powershell.exe", "pwsh.exe"], "Terminal"),
    (&["microsoft.windowsnotepad", "notepad.exe"], "accessories-text-editor"),
    (&["microsoft.paint", "mspaint.exe"], "gnome-paint"),
    (&["microsoft.screensketch", "snippingtool.exe"], "accessories-screenshot"),
    (&["microsoft.windowssoundrecorder", "soundrec.exe"], "gnome-sound-recorder"),
    (&["taskmgr.exe"], "utilities-system-monitor"),
    (&["microsoft.gethelp"], "help"),
    (&["microsoft.copilot", "copilot.exe"], "copilot"),
    (&["com.squirrel.discord.discord", "discord.exe"], "discord"),
    (&["microsoft.visualstudiocode", "code.exe"], "visual-studio-code"),
    (&["valve.steam.client", "steam.exe", "steamwebhelper.exe"], "steam"),
    (&["spotifyab.spotifymusic", "spotify", "spotify.exe"], "spotify-client"),
    (&["kakaotalk.exe"], "kakaotalk"),
    (&["notion.id", "notion.exe"], "notion"),
    (&["com.squirrel.slack.slack", "slack.exe"], "slack"),
    (&["5319275a.whatsappdesktop", "whatsapp.exe"], "whatsapp"),
    (&["telegrammessengerllp.telegramdesktop", "telegram.exe"], "telegram"),
    (&["zoom.umx", "zoom.exe"], "Zoom"),
    (&["obs64.exe"], "obs"),
    (&["claude", "claude.exe"], "claude"),
    (&["vlc.exe"], "vlc"),
    (&["figma.exe"], "figma"),
    (&["githubdesktop.exe"], "github-desktop"),
    (&["blender.exe"], "blender"),
    (&["filezilla.exe"], "filezilla"),
    (&["qbittorrent.exe"], "qbittorrent"),
    (&["obsidian.exe"], "obsidian"),
    (&["postman.exe"], "postman"),
    (&["pycharm64.exe"], "pycharm"),
    (&["idea64.exe"], "idea"),
    (&["webstorm64.exe"], "webstorm"),
    (&["rider64.exe"], "rider"),
    (&["clion64.exe"], "clion"),
    (&["goland64.exe"], "goland"),
    (&["studio64.exe"], "android-studio"),
    (&["battle.net.exe"], "battlenet"),
    (&["minecraftlauncher.exe"], "minecraft"),
    (&["robloxplayerbeta.exe"], "roblox"),
    (&["unity hub.exe"], "unityhub"),
    (&["unrealeditor.exe"], "unreal-editor"),
    (&["zed.exe"], "zed"),
];

/// 이 앱에 쓸 그림 이름. 브라우저로 설치한 웹 앱은 브라우저 그림을 쓰지 않는다.
fn name(id: &Identity) -> Option<&'static str> {
    let aumid = id.aumid.as_deref().unwrap_or_default().to_lowercase();
    if aumid.contains("_crx") {
        return None;
    }
    let exe = id.exe.as_deref().and_then(|e| Path::new(e).file_name()).map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    // 스토어 앱 ID는 `패키지_게시자!앱` 모양이다.
    let package = aumid.split('_').next().unwrap_or_default();
    let find = |k: &str| LOOKS.iter().find(|(keys, _)| !k.is_empty() && keys.contains(&k)).map(|(_, n)| *n);
    find(&aumid).or_else(|| find(package)).or_else(|| find(&exe))
}
/// macOS 모양 그림. 이미 둥근 판까지 그려져 있어 그대로 쓴다. 설정에서 Windows 아이콘을 골랐거나 모르는 앱이면 None.
pub fn picture(id: &Identity) -> Option<Pixels> {
    let own = id.exe.as_deref() == Some(APPS);
    if Config::load().icons == Icons::Windows && !own {
        return None;
    }
    let png = std::fs::read(kit::paths::exe_dir().join("icons").join("dock").join(format!("{}.png", name(id)?))).ok()?;
    let data = kit::image::cover_bytes(&png, 256, 256).ok()?;
    Some(Pixels { data, w: 256, h: 256 })
}

// ── 기본 배치 ──

/// macOS의 처음 Dock 순서(Finder, 앱, Safari, 메시지, 메일, 사진, FaceTime, 전화, 미리 알림, 메모, 음악, 게임, App Store, 시스템 설정)에 맞춘 Windows 앱.
/// 앞의 세 칸은 `default_pins`가 채운다. 깔려 있지 않은 앱은 건너뛴다.
const ORDER: &[&str] = &[
    "MSTeams_8wekyb3d8bbwe!MSTeams",
    "Microsoft.OutlookForWindows_8wekyb3d8bbwe!Microsoft.OutlookforWindows",
    "Microsoft.Windows.Photos_8wekyb3d8bbwe!App",
    "Microsoft.WindowsCamera_8wekyb3d8bbwe!App",
    "Microsoft.YourPhone_8wekyb3d8bbwe!App",
    "Microsoft.Todos_8wekyb3d8bbwe!App",
    "Microsoft.MicrosoftStickyNotes_8wekyb3d8bbwe!App",
    "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
    "Microsoft.GamingApp_8wekyb3d8bbwe!Microsoft.Xbox.App",
    "Microsoft.WindowsStore_8wekyb3d8bbwe!App",
    "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel",
];

/// Launchpad에서의 순서. 기본 앱을 macOS 순서대로 앞에, Windows 관리 도구를 맨 뒤에 놓는다.
pub fn rank(aumid: &str) -> usize {
    let first = ["Microsoft.Windows.Explorer", "MSEdge"];
    if let Some(i) = first.iter().chain(ORDER).position(|a| a.eq_ignore_ascii_case(aumid)) {
        return i;
    }
    // System32, SysWOW64, Windows 폴더를 가리키는 ID
    let tool = ["{1AC14E77", "{D65231B0", "{F38BF404", "Microsoft.Windows.AdministrativeTools", "Microsoft.Windows.Shell.RunDialog"].iter().any(|p| aumid.starts_with(p));
    if tool { 1000 } else { 100 }
}

fn store(aumid: &str) -> Option<Pin> {
    let p = Pin { launch: format!(r"shell:AppsFolder\{aumid}"), aumid: Some(aumid.into()), ..Default::default() };
    apps::exists(&p.launch).then_some(p)
}
fn explorer() -> Pin {
    let win = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    Pin { launch: format!(r"{win}\explorer.exe"), aumid: Some("Microsoft.Windows.Explorer".into()), ..Default::default() }
}
/// 기본 브라우저. 작업 표시줄에 고정되어 있었다면 그 항목을 그대로 쓴다.
fn browser(taskbar: &[Pin]) -> Option<Pin> {
    let mut b = [0u16; 1024];
    let mut n = b.len() as u32;
    let exe = unsafe { AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, w!("https"), w!("open"), Some(PWSTR(b.as_mut_ptr())), &mut n) }
        .is_ok()
        .then(|| String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1)]))
        .filter(|e| Path::new(e).is_file() && !e.to_lowercase().ends_with(r"\msedge.exe"));
    let Some(exe) = exe else { return store("MSEdge") };
    Some(taskbar.iter().find(|p| p.launch.eq_ignore_ascii_case(&exe)).cloned().unwrap_or(Pin { launch: exe, ..Default::default() }))
}
fn merge(to: &mut Vec<Pin>, from: impl IntoIterator<Item = Pin>, max: usize) {
    for p in from {
        let id = Identity::of_pin(&p);
        if to.len() < max && !to.iter().any(|q| Identity::of_pin(q).same(&id)) {
            to.push(p);
        }
    }
}
/// 처음 보여 줄 앱. macOS 기본 순서 뒤에, 작업 표시줄에 고정해 둔 나머지 앱을 붙인다.
pub fn default_pins() -> Vec<Pin> {
    let taskbar = apps::taskbar_pins();
    let mut v = vec![explorer(), Pin { launch: APPS.into(), ..Default::default() }];
    merge(&mut v, browser(&taskbar), usize::MAX);
    merge(&mut v, ORDER.iter().filter_map(|a| store(a)), usize::MAX);
    merge(&mut v, taskbar, usize::MAX);
    v
}
/// 0.6.0까지 쓰던 처음 배치. 사용자가 손대지 않은 배치인지 알아보는 데만 쓴다.
fn old_pins() -> Vec<Pin> {
    let mut v = vec![explorer()];
    merge(&mut v, apps::taskbar_pins(), usize::MAX);
    merge(&mut v, ["MSEdge", ORDER[9], ORDER[10]].into_iter().filter_map(store), 8);
    v
}
/// 처음 실행이거나 이전 버전의 처음 배치 그대로면 새 배치로 바꾼다. 사용자가 고친 배치는 그대로 둔다. 바꿀 것이 있으면 true.
pub fn arrange(c: &mut Config) -> bool {
    if c.dock_layout >= 1 && c.dock_pins.is_some() {
        return false;
    }
    let same = |a: &[Pin], b: &[Pin]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Identity::of_pin(a).same(&Identity::of_pin(b)));
    if c.dock_pins.as_ref().is_none_or(|p| same(p, &old_pins())) {
        c.dock_pins = Some(default_pins());
    }
    c.dock_layout = 1;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    fn id(aumid: Option<&str>, exe: Option<&str>) -> Identity {
        Identity { aumid: aumid.map(Into::into), exe: exe.map(Into::into) }
    }
    #[test]
    fn 앱에_맞는_그림을_고른다() {
        assert_eq!(name(&id(Some(ORDER[9]), None)), Some("softwarecenter"));
        assert_eq!(name(&id(Some("MSEdge"), None)), Some("microsoft-edge"));
        assert_eq!(name(&id(None, Some(r"C:\Program Files\Google\Chrome\Application\Chrome.exe"))), Some("google-chrome"));
        assert_eq!(name(&id(Some("Chrome._crx_abc"), Some(r"C:\a\chrome.exe"))), None);
        assert_eq!(name(&id(None, Some(APPS))), Some("apps"));
        assert_eq!(name(&id(None, Some(r"C:\a\unknown.exe"))), None);
        assert_eq!(name(&id(None, None)), None);
    }
    #[test]
    fn 그림이_모두_있고_이름이_겹치지_않는다() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/dock");
        let mut seen = std::collections::HashSet::new();
        for (keys, n) in LOOKS {
            assert!(dir.join(format!("{n}.png")).is_file(), "{n}");
            for k in *keys {
                assert_eq!(*k, k.to_lowercase());
                assert!(seen.insert(*k), "{k}");
            }
        }
        assert!(ORDER.iter().all(|a| name(&id(Some(a), None)).is_some()));
    }
}
