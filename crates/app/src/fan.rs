//! Dock의 다운로드 스택을 눌렀을 때 부채꼴로 펼쳐지는 최근 파일.
use crate::apps::{self, Pixels};
use crate::monitor::Monitor;
use kit::gfx::{Canvas, gfx, rect};
use kit::glass::{Glass, SHADOW};
use kit::i18n::t;
use kit::text::{Align, Weight, label, measure, style};
use kit::theme::Theme;
use kit::window::{Handler, Spec, Window, point};
use kit::windows::UI::Composition::ContainerVisual;
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM};
use kit::windows::Win32::UI::Input::KeyboardAndMouse::*;
use kit::windows::Win32::UI::Shell::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use kit::{LogErr, Vector2, Vector3, motion};
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};

const ICON: f32 = 48.0;
const STEP: f32 = 57.0;
const NAME: f32 = 230.0;
const MOST: usize = 9;

pub fn downloads() -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        kit::windows::Win32::System::Com::CoTaskMemFree(Some(p.0.cast()));
        s.map(PathBuf::from)
    }
}

pub struct File {
    path: PathBuf,
    name: String,
    icon: Option<Pixels>,
}
/// 가장 최근에 들어온 파일부터. 미리 보기 그림을 만드느라 오래 걸릴 수 있어 화면 스레드에서 부르지 않는다.
pub fn load() -> Vec<File> {
    use std::os::windows::fs::MetadataExt;
    let mut v: Vec<_> = downloads()
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.path(), e.metadata().ok()?)))
        .filter(|(_, m)| m.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM).0 == 0)
        .map(|(p, m)| (m.creation_time(), p))
        .collect();
    v.sort_by(|a, b| b.cmp(a));
    v.truncate(MOST);
    v.into_iter()
        .map(|(_, path)| File { name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), icon: apps::thumbnail(&path, 128), path })
        .collect()
}

struct Fan {
    window: Window,
    /// (펼친 층, 이름표 왼쪽 끝부터 아이콘 오른쪽 끝까지, 가운데 y좌표)
    items: Vec<(ContainerVisual, (f32, f32), f32)>,
    current: Cell<Option<usize>>,
    result: Cell<Option<usize>>,
    done: Cell<bool>,
}
/// 미리보기에서 다른 스레드가 닫을 때 쓴다.
#[cfg(debug_assertions)]
pub fn close_any() {
    let _ = unsafe { FindWindowW(w!("MacThemeFan"), None).and_then(|h| PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))) };
}
thread_local!(static OPEN: Cell<Option<HWND>> = const { Cell::new(None) });

pub fn is_open() -> bool {
    OPEN.get().is_some()
}
/// 펼쳐져 있으면 접고 true.
pub fn close() -> bool {
    OPEN.get().is_some_and(|h| unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok())
}

/// `at`은 Dock 아이콘 위쪽 가운데의 화면 좌표다. 고를 때까지 기다렸다가 고른 것을 연다.
pub fn show(files: &[File], at: (i32, i32), mon: &Monitor, theme: &Theme) {
    if OPEN.get().is_some() {
        return;
    }
    let r = run(files, at, mon, theme).log("다운로드 스택").flatten();
    OPEN.set(None);
    let Some(i) = r else { return };
    match files.get(i).map(|f| f.path.clone()).or_else(downloads) {
        Some(p) => apps::launch(&p.to_string_lossy(), ""),
        None => kit::log("다운로드 폴더를 찾지 못했습니다"),
    }
}

/// 아래에서 `i`번째 칸이 옆으로 휘는 정도
fn bend(i: usize) -> f32 {
    (i as f32).powf(1.9)
}

fn run(files: &[File], at: (i32, i32), mon: &Monitor, theme: &Theme) -> Result<Option<usize>> {
    let s = mon.scale;
    let g = gfx();
    // 화면이 낮으면 들어가는 만큼만 보여 준다. 맨 위 칸은 폴더 열기다.
    let room = ((at.1 - mon.work.top) as f32 / s - 60.0) / STEP;
    let files = &files[..files.len().min((room.max(2.0) as usize).saturating_sub(1))];
    let n = files.len() + 1;
    let base = SHADOW + NAME + 54.0 + ICON / 2.0;
    let (w, h) = (base + ICON / 2.0 + bend(n) + SHADOW, n as f32 * STEP + SHADOW + 24.0);
    let px = |v: f32| (v * s).round() as i32;
    let (x, y) = (at.0 - px(base), at.1 - px(h));
    let theme = &theme.dense();

    let root = g.container()?;
    let mut items = vec![];
    for i in 0..n {
        let item = g.container()?;
        let name = files.get(i).map_or(t("파일 탐색기에서 열기", "Open in File Explorer"), |f| &f.name);
        let st = style(13.0, Weight::Medium, theme.text());
        let tw = measure(name, st, 4000.0, false).0.min(NAME);
        let (text, tw, th) = label(name, st, Some(tw + 1.0), Align::Left, false, s)?;
        let pill = Glass::new(theme, (th + 10.0) / 2.0, s, true)?;
        pill.resize(tw + 22.0, th + 10.0)?;
        text.SetOffset(Vector3 { x: 11.0, y: 4.5, z: 0.0 })?;
        pill.content.Children()?.InsertAtTop(&text)?;
        let left = -ICON / 2.0 - 10.0 - tw - 22.0;
        pill.root.SetOffset(Vector3 { x: left, y: -(th + 10.0) / 2.0, z: 0.0 })?;
        item.Children()?.InsertAtTop(&pill.root)?;
        match files.get(i) {
            Some(f) => {
                let v = g.sprite(ICON, ICON)?;
                v.SetBrush(&g.paint(ICON, ICON, s, |c| picture(c, f.icon.as_ref()))?)?;
                v.SetOffset(Vector3 { x: -ICON / 2.0, y: -ICON / 2.0, z: 0.0 })?;
                item.Children()?.InsertAtTop(&v)?;
            }
            None => {
                const D: f32 = 38.0;
                let disc = Glass::new(theme, D / 2.0, s, true)?;
                disc.resize(D, D)?;
                disc.root.SetOffset(Vector3 { x: -D / 2.0, y: -D / 2.0, z: 0.0 })?;
                let v = g.sprite(D, D)?;
                let c = theme.text().css();
                v.SetBrush(&g.paint(D, D, s, |k| {
                    k.svg(&format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 38 38"><path d="M14.500 23.500l9-9M16.500 14.500h7v7" fill="none" stroke="{c}" stroke-width="2.200" stroke-linecap="round" stroke-linejoin="round"/></svg>"##), 38.0, (0.0, 0.0), D)
                })?)?;
                disc.content.Children()?.InsertAtTop(&v)?;
                item.Children()?.InsertAtTop(&disc.root)?;
            }
        }
        let (cx, cy) = (base + bend(i), h - 12.0 - STEP * (i as f32 + 0.5));
        item.SetRotationAngleInDegrees(i as f32 * 0.8)?;
        // Dock 아이콘 자리에서 펼쳐진다.
        if !motion::reduced() {
            item.SetOffset(Vector3 { x: base, y: h, z: 0.0 })?;
        }
        motion::offset(&item, cx, cy, motion::Spring::Snappy)?;
        motion::appear(&item, 0.35)?;
        root.Children()?.InsertAtBottom(&item)?;
        items.push((item, (cx + left, cx + ICON / 2.0), cy));
    }

    let fan = Rc::new_cyclic(|me: &Weak<Fan>| Fan {
        window: Window::new(
            Spec { class: "MacThemeFan", title: "", ex: WS_EX_TOOLWINDOW | WS_EX_TOPMOST, style: WS_POPUP, rect: RECT { left: x, top: y, right: x + px(w), bottom: y + px(h) }, parent: None, visual: true },
            me.clone(),
        )
        .expect("다운로드 스택 창"),
        items,
        current: Cell::new(None),
        result: Cell::new(None),
        done: Cell::new(false),
    });
    root.SetSize(Vector2 { x: w, y: h })?;
    fan.window.root.Children()?.InsertAtTop(&root)?;
    OPEN.set(Some(fan.window.hwnd));
    unsafe {
        let _ = ShowWindow(fan.window.hwnd, SW_SHOW);
        apps::front(fan.window.hwnd);
        let mut msg = MSG::default();
        while !fan.done.get() && GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if msg.message == WM_QUIT {
            PostQuitMessage(0);
        }
    }
    Ok(fan.result.get())
}
/// 비율을 지켜 정사각형 가운데에 맞춘다.
fn picture(c: &Canvas, px: Option<&Pixels>) -> Result<()> {
    let Some(p) = px else { return Ok(()) };
    let k = ICON / p.w.max(p.h).max(1) as f32;
    let (w, h) = (p.w as f32 * k, p.h as f32 * k);
    c.draw_bitmap(&c.bitmap(&p.data, p.w, p.h)?, rect((ICON - w) / 2.0, (ICON - h) / 2.0, w, h));
    Ok(())
}

impl Fan {
    fn at(&self, lp: LPARAM) -> Option<usize> {
        let s = self.window.scale();
        let (x, y) = point(lp);
        let (x, y) = (x as f32 / s, y as f32 / s);
        self.items.iter().position(|(_, (l, r), cy)| (*l..*r).contains(&x) && (y - cy).abs() < STEP / 2.0)
    }
    fn select(&self, to: Option<usize>) {
        let from = self.current.replace(to);
        if from == to {
            return;
        }
        for (i, k) in [(from, 1.0), (to, 1.07)] {
            if let Some(i) = i {
                motion::scale(&self.items[i].0, k, motion::Spring::Snappy).log("다운로드 스택");
            }
        }
    }
    fn finish(&self, r: Option<usize>) {
        self.result.set(r);
        self.done.set(true);
        // 대기 중인 GetMessage를 깨운다.
        unsafe {
            let _ = PostMessageW(Some(self.window.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
}
impl Handler for Fan {
    fn message(&self, _: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let n = self.items.len();
        match msg {
            WM_MOUSEMOVE => self.select(self.at(lp)),
            WM_LBUTTONUP | WM_RBUTTONUP => self.finish(self.at(lp)),
            WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
                VK_ESCAPE => self.finish(None),
                VK_UP => self.select(Some(self.current.get().map_or(0, |i| (i + 1) % n))),
                VK_DOWN => self.select(Some(self.current.get().map_or(n - 1, |i| (i + n - 1) % n))),
                VK_RETURN | VK_SPACE if self.current.get().is_some() => self.finish(self.current.get()),
                _ => {}
            },
            WM_CLOSE => self.finish(None),
            WM_ACTIVATE if wp.0 & 0xFFFF == WA_INACTIVE as usize => self.finish(None),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
