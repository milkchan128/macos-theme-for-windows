//! 실행 중인 창과 설치된 앱을 찾아 Dock 항목으로 묶는다.
use kit::config::Pin;
use kit::gfx::{Canvas, Rgba, rect};
use kit::theme::Theme;
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::Graphics::Dwm::*;
use kit::windows::Win32::Graphics::Gdi::*;
use kit::windows::Win32::Storage::EnhancedStorage::*;
use kit::windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
use kit::windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use kit::windows::Win32::System::Com::StructuredStorage::*;
use kit::windows::Win32::System::Com::*;
use kit::windows::Win32::System::Threading::*;
use kit::windows::Win32::UI::Shell::PropertiesSystem::*;
use kit::windows::Win32::UI::Shell::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use std::path::{Path, PathBuf};

/// 앱을 구별하는 값. 앱 ID가 있으면 그것을, 없으면 실행 파일 경로를 비교한다.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Identity {
    pub aumid: Option<String>,
    pub exe: Option<String>,
}
impl Identity {
    pub fn of_pin(p: &Pin) -> Self {
        let aumid = p.aumid.clone().or_else(|| p.launch.strip_prefix(r"shell:AppsFolder\").map(String::from));
        Self { aumid, exe: (!p.launch.starts_with("shell:")).then(|| p.launch.clone()) }
    }
    pub fn same(&self, o: &Self) -> bool {
        match (&self.aumid, &o.aumid) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            // 같은 실행 파일을 쓰는 웹 앱이 브라우저에 섞이지 않도록 한쪽만 ID가 있으면 경로로 판단한다.
            _ => matches!((&self.exe, &o.exe), (Some(a), Some(b)) if a.eq_ignore_ascii_case(b)),
        }
    }
}

fn take(p: PWSTR) -> Option<String> {
    let s = unsafe { p.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(p.0.cast())) };
    s.filter(|s| !s.is_empty())
}

fn store_string(store: &IPropertyStore, key: *const PROPERTYKEY) -> Option<String> {
    unsafe {
        let mut v = store.GetValue(key).ok()?;
        let s = PropVariantToStringAlloc(&v).ok().and_then(take);
        let _ = PropVariantClear(&mut v);
        s
    }
}

pub fn class_name(hwnd: HWND) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetClassNameW(hwnd, &mut b) } as usize;
    String::from_utf16_lossy(&b[..n])
}
pub fn title(hwnd: HWND) -> String {
    let mut b = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd, &mut b) } as usize;
    String::from_utf16_lossy(&b[..n])
}
pub fn pid(hwnd: HWND) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut p)) };
    p
}

pub fn process(pid: u32) -> (Option<String>, Option<String>) {
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return (None, None) };
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let exe = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).ok().map(|_| String::from_utf16_lossy(&b[..n as usize]));
        let mut n = b.len() as u32;
        let id = (GetApplicationUserModelId(h, &mut n, Some(PWSTR(b.as_mut_ptr()))) == ERROR_SUCCESS)
            .then(|| String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1)]));
        let _ = CloseHandle(h);
        (exe, id)
    }
}

pub fn identity(hwnd: HWND) -> Identity {
    let stored = unsafe { SHGetPropertyStoreForWindow::<IPropertyStore>(hwnd) }.ok().and_then(|s| store_string(&s, &PKEY_AppUserModel_ID));
    let (exe, packaged) = process(pid(hwnd));
    Identity { aumid: stored.or(packaged), exe }
}

/// Alt+Tab에 나오는 창과 같은 기준.
pub fn is_app_window(hwnd: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || pid(hwnd) == GetCurrentProcessId() && class_name(hwnd) != crate::settings::CLASS {
            return false;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
        if ex.contains(WS_EX_APPWINDOW) {
            return !cloaked(hwnd);
        }
        if ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE) || GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid()) {
            return false;
        }
        GetWindowTextLengthW(hwnd) > 0 && !cloaked(hwnd) && !matches!(class_name(hwnd).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")
    }
}
fn cloaked(hwnd: HWND) -> bool {
    let mut c = 0u32;
    unsafe { DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut c).cast(), 4) }.is_ok() && c != 0
}

pub fn windows() -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> BOOL {
        if is_app_window(h) {
            unsafe { (*(lp.0 as *mut Vec<HWND>)).push(h) };
        }
        true.into()
    }
    let mut v: Vec<HWND> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM((&raw mut v) as isize)) };
    v
}

/// 앱이 어디서 왔는지에 상관없이 셸 항목으로 바꾼다.
fn shell_item(launch: &str) -> Option<IShellItem2> {
    unsafe { SHCreateItemFromParsingName(&HSTRING::from(launch), None) }.ok()
}

pub fn launch_target(id: &Identity) -> String {
    if let Some(a) = &id.aumid {
        let p = format!(r"shell:AppsFolder\{a}");
        if shell_item(&p).is_some() {
            return p;
        }
    }
    id.exe.clone().unwrap_or_default()
}

pub fn display_name(launch: &str) -> String {
    let fallback = || Path::new(launch).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let Some(i) = shell_item(launch) else { return fallback() };
    let named = if launch.starts_with("shell:") || launch.starts_with("::") {
        unsafe { i.GetDisplayName(SIGDN_NORMALDISPLAY) }.ok().and_then(take)
    } else {
        unsafe { i.GetString(&PKEY_FileDescription) }.ok().and_then(take)
    };
    named.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(fallback)
}

pub fn launch(target: &str, args: &str) {
    kit::log(&format!("실행: {target}"));
    unsafe {
        let args = HSTRING::from(args);
        ShellExecuteW(None, w!("open"), &HSTRING::from(target), &args, None, SW_SHOWNORMAL);
    }
}

pub fn activate(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
        }
    }
    front(hwnd);
}
/// 창을 맨 앞으로 가져온다. Windows는 마지막 입력을 받은 프로세스에만 허락하므로, 거절당하면 빈 입력을 한 번 보내고 다시 부탁한다.
pub fn front(hwnd: HWND) {
    use kit::windows::Win32::UI::Input::KeyboardAndMouse::*;
    unsafe {
        if !SetForegroundWindow(hwnd).as_bool() {
            SendInput(&[INPUT { r#type: INPUT_MOUSE, ..Default::default() }], size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

/// 기존 작업 표시줄에 고정되어 있던 앱. 첫 실행에서 한 번만 읽는다.
pub fn taskbar_pins() -> Vec<Pin> {
    let dir = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let mut links: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "lnk")).collect();
    links.sort();
    links.iter().filter_map(|p| resolve_link(p)).collect()
}
fn resolve_link(p: &Path) -> Option<Pin> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(p.as_os_str()), STGM_READ).ok()?;
        let aumid = link.cast::<IPropertyStore>().ok().and_then(|s| store_string(&s, &PKEY_AppUserModel_ID));
        let read = |f: &dyn Fn(&mut [u16]) -> Result<()>| {
            let mut b = [0u16; 1024];
            f(&mut b).ok()?;
            let n = b.iter().position(|c| *c == 0)?;
            Some(String::from_utf16_lossy(&b[..n])).filter(|s| !s.is_empty())
        };
        let exe = read(&|b| link.GetPath(b, std::ptr::null_mut::<WIN32_FIND_DATAW>(), 0)).filter(|s| Path::new(s).exists());
        let args = read(&|b| link.GetArguments(b)).unwrap_or_default();
        match (exe, &aumid) {
            (Some(launch), _) => Some(Pin { launch, args, aumid }),
            (None, Some(a)) => Some(Pin { launch: format!(r"shell:AppsFolder\{a}"), args: String::new(), aumid }),
            _ => None,
        }
    }
}
/// 고정 목록이 비어 있는 PC에서 처음 보여 줄 앱.
pub fn default_pins() -> Vec<Pin> {
    let win = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let mut v = vec![Pin { launch: format!(r"{win}\explorer.exe"), aumid: Some("Microsoft.Windows.Explorer".into()), ..Default::default() }];
    for a in taskbar_pins() {
        let id = Identity::of_pin(&a);
        if !v.iter().any(|p| Identity::of_pin(p).same(&id)) {
            v.push(a);
        }
    }
    for a in ["MSEdge", "Microsoft.WindowsStore_8wekyb3d8bbwe!App", "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel"] {
        let p = Pin { launch: format!(r"shell:AppsFolder\{a}"), aumid: Some(a.into()), ..Default::default() };
        if v.len() < 8 && shell_item(&p.launch).is_some() && !v.iter().any(|q| Identity::of_pin(q).same(&Identity::of_pin(&p))) {
            v.push(p);
        }
    }
    v
}

pub fn trash_full() -> bool {
    let mut i = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe { SHQueryRecycleBinW(None, &mut i) }.is_ok() && i.i64NumItems > 0
}

// ── 아이콘 ────────────────────────────────────────────────

/// 프리멀티플라이드 BGRA.
pub struct Pixels {
    pub data: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

pub fn bitmap_pixels(bmp: HBITMAP) -> Option<Pixels> {
    unsafe {
        let mut b = BITMAP::default();
        if GetObjectW(HGDIOBJ(bmp.0), size_of::<BITMAP>() as i32, Some((&raw mut b).cast())) == 0 {
            return None;
        }
        let (w, h) = (b.bmWidth, b.bmHeight.abs());
        let mut data = vec![0u8; (w * h * 4) as usize];
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let dc = GetDC(None);
        let ok = GetDIBits(dc, bmp, 0, h as u32, Some(data.as_mut_ptr().cast()), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if ok == 0 {
            return None;
        }
        // 알파가 전혀 없는 옛 아이콘은 불투명으로 취급한다.
        if data.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
            data.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
        }
        Some(Pixels { data, w: w as u32, h: h as u32 })
    }
}

pub fn icon(launch: &str) -> Option<Pixels> {
    unsafe {
        let f: IShellItemImageFactory = shell_item(launch)?.cast().ok()?;
        let bmp = f.GetImage(SIZE { cx: 256, cy: 256 }, SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK).ok()?;
        let px = bitmap_pixels(bmp);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        if let Some(id) = launch.strip_prefix(r"shell:AppsFolder\")
            && px.as_ref().is_some_and(plated)
            && let Ok(data) = crate::system::logo(id, 256) {
                return Some(Pixels { data, w: 256, h: 256 });
            }
        px
    }
}
/// 일부 Windows 빌드는 스토어 앱 아이콘을 단색 판 한가운데에 작게 올려서 준다.
fn plated(p: &Pixels) -> bool {
    let px = p.data.as_chunks::<4>().0;
    let at = |x: u32, y: u32| px[(y * p.w + x) as usize];
    let back = at(0, 0);
    let edge = p.w.min(p.h) / 4;
    back[3] == 255 && (0..p.h).all(|y| (0..p.w).all(|x| (edge..p.w - edge).contains(&x) && (edge..p.h - edge).contains(&y) || at(x, y) == back))
}

/// 아이콘 모양 분석. 판에 꽉 채울지, 판 위에 올릴지 정한다.
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct Shape {
    /// 불투명한 영역 (left, top, right, bottom)
    pub bounds: (u32, u32, u32, u32),
    /// 이미 사각형 배경을 가진 아이콘
    pub filled: bool,
    /// 0(검정)~1(흰색)
    pub luma: f32,
}
pub fn shape(p: &Pixels) -> Option<Shape> {
    let (mut l, mut t, mut r, mut b) = (p.w, p.h, 0, 0);
    let (mut solid, mut sum, mut weight) = (0u32, 0f32, 0f32);
    for (i, c) in p.data.as_chunks::<4>().0.iter().enumerate() {
        if c[3] < 24 {
            continue;
        }
        let (x, y) = (i as u32 % p.w, i as u32 / p.w);
        (l, t, r, b) = (l.min(x), t.min(y), r.max(x + 1), b.max(y + 1));
        solid += (c[3] > 200) as u32;
        sum += (c[0] as f32 * 0.07 + c[1] as f32 * 0.72 + c[2] as f32 * 0.21) / 255.0;
        weight += c[3] as f32 / 255.0;
    }
    if r <= l || b <= t {
        return None;
    }
    let (w, h) = ((r - l) as f32, (b - t) as f32);
    let square = (w / h - 1.0).abs() < 0.07;
    Some(Shape { bounds: (l, t, r, b), filled: square && solid as f32 / (w * h) > 0.86, luma: sum / weight.max(1.0) })
}

/// `size` DIP 정사각형 안에 둥근 사각형 판과 아이콘을 그린다.
pub fn draw_plate(c: &Canvas, px: Option<&Pixels>, size: f32, theme: &Theme) -> Result<()> {
    let m = size * 0.07;
    let r = rect(m, m, size - m * 2.0, size - m * 2.0);
    let side = size - m * 2.0;
    let geo: ID2D1Geometry = c.squircle(r)?.cast()?;
    let info = px.and_then(shape);
    let dark = theme.dark && info.is_none_or(|s| s.luma > 0.28);
    let (top, bottom) = if dark { (Rgba::hex(0x4A4A4F), Rgba::hex(0x2A2A2E)) } else { (Rgba::hex(0xFFFFFF), Rgba::hex(0xE6E7EB)) };
    let plate = c.gradient((0.0, m), (0.0, size - m), &[(0.0, top), (1.0, bottom)])?;
    unsafe { c.dc.FillGeometry(&geo, &plate, None) };
    if let (Some(px), Some(s)) = (px, info) {
        let bmp = c.bitmap(&px.data, px.w, px.h)?;
        let (l, t, rr, b) = s.bounds;
        let (bw, bh) = ((rr - l) as f32, (b - t) as f32);
        // 배경이 있는 아이콘은 살짝 키워 원래 모서리가 판 밖으로 나가게 한다.
        let k = side * if s.filled { 1.10 } else { 0.74 } / bw.max(bh);
        let (cx, cy) = (l as f32 + bw / 2.0, t as f32 + bh / 2.0);
        let to = rect(size / 2.0 - cx * k, size / 2.0 - cy * k, px.w as f32 * k, px.h as f32 * k);
        c.clipped(&geo, || {
            c.draw_bitmap(&bmp, to);
            Ok(())
        })?;
    }
    rim(c, &geo, size)
}

/// 아이콘 판 가장자리의 유리 하이라이트.
pub fn rim(c: &Canvas, geo: &ID2D1Geometry, size: f32) -> Result<()> {
    let white = |a| Rgba::hexa(0xFFFFFF, a);
    let b = c.gradient((0.0, 0.0), (size * 0.6, size), &[(0.0, white(0.65)), (0.4, white(0.08)), (1.0, white(0.30))])?;
    c.clipped(geo, || {
        unsafe { c.dc.DrawGeometry(geo, &b, size * 0.022, None) };
        Ok(())
    })
}
use kit::windows::Win32::Graphics::Direct2D::ID2D1Geometry;

#[cfg(test)]
mod tests {
    use super::*;
    fn image(f: impl Fn(i32, i32) -> bool) -> Pixels {
        let data = (0..64 * 64).flat_map(|i| if f(i % 64, i / 64) { [255; 4] } else { [0; 4] }).collect();
        Pixels { data, w: 64, h: 64 }
    }
    #[test]
    fn 사각형은_채우고_원과_글자는_판에_올린다() {
        assert!(shape(&image(|_, _| true)).unwrap().filled);
        assert!(shape(&image(|x, y| (4..60).contains(&x) && (4..60).contains(&y))).unwrap().filled);
        assert!(!shape(&image(|x, y| (x - 32).pow(2) + (y - 32).pow(2) < 900)).unwrap().filled);
        assert!(!shape(&image(|x, y| x == y)).unwrap().filled);
        assert_eq!(shape(&image(|_, _| false)), None);
    }
    #[test]
    fn 단색_판에_작게_올린_아이콘을_알아본다() {
        let blue = [0xD7, 0x78, 0, 255];
        let image = |f: &dyn Fn(u32, u32) -> [u8; 4]| Pixels { data: (0..64 * 64).flat_map(|i| f(i % 64, i / 64)).collect(), w: 64, h: 64 };
        assert!(plated(&image(&|x, y| if (24..40).contains(&x) && (24..40).contains(&y) { [0, 0, 0, 255] } else { blue })));
        assert!(!plated(&image(&|x, y| if (8..56).contains(&x) && (8..56).contains(&y) { [0, 0, 0, 255] } else { blue })));
        assert!(!plated(&image(&|_, _| [0; 4])));
    }
    #[test]
    fn 웹_앱은_브라우저와_다른_앱으로_본다() {
        let id = |a: Option<&str>, e: &str| Identity { aumid: a.map(Into::into), exe: Some(e.into()) };
        assert!(id(None, r"C:\A\chrome.exe").same(&id(Some("Chrome"), r"c:\a\Chrome.exe")));
        assert!(!id(Some("Chrome"), "c.exe").same(&id(Some("Chrome._crx_x"), "c.exe")));
    }
}
