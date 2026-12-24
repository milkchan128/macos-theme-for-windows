//! 시스템 아이콘팩 고르기와 7TSP 팩 불러오기. 바꾸는 일은 탐색기 안의 DLL이 하고, 여기서는 `<모듈>\<번호>.ico` 폴더를 준비한다.
use kit::config::{Config, Icons};
use kit::i18n::t;
use kit::paths::{exe_dir, local_dir, system_tool};
use kit::windows::Win32::System::Registry::HKEY_CURRENT_USER;
use kit::{LogErr, reg, sign};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

const ALL_FOLDERS: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\Shell\Bags\AllFolders\Shell";

type Res<T = ()> = Result<T, String>;
fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn packs() -> PathBuf {
    local_dir().join("icon-packs")
}
/// 지금 설정에서 쓸 폴더. Windows 기본 아이콘을 쓰면 None.
pub fn dir(c: &Config) -> Option<PathBuf> {
    match c.icons {
        Icons::Mac => Some(exe_dir().join("icons")),
        Icons::Pack => Some(packs().join(&c.icon_pack.as_ref()?.id)),
        Icons::Windows => None,
    }
    .filter(|d| d.is_dir() && crate::policy::verified())
}
/// Dock에 쓸, 지금 팩의 그림. 번호는 imageres.dll의 아이콘 번호다.
pub fn picture(id: u32) -> Option<crate::apps::Pixels> {
    let ico = std::fs::read(dir(&Config::load())?.join("imageres.dll").join(format!("{id}.ico"))).ok()?;
    let data = kit::image::cover_bytes(&largest(&ico)?, 256, 256).log("Dock 그림")?;
    Some(crate::apps::Pixels { data, w: 256, h: 256 })
}

// ── 탐색기가 저장해 둔 아이콘 ──

fn marker() -> PathBuf {
    local_dir().join("icon-cache")
}
/// 탐색기가 저장해 둔 그림이 다른 팩의 것이면 true. 로그인할 때마다 아이콘을 다시 꺼내지 않기 위해서다.
pub fn changed(dir: &Path) -> bool {
    preview(false);
    let now = format!("{} {}", crate::install::VERSION, dir.display());
    if std::fs::read_to_string(marker()).is_ok_and(|s| s == now) {
        return false;
    }
    std::fs::write(marker(), now).log("아이콘 기록");
    true
}
/// 저장 파일을 새로 만들려면 아직 열지 않은 프로세스여야 하므로 잠깐 새 프로세스를 띄운다.
pub fn store_in_child(dir: &Path) {
    let Ok(exe) = std::env::current_exe() else { return };
    if !Command::new(exe).arg("--store-icons").arg(dir).status().is_ok_and(|s| s.success()) {
        kit::log("아이콘을 미리 저장하지 못했습니다");
    }
}
/// `--store-icons <팩 폴더>`
pub fn store(dir: &str) -> i32 {
    use kit::windows::Win32::System::LibraryLoader::*;
    use kit::windows::core::*;
    type Store = unsafe extern "system" fn(PCWSTR) -> bool;
    unsafe {
        let Some(m) = LoadLibraryW(&HSTRING::from(crate::frames::file(&exe_dir()).as_os_str())).log("아이콘 DLL") else { return 1 };
        let Some(f) = GetProcAddress(m, s!("icons_store")) else { return 1 };
        let store = std::mem::transmute::<unsafe extern "system" fn() -> isize, Store>(f);
        !store(PCWSTR(HSTRING::from(dir).as_ptr())) as i32
    }
}
/// 폴더에 내용물을 비춰 보이는 그림은 DLL이 들어가지 않는 별도 프로세스(DllHost)가 그려 늘 Windows 기본 폴더로 나온다.
/// 폴더 그림이 따로 지정되어 있으면 Windows가 미리 보기를 만들지 않으므로, 없는 그림을 지정해 둔다. 사용자가 지정해 둔 값은 건드리지 않는다.
fn preview(on: bool) {
    const NONE: &str = "macos-theme-none";
    let now = reg::string(HKEY_CURRENT_USER, ALL_FOLDERS, "Logo");
    if on && now.as_deref() == Some(NONE) {
        reg::delete_value(HKEY_CURRENT_USER, ALL_FOLDERS, "Logo");
    } else if !on && now.is_none() {
        reg::set_string(HKEY_CURRENT_USER, ALL_FOLDERS, "Logo", NONE).log("폴더 미리 보기");
    }
}
/// DLL을 떼면 DLL이 저장된 아이콘을 비운다.
pub fn released() {
    preview(true);
    let _ = std::fs::remove_file(marker());
}
/// 다음 로그인 때 테마를 켜지 않을 거라면 저장된 그림을 미리 비워, 탐색기가 원래 그림을 다시 꺼내게 한다.
pub fn flush() {
    if !marker().exists() {
        return;
    }
    released();
    let Some(d) = std::env::var_os("LOCALAPPDATA") else { return };
    for e in std::fs::read_dir(PathBuf::from(d).join(r"Microsoft\Windows\Explorer")).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if (n.starts_with("iconcache_") || n.starts_with("thumbcache_")) && n.ends_with(".db") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

// ── 7TSP 팩 ──

/// 팩의 `.res` 파일을 풀어 그림으로 저장하고 (폴더 이름, 아이콘 수)를 돌려준다. 팩 안의 다른 파일은 풀지도 실행하지도 않는다.
pub fn import(file: &Path) -> Res<(String, usize)> {
    use std::os::windows::process::CommandExt;
    let id = sign::to_hex(&sign::sha256(&std::fs::read(file).map_err(text)?).map_err(text)?[..6]);
    let (raw, made) = (packs().join("raw"), packs().join("new"));
    // 뒤에서 도는 스레드라 그림을 읽으려면 COM을 직접 준비해야 한다.
    let _ = unsafe { kit::windows::Win32::System::Com::CoInitializeEx(None, kit::windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
    let run = || -> Res<usize> {
        for d in [&raw, &made] {
            let _ = std::fs::remove_dir_all(d);
            std::fs::create_dir_all(d).map_err(text)?;
        }
        // Windows에 들어 있는 tar는 7z와 zip도 푼다.
        let o = Command::new(system_tool("tar.exe")).arg("-xf").arg(file).arg("-C").arg(&raw).arg("*.res").creation_flags(0x0800_0000).output().map_err(text)?;
        let mut found = vec![];
        list(&raw, &mut found);
        if found.is_empty() {
            kit::log(&format!("아이콘팩 풀기: {} {}", o.status, String::from_utf8_lossy(&o.stderr).trim()));
            return Err(t("이 파일에서 7TSP 아이콘을 찾지 못했습니다.", "No 7TSP icons were found in this file.").into());
        }
        let mut n = 0;
        for f in found {
            let Some(module) = module_of(&f) else { continue };
            let icons = parse(&std::fs::read(&f).map_err(text)?);
            let to = made.join(module);
            std::fs::create_dir_all(&to).map_err(text)?;
            for (id, ico) in icons {
                std::fs::write(to.join(format!("{id}.ico")), ico).map_err(text)?;
                n += 1;
            }
        }
        if !made.join("imageres.dll").is_dir() || n == 0 {
            return Err(t("폴더와 드라이브 아이콘(imageres.dll)이 없는 팩입니다.", "This pack has no folder and drive icons (imageres.dll).").into());
        }
        fold(&made.join("imageres.dll")).map_err(text)?;
        let to = packs().join(&id);
        let _ = std::fs::remove_dir_all(&to);
        std::fs::rename(&made, to).map_err(text)?;
        Ok(n)
    };
    let r = run();
    for d in [&raw, &made] {
        let _ = std::fs::remove_dir_all(d);
    }
    r.map(|n| (id, n))
}
/// Windows 11은 내용물이 있는 폴더를 뒷면(5)과 앞면(6) 사이에 끼워 그린다. Windows 10 시절 팩의 조각들(5, 6, 9, 10, 162)은 비스듬한 모양이라 어긋나므로, 보통 폴더(3)로 새로 만든다.
fn fold(dir: &Path) -> std::io::Result<()> {
    let Ok(folder) = std::fs::read(dir.join("3.ico")) else { return Ok(()) };
    for id in [5, 9, 10, 162] {
        std::fs::write(dir.join(format!("{id}.ico")), &folder)?;
    }
    let front = largest(&folder).and_then(|one| kit::image::cover_bytes(&one, 256, 256).ok()).map(front);
    match front {
        Some(ico) => std::fs::write(dir.join("6.ico"), ico),
        None => Ok(()),
    }
}
/// 여러 크기 가운데 가장 큰 그림만 담은 `.ico`
fn largest(ico: &[u8]) -> Option<Vec<u8>> {
    let n = u16::from_le_bytes(ico.get(4..6)?.try_into().ok()?) as usize;
    let entry = (0..n).filter_map(|i| ico.get(6 + 16 * i..22 + 16 * i)).max_by_key(|e| (if e[0] == 0 { 256 } else { e[0] as u32 }, e[6]))?;
    let at = |o: usize| u32::from_le_bytes(entry[o..o + 4].try_into().unwrap()) as usize;
    let data = ico.get(at(12)..at(12).checked_add(at(8))?)?;
    Some([&[0, 0, 1, 0, 1, 0], &entry[..12], &22u32.to_le_bytes(), data].concat())
}
/// 256×256 프리멀티플라이드 그림의 아래쪽 절반만 남긴 `.ico`
fn front(mut px: Vec<u8>) -> Vec<u8> {
    const N: usize = 256;
    px[..N * 4 * (N * 52 / 100)].fill(0);
    for p in px.as_chunks_mut::<4>().0 {
        if p[3] > 0 {
            for c in 0..3 {
                p[c] = (p[c] as u32 * 255 / p[3] as u32).min(255) as u8;
            }
        }
    }
    let size = (40 + N * N * 4 + N * N / 8) as u32;
    let mut out = vec![0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0];
    out.extend([size.to_le_bytes(), 22u32.to_le_bytes(), 40u32.to_le_bytes(), (N as u32).to_le_bytes(), (N as u32 * 2).to_le_bytes(), [1, 0, 32, 0]].concat());
    out.extend([0; 24]);
    px.chunks(N * 4).rev().for_each(|row| out.extend(row));
    out.resize(out.len() + N * N / 8, 0);
    out
}
/// 지금 쓰는 팩만 남긴다.
pub fn tidy(keep: &str) {
    for e in std::fs::read_dir(packs()).into_iter().flatten().flatten().filter(|e| e.file_name() != keep) {
        let _ = std::fs::remove_dir_all(e.path());
    }
}
fn list(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        match e.file_type() {
            Ok(k) if k.is_dir() => list(&e.path(), out),
            Ok(k) if k.is_file() => out.push(e.path()),
            _ => {}
        }
    }
}
/// `imageres.dll.mun.res` → `imageres.dll`
fn module_of(f: &Path) -> Option<String> {
    let n = f.file_name()?.to_str()?.to_lowercase();
    let n = n.strip_suffix(".res")?;
    Some(n.strip_suffix(".mun").unwrap_or(n).to_string())
}

/// `.res`에서 번호가 붙은 아이콘을 꺼내 `.ico` 내용으로 만든다. 깨진 부분은 건너뛴다.
fn parse(b: &[u8]) -> Vec<(u16, Vec<u8>)> {
    const ICON: u16 = 3;
    const GROUP: u16 = 14;
    let u16_at = |o: usize| Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?));
    let u32_at = |o: usize| Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?) as usize);
    // 형식과 이름은 번호이거나 0으로 끝나는 UTF-16 문자열이다.
    let name = |o: usize| -> Option<(Option<u16>, usize)> {
        if u16_at(o)? == 0xFFFF {
            return Some((Some(u16_at(o + 2)?), o + 4));
        }
        let mut e = o;
        while u16_at(e)? != 0 {
            e += 2;
        }
        Some((None, e + 2))
    };
    let (mut images, mut groups) = (HashMap::new(), vec![]);
    let mut at = 0;
    while let (Some(size), Some(head)) = (u32_at(at), u32_at(at + 4)) {
        let Some(data) = at.checked_add(head).and_then(|s| b.get(s..s.checked_add(size)?)) else { break };
        if head < 16 {
            break;
        }
        if let Some((Some(kind), next)) = name(at + 8)
            && let Some((Some(id), end)) = name(next)
            && let Some(lang) = u16_at(((end + 3) & !3) + 6) {
                match kind {
                    ICON => {
                        images.insert((id, Some(lang)), data);
                        images.entry((id, None)).or_insert(data);
                    }
                    GROUP => groups.push((id, lang, data)),
                    _ => {}
                }
            }
        at = (at + head + size + 3) & !3;
    }
    let build = |lang: u16, g: &[u8]| -> Option<Vec<u8>> {
        let n = u16::from_le_bytes(g.get(4..6)?.try_into().ok()?) as usize;
        let parts: Vec<(&[u8], &[u8])> = (0..n)
            .filter_map(|i| {
                let e = g.get(6 + 14 * i..20 + 14 * i)?;
                let id = u16::from_le_bytes([e[12], e[13]]);
                Some((&e[..8], *images.get(&(id, Some(lang))).or_else(|| images.get(&(id, None)))?))
            })
            .collect();
        if parts.is_empty() {
            return None;
        }
        let mut out = vec![0, 0, 1, 0];
        out.extend((parts.len() as u16).to_le_bytes());
        let mut offset = 6 + 16 * parts.len();
        for (e, d) in &parts {
            out.extend(*e);
            out.extend((d.len() as u32).to_le_bytes());
            out.extend((offset as u32).to_le_bytes());
            offset += d.len();
        }
        parts.iter().for_each(|p| out.extend(p.1));
        Some(out)
    };
    groups.into_iter().filter_map(|(id, lang, g)| Some((id, build(lang, g)?))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(kind: u16, id: u16, data: &[u8]) -> Vec<u8> {
        let mut v = vec![];
        v.extend((data.len() as u32).to_le_bytes());
        v.extend(32u32.to_le_bytes());
        for x in [0xFFFF, kind, 0xFFFF, id, 0, 0, 0, 1033, 0, 0, 0, 0] {
            v.extend(u16::to_le_bytes(x));
        }
        v.extend(data);
        v.resize(v.len().next_multiple_of(4), 0);
        v
    }
    fn sample() -> Vec<u8> {
        let mut group = vec![0, 0, 1, 0, 1, 0];
        group.extend([16, 16, 0, 0, 1, 0, 32, 0, 5, 0, 0, 0, 7, 0]);
        [entry(0, 0, &[]), entry(3, 7, b"IMAGE"), entry(14, 184, &group)].concat()
    }
    #[test]
    fn 리소스_파일에서_아이콘을_꺼낸다() {
        let r = parse(&sample());
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].0, 184);
        assert_eq!(&r[0].1[..6], [0, 0, 1, 0, 1, 0]);
        assert_eq!(&r[0].1[14..22], [5, 0, 0, 0, 22, 0, 0, 0]);
        assert_eq!(&r[0].1[22..], b"IMAGE");
    }
    #[test]
    fn 깨진_리소스_파일을_견딘다() {
        let s = sample();
        for n in 0..s.len() {
            parse(&s[..n]);
        }
        for i in 0..s.len() {
            let mut b = s.clone();
            b[i] = 0xFF;
            parse(&b);
        }
        assert!(parse(&[0xFF; 64]).is_empty());
    }
    #[test]
    fn 폴더_앞면은_아래쪽만_남는다() {
        let ico = front(vec![255; 256 * 256 * 4]);
        assert_eq!(ico.len(), 22 + 40 + 256 * 256 * 4 + 256 * 32);
        let row = |y: usize| ico[62 + (255 - y) * 1024 + 3];
        assert_eq!((row(0), row(132), row(133), row(255)), (0, 0, 255, 255));
        assert_eq!(largest(&ico), Some(ico.clone()));
        assert_eq!(largest(&[0, 0, 1, 0, 9, 0]), None);
    }
    #[test]
    fn 파일_이름에서_모듈을_알아낸다() {
        let m = |s: &str| module_of(Path::new(s));
        assert_eq!(m(r"C:\a\ImageRes.dll.mun.res").as_deref(), Some("imageres.dll"));
        assert_eq!(m("shell32.dll.res").as_deref(), Some("shell32.dll"));
        assert_eq!(m("readme.txt"), None);
    }
}
