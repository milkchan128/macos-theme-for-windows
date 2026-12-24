//! 개발용 미리보기. 설치하거나 셸을 켜지 않고, 배경 그림 위에 메뉴 막대와 패널만 잠깐 띄워 그림 파일로 남긴다.
//! `--preview <controls|notes|dock|fan|pad> <light|dark> <배경.jpg> <결과.bgra> [배율]`. 배포 빌드에는 들어가지 않는다.
use crate::dock::Dock;
use crate::menubar::MenuBar;
use crate::shell::Entry;
use crate::monitor::Monitor;
use crate::panel::{self, Kind};
use crate::status::{Net, Status};
use crate::system::{Data, Media, Note};
use kit::config::Config;
use kit::gfx::{gfx, rect};
use kit::theme::Theme;
use kit::window::{Handler, Spec, Window};
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::Graphics::Gdi::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use std::cell::Cell;
use std::rc::Weak;

thread_local!(static ON: Cell<bool> = const { Cell::new(false) });

pub fn data() -> Option<Data> {
    ON.get().then(|| Data {
        ready: true,
        wifi: Some(true),
        bluetooth: Some(true),
        network: "Home".into(),
        quiet: Some(false),
        brightness: Some(0.6),
        media: Some(Media { title: "Strata".into(), artist: "Preview Artist".into(), playing: true, ..Default::default() }),
        notes: Some(vec![Note { id: 1, app: "메일".into(), title: "회의 알림".into(), body: "오후 3시에 디자인 회의가 있습니다. 자료를 미리 확인해 주세요.".into(), ..Default::default() }]),
    })
}
pub fn status() -> Option<Status> {
    ON.get().then(|| Status { battery: Some((82, false)), net: Net::Wifi, volume: Some(80), input: "한".into() })
}

struct Quiet;
impl Handler for Quiet {
    fn message(&self, _: HWND, _: u32, _: WPARAM, _: LPARAM) -> Option<LRESULT> {
        None
    }
}

pub fn run(a: &[String]) -> i32 {
    ON.set(true);
    show(a).map_or_else(|e| { kit::log(&format!("미리보기: {e}")); 1 }, |_| 0)
}
fn show(a: &[String]) -> kit::windows::core::Result<()> {
    let [kind, mode, paper, out, ..] = a else { return Err(E_INVALIDARG.into()) };
    let scale: f32 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let base = Monitor::all()[0];
    let wide = matches!(kind.as_str(), "dock" | "fan");
    let (w, h) = ((if wide { 1280.0 } else { 720.0 } * scale) as i32, (760.0 * scale) as i32);
    let r = RECT { left: base.work.left, top: base.work.top, right: base.work.left + w, bottom: base.work.top + h };
    let mon = Monitor { rect: r, work: r, scale, ..base };
    let mut cfg = Config::default();
    if mode == "dark" { cfg.appearance = kit::config::Appearance::Dark } else { cfg.appearance = kit::config::Appearance::Light }
    let theme = Theme::load(&cfg);
    let quiet = std::rc::Rc::new(Quiet);
    let me: Weak<Quiet> = std::rc::Rc::downgrade(&quiet);
    let back = Window::new(Spec { class: "MacThemePreview", title: "Preview", ex: WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, style: WS_POPUP, rect: r, parent: None, visual: true }, me)?;
    let px = kit::image::cover(std::path::Path::new(paper), w as u32, h as u32)?;
    let v = gfx().sprite(w as f32, h as f32)?;
    v.SetBrush(&gfx().paint(w as f32, h as f32, 1.0, |k| {
        let b = k.bitmap(&px, w as u32, h as u32)?;
        k.draw_bitmap(&b, rect(0.0, 0.0, w as f32, h as f32));
        Ok(())
    })?)?;
    v.SetScale(kit::Vector3 { x: 1.0 / back_scale(&back), y: 1.0 / back_scale(&back), z: 1.0 })?;
    back.root.Children()?.InsertAtTop(&v)?;
    let _ = unsafe { ShowWindow(back.hwnd, SW_SHOWNA) };
    pump(400);
    let bar = MenuBar::new(mon, theme)?;
    bar.update(&cfg, "Finder", &status().unwrap_or_default(), &[]);
    let _ = unsafe { ShowWindow(bar.window.hwnd, SW_SHOWNA) };
    let pins = crate::look::default_pins();
    let open = |launch: &str| kit::config::Pin { launch: launch.into(), ..Default::default() };
    let entries: Vec<Entry> = pins
        .iter()
        .map(|p| (p.clone(), true))
        .chain([(open(r"C:\Windows\System32\charmap.exe"), false), (open(r"C:\Windows\System32\mspaint.exe"), false)])
        .enumerate()
        .map(|(i, (p, pinned))| Entry { key: p.launch.clone(), name: p.launch.clone(), launch: p.launch.clone(), args: String::new(), pinned, windows: if i % 4 == 0 { vec![HWND::default()] } else { vec![] }, id: crate::apps::Identity::of_pin(&p), own_icon: None })
        .collect();
    let dock = Dock::new(mon, &cfg, theme)?;
    dock.sync(&entries, false);
    dock.set_visible(true);
    match kind.as_str() {
        "dock" => {}
        "pad" => {
            crate::launchpad::load();
            pump(6000);
            crate::launchpad::toggle(|_| 76.0, &theme);
            pump(1500);
            return shot(&base.rect, out);
        }
        // 고를 때까지 기다리는 화면이라 잠깐 뒤에 스스로 담는다.
        "fan" => {
            let (r, out) = (r, out.clone());
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(1800));
                let _ = shot(&r, &out);
                crate::fan::close_any();
            });
            crate::fan::show(&crate::fan::load(), ((r.left + r.right) / 2 + (300.0 * scale) as i32, r.bottom - (100.0 * scale) as i32), &mon, &theme);
            return Ok(());
        }
        _ => panel::toggle(if kind == "notes" { Kind::Notes } else { Kind::Controls }, &mon, &theme),
    }
    pump(1500);
    shot(&r, out)
}
fn back_scale(w: &Window) -> f32 {
    w.root.Scale().map(|s| s.x).unwrap_or(1.0)
}
fn pump(ms: u64) {
    let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    let mut m = MSG::default();
    while std::time::Instant::now() < end {
        unsafe {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(8));
    }
}
/// 미리보기 창이 덮은 자리만 담는다. 처음 8바이트는 너비와 높이다.
fn shot(r: &RECT, out: &str) -> kit::windows::core::Result<()> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let mut px = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, HGDIOBJ(bmp.0));
        BitBlt(dc, 0, 0, w, h, Some(screen), r.left, r.top, SRCCOPY)?;
        SelectObject(dc, old);
        let mut i = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut i, DIB_RGB_COLORS);
    }
    let mut f = [w.to_le_bytes(), h.to_le_bytes()].concat();
    f.extend(px);
    std::fs::write(out, f).map_err(|_| E_FAIL.into())
}
