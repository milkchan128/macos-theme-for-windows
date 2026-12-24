//! Launchpad. 설치된 앱을 화면 가득 펼치고, 바로 입력해 찾는다. 앱 목록과 그림은 셸이 켜진 뒤 미리 읽어 두어 누르는 즉시 뜬다.
use crate::apps::{self, Identity, Pixels};
use crate::monitor::{self, Monitor};
use crate::{look, shell};
use kit::config::{Config, Icons};
use kit::gfx::{Rgba, gfx, rect};
use kit::i18n::t;
use kit::icons::Icon;
use kit::text::{Align, Weight, measure, style};
use kit::theme::Theme;
use kit::window::{Handler, Spec, Window, point};
use kit::windows::UI::Composition::*;
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::UI::Input::Ime::*;
use kit::windows::Win32::UI::Input::KeyboardAndMouse::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use kit::{LogErr, Vector3, motion};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const T_CLOSE: usize = 1;
const T_FRONT: usize = 2;
const T_WHEEL: usize = 3;
/// 아직 그리지 않은 쪽을 한 쪽씩 마저 그린다.
const WM_MORE: u32 = WM_APP + 42;

// ── 앱 목록 ──

/// 그림. true면 판까지 그려진 그림이다.
type Art = Arc<(Pixels, bool)>;
#[derive(Clone)]
struct App {
    name: String,
    launch: String,
    /// 찾을 때 이름과 함께 보는 값
    id: String,
    art: Option<Art>,
}
static LIST: Mutex<Vec<App>> = Mutex::new(vec![]);
static LOADING: AtomicBool = AtomicBool::new(false);

/// 설명서, 제거 프로그램, 웹 주소처럼 앱이 아닌 항목
fn is_noise(name: &str, id: &str) -> bool {
    let (n, i) = (name.to_lowercase(), id.to_lowercase());
    i.starts_with("http") || [".txt", ".html", ".htm", ".chm", ".pdf", ".url", ".rtf"].iter().any(|e| i.ends_with(e)) || n.contains("uninstall") || n.ends_with("제거") || n.starts_with("readme")
}
/// 뒤에서 앱 목록을 다시 읽고, 달라졌으면 셸에 알린다. 그림은 새로 생긴 앱만 읽는다.
pub fn load() {
    if LOADING.swap(true, Ordering::AcqRel) {
        return;
    }
    let hub = shell::hub().map(|h| h.0 as isize);
    std::thread::spawn(move || {
        use kit::windows::Win32::System::{Com::*, Threading::*};
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let tell = || {
            if let Some(h) = hub {
                let _ = unsafe { PostMessageW(Some(HWND(h as _)), shell::WM_LAUNCHPAD, WPARAM(1), LPARAM(0)) };
            }
        };
        refresh(&tell);
        if let Some(m) = Monitor::all().first() {
            monitor::backdrop(m);
        }
        unsafe { CoUninitialize() };
        LOADING.store(false, Ordering::Release);
    });
}
fn refresh(tell: &dyn Fn()) {
    let mut all: Vec<App> = apps::installed().into_iter().filter(|(n, i)| !is_noise(n, i)).map(|(name, id)| App { launch: format!(r"shell:AppsFolder\{id}"), name, id, art: None }).collect();
    all.sort_by_cached_key(|a| (look::rank(&a.id), a.name.to_lowercase()));
    let old = LIST.lock().unwrap().clone();
    if old.is_empty() {
        // 처음이면 이름부터 보여 준다.
        *LIST.lock().unwrap() = all.clone();
        tell();
    }
    // 아이콘 설정이 바뀌면 그림을 모두 다시 읽는다.
    static STYLE: AtomicBool = AtomicBool::new(false);
    let plain = Config::load().icons == Icons::Windows;
    let keep = STYLE.swap(plain, Ordering::AcqRel) == plain;
    let had: HashMap<&str, &Art> = old.iter().filter(|_| keep).filter_map(|a| Some((a.launch.as_str(), a.art.as_ref()?))).collect();
    for a in &mut all {
        a.art = had.get(a.launch.as_str()).map(|p| Arc::clone(p)).or_else(|| {
            let id = Identity { aumid: Some(a.id.clone()), exe: a.id.to_lowercase().ends_with(".exe").then(|| a.id.clone()) };
            let (px, whole) = look::picture(&id).map(|p| (p, true)).or_else(|| Some((apps::icon(&a.launch)?, false)))?;
            Some(Arc::new((apps::half(px), whole)))
        });
    }
    let same = old.len() == all.len() && old.iter().zip(&all).all(|(a, b)| a.launch == b.launch && a.name == b.name && a.art.as_ref().map(Arc::as_ptr) == b.art.as_ref().map(Arc::as_ptr));
    if !same {
        *LIST.lock().unwrap() = all;
        tell();
    }
}

// ── 찾기 ──

const INITIALS: [char; 19] = ['ㄱ', 'ㄲ', 'ㄴ', 'ㄷ', 'ㄸ', 'ㄹ', 'ㅁ', 'ㅂ', 'ㅃ', 'ㅅ', 'ㅆ', 'ㅇ', 'ㅈ', 'ㅉ', 'ㅊ', 'ㅋ', 'ㅌ', 'ㅍ', 'ㅎ'];
/// 받침이 다음 글자의 첫소리로 넘어갈 때의 (남는 받침, 첫소리)
const FINALS: [(u32, char); 28] = [
    (0, ' '), (0, 'ㄱ'), (0, 'ㄲ'), (1, 'ㅅ'), (0, 'ㄴ'), (4, 'ㅈ'), (4, 'ㅎ'), (0, 'ㄷ'), (0, 'ㄹ'), (8, 'ㄱ'), (8, 'ㅁ'), (8, 'ㅂ'), (8, 'ㅅ'), (8, 'ㅌ'),
    (8, 'ㅍ'), (8, 'ㅎ'), (0, 'ㅁ'), (0, 'ㅂ'), (17, 'ㅅ'), (0, 'ㅅ'), (0, 'ㅆ'), (0, 'ㅇ'), (0, 'ㅈ'), (0, 'ㅊ'), (0, 'ㅋ'), (0, 'ㅌ'), (0, 'ㅍ'), (0, 'ㅎ'),
];
fn syllable(c: char) -> Option<u32> {
    ('가'..='힣').contains(&c).then(|| c as u32 - 0xAC00)
}
fn initial(c: char) -> Option<char> {
    syllable(c).map(|s| INITIALS[(s / 588) as usize])
}
/// `q`가 `text`의 어딘가에 들어 있는지. 초성만 쳐도 되고, 마지막 글자는 치는 도중이어도 맞는 것으로 본다. ("클"은 "크롬"에 맞는다)
fn matches(text: &str, q: &str) -> bool {
    let fold = |s: &str| s.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect::<Vec<_>>();
    let (text, q) = (fold(text), fold(q));
    let one = |a: char, b: char| a == b || initial(a) == Some(b);
    let ends = |rest: &[char], c: char| {
        let Some(&a) = rest.first() else { return false };
        if one(a, c) {
            return true;
        }
        let (Some(a), Some(c)) = (syllable(a), syllable(c)) else { return false };
        let (left, next) = FINALS[(c % 28) as usize];
        // 받침이 없거나 겹받침의 앞쪽만 친 경우, 받침이 다음 글자의 첫소리인 경우
        a / 28 == c / 28 && (c % 28 == 0 || FINALS[(a % 28) as usize].0 == c % 28) || a == c - c % 28 + left && c % 28 != 0 && rest.get(1).and_then(|n| initial(*n)) == Some(next)
    };
    match q.split_last() {
        None => true,
        Some((&last, head)) => (0..text.len()).any(|i| {
            let t = &text[i..];
            t.len() > head.len() && head.iter().zip(t).all(|(q, a)| one(*a, *q)) && ends(&t[head.len()..], last)
        }),
    }
}
/// 이름이 맞는 앱을 먼저, 영문 ID만 맞는 앱을 나중에 놓는다.
fn find(list: &[App], q: &str) -> Vec<usize> {
    let hit = |by: &dyn Fn(&App) -> bool| (0..list.len()).filter(|i| by(&list[*i])).collect::<Vec<_>>();
    let mut v = hit(&|a| matches(&a.name, q));
    let more = hit(&|a| q.chars().count() > 1 && !matches(&a.name, q) && matches(a.id.split('_').next().unwrap_or_default(), q));
    v.extend(more);
    v
}

// ── 화면 ──

#[derive(Clone, Copy)]
struct Grid {
    w: f32,
    cols: usize,
    rows: usize,
    left: f32,
    top: f32,
    cell: (f32, f32),
    icon: f32,
}
impl Grid {
    fn new(w: f32, h: f32, floor: f32) -> Self {
        let (cols, rows) = if w >= h { (7, 5) } else { (5, 7) };
        let (left, top) = (w * 0.09, 96.0);
        let cell = ((w - left * 2.0) / cols as f32, (h - floor - 46.0 - top) / rows as f32);
        Self { w, cols, rows, left, top, cell, icon: (cell.0 * 0.62).min(cell.1 - 38.0).clamp(32.0, 96.0) }
    }
    fn page(&self) -> usize {
        self.cols * self.rows
    }
    /// `slot`번째 칸의 왼쪽 위
    fn at(&self, slot: usize) -> (f32, f32) {
        let (page, i) = (slot / self.page(), slot % self.page());
        (page as f32 * self.w + self.left + (i % self.cols) as f32 * self.cell.0, self.top + (i / self.cols) as f32 * self.cell.1)
    }
    fn slot(&self, page: usize, x: f32, y: f32) -> Option<usize> {
        let (c, r) = ((x - self.left) / self.cell.0, (y - self.top) / self.cell.1);
        let inside = c >= 0.0 && r >= 0.0 && (c as usize) < self.cols && (r as usize) < self.rows && ((c.fract() - 0.5) * self.cell.0).abs() < self.icon / 2.0 + 14.0;
        inside.then(|| page * self.page() + r as usize * self.cols + c as usize)
    }
    fn dots(&self) -> f32 {
        self.top + self.cell.1 * self.rows as f32 + 18.0
    }
}
const DOT: f32 = 18.0;

struct State {
    list: Vec<App>,
    /// 목록 순서와 같은 앱 칸. 아직 그리지 않았으면 None
    tiles: Vec<Option<ContainerVisual>>,
    /// 지금 보이는 앱의 목록 번호
    shown: Vec<usize>,
    page: usize,
    pick: Option<usize>,
    query: String,
    /// 한글처럼 아직 조합하고 있는 글자
    typing: String,
    press: Option<(f32, f32, Option<usize>)>,
    wheel: i32,
}
struct Pad {
    window: Window,
    monitor: Monitor,
    grid: Grid,
    theme: Theme,
    body: ContainerVisual,
    strip: ContainerVisual,
    ring: SpriteVisual,
    field: SpriteVisual,
    dots: ContainerVisual,
    st: RefCell<State>,
    /// 열기 전에 쓰던 창
    before: HWND,
    closing: Cell<bool>,
}
thread_local! {
    static OPEN: RefCell<Option<Rc<Pad>>> = const { RefCell::new(None) };
    static CLOSING: RefCell<Option<Rc<Pad>>> = const { RefCell::new(None) };
}
fn current() -> Option<Rc<Pad>> {
    OPEN.with_borrow(|o| o.clone())
}

/// 열려 있으면 닫고 원래 창으로 돌아가고, 닫혀 있으면 마우스가 있는 모니터에 연다. `floor`는 그 모니터에서 Dock이 차지하는 높이(DIP).
pub fn toggle(floor: impl Fn(&Monitor) -> f32, theme: &Theme) {
    if let Some(p) = current() {
        return p.dismiss();
    }
    use kit::windows::Win32::Graphics::Gdi::*;
    let mut at = POINT::default();
    let _ = unsafe { GetCursorPos(&mut at) };
    let Some(m) = Monitor::from(unsafe { MonitorFromPoint(at, MONITOR_DEFAULTTOPRIMARY) }) else { return };
    CLOSING.take();
    if let Some(p) = Pad::new(m, floor(&m), theme).log("Launchpad") {
        OPEN.set(Some(p.clone()));
        p.show();
    }
    load();
}
pub fn close() {
    if let Some(p) = OPEN.take() {
        p.leave();
    }
}
/// 앱 목록이 달라졌을 때 셸이 부른다.
pub fn updated() {
    if let Some(p) = current() {
        p.fill().log("Launchpad 갱신");
    }
}

impl Pad {
    fn new(monitor: Monitor, floor: f32, theme: &Theme) -> Result<Rc<Self>> {
        let g = gfx();
        let s = monitor.scale;
        let (w, h) = (monitor.width() as f32 / s, (monitor.rect.bottom - monitor.rect.top) as f32 / s);
        let grid = Grid::new(w, h, floor);
        let (body, strip, dots) = (g.container()?, g.container()?, g.container()?);
        let ring = g.round_rect(grid.icon + 18.0, grid.icon + 18.0, 18.0, Rgba::hexa(0xFFFFFF, 0.20))?;
        ring.SetOpacity(0.0)?;
        let field = g.sprite(FIELD.0, FIELD.1)?;
        field.SetOffset(Vector3 { x: ((w - FIELD.0) / 2.0).round(), y: 36.0, z: 0.0 })?;
        let before = unsafe { GetForegroundWindow() };
        let p = Rc::new_cyclic(|me: &Weak<Pad>| Pad {
            window: Window::new(Spec { class: "MacThemeLaunchpad", title: "Launchpad", ex: WS_EX_TOOLWINDOW | WS_EX_TOPMOST, style: WS_POPUP, rect: monitor.rect, parent: None, visual: true }, me.clone()).expect("Launchpad 창"),
            monitor,
            grid,
            theme: Theme { dark: false, ..*theme },
            body,
            strip,
            ring,
            field,
            dots,
            st: RefCell::new(State { list: vec![], tiles: vec![], shown: vec![], page: 0, pick: None, query: String::new(), typing: String::new(), press: None, wheel: 0 }),
            before,
            closing: Cell::new(false),
        });
        // 배경은 흐린 배경화면이고, 그 위의 내용만 커졌다 작아진다.
        let paper = g.sprite(w, h)?;
        match monitor::backdrop(&monitor) {
            Some(b) => {
                let brush = g.paint(b.w as f32, b.h as f32, 1.0, |k| {
                    k.draw_bitmap(&k.bitmap(&b.px, b.w, b.h)?, rect(0.0, 0.0, b.w as f32, b.h as f32));
                    Ok(())
                })?;
                brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::Linear)?;
                paper.SetBrush(&brush)?;
            }
            None => paper.SetBrush(&g.compositor.CreateColorBrushWithColor(Rgba::hex(0x2B2D3A).ui())?)?,
        }
        let shade = g.sprite(w, h)?;
        shade.SetBrush(&g.compositor.CreateColorBrushWithColor(Rgba::hexa(0x000000, 0.26).ui())?)?;
        p.body.SetSize(kit::Vector2 { x: w, y: h })?;
        p.body.SetCenterPoint(Vector3 { x: w / 2.0, y: h / 2.0, z: 0.0 })?;
        for v in [&paper, &shade] {
            p.window.root.Children()?.InsertAtTop(v)?;
        }
        p.strip.Children()?.InsertAtBottom(&p.ring)?;
        p.body.Children()?.InsertAtTop(&p.strip)?;
        p.body.Children()?.InsertAtTop(&p.dots)?;
        p.body.Children()?.InsertAtTop(&p.field)?;
        p.window.root.Children()?.InsertAtTop(&p.body)?;
        p.fill()?;
        p.draw_field()?;
        Ok(p)
    }
    fn show(&self) {
        let all = &self.window.root;
        let go = || -> Result<()> {
            all.SetOpacity(0.0)?;
            motion::fade(all, 1.0, 190)?;
            if !motion::reduced() {
                self.body.SetScale(Vector3 { x: 1.14, y: 1.14, z: 1.0 })?;
                motion::scale(&self.body, 1.0, motion::Spring::Snappy)?;
            }
            Ok(())
        };
        go().log("Launchpad 등장");
        unsafe {
            let _ = ShowWindow(self.window.hwnd, SW_SHOW);
            apps::front(self.window.hwnd);
            SetTimer(Some(self.window.hwnd), T_FRONT, 200, None);
        }
        shell::raise_docks();
    }
    /// 닫고 원래 쓰던 창으로 돌아간다.
    fn dismiss(&self) {
        if unsafe { GetForegroundWindow() } == self.window.hwnd && !self.before.is_invalid() {
            let _ = unsafe { SetForegroundWindow(self.before) };
        }
        close();
    }
    fn leave(self: Rc<Self>) {
        self.closing.set(true);
        if motion::reduced() {
            // 이 창의 메시지를 처리하는 중일 수 있으므로 창은 타이머에서 없앤다.
            self.window.show(false);
        } else {
            let _ = motion::fade(&self.window.root, 0.0, 150);
            let _ = motion::scale(&self.body, 1.10, motion::Spring::Snappy);
        }
        unsafe { SetTimer(Some(self.window.hwnd), T_CLOSE, 170, None) };
        CLOSING.set(Some(self));
    }

    /// 앱 목록을 새로 받아 첫 쪽을 그리고, 나머지는 화면이 뜬 뒤에 그린다.
    fn fill(&self) -> Result<()> {
        {
            let mut st = self.st.borrow_mut();
            for v in st.tiles.drain(..).flatten() {
                self.strip.Children()?.Remove(&v)?;
            }
            st.list = LIST.lock().unwrap().clone();
            st.tiles = vec![None; st.list.len()];
        }
        self.search()?;
        let _ = unsafe { PostMessageW(Some(self.window.hwnd), WM_MORE, WPARAM(0), LPARAM(0)) };
        Ok(())
    }
    /// 아직 그리지 않은 칸을 한 쪽만큼 그린다. 남았으면 true.
    fn more(&self) -> Result<bool> {
        let mut st = self.st.borrow_mut();
        let left: Vec<usize> = (0..st.tiles.len()).filter(|i| st.tiles[*i].is_none()).collect();
        for &i in left.iter().take(self.grid.page()) {
            let v = self.tile(&st.list[i])?;
            match st.shown.iter().position(|s| *s == i) {
                Some(slot) => v.SetOffset(self.spot(slot))?,
                None => v.SetOpacity(0.0)?,
            }
            st.tiles[i] = Some(v);
        }
        Ok(left.len() > self.grid.page())
    }
    fn spot(&self, slot: usize) -> Vector3 {
        let (x, y) = self.grid.at(slot);
        Vector3 { x, y, z: 0.0 }
    }
    fn tile(&self, a: &App) -> Result<ContainerVisual> {
        let (g, icon, (cw, ch)) = (gfx(), self.grid.icon, self.grid.cell);
        let v = g.container()?;
        v.SetSize(kit::Vector2 { x: cw, y: ch })?;
        v.SetCenterPoint(Vector3 { x: cw / 2.0, y: icon / 2.0 + 4.0, z: 0.0 })?;
        let pic = g.sprite(icon, icon)?;
        pic.SetOffset(Vector3 { x: (cw - icon) / 2.0, y: 4.0, z: 0.0 })?;
        if let Some(art) = &a.art {
            pic.SetBrush(&g.paint(icon, icon, self.monitor.scale, |c| if art.1 { apps::draw_whole(c, &art.0, icon, 1.0) } else { apps::draw_plate(c, Some(&art.0), icon, &self.theme) })?)?;
        }
        v.Children()?.InsertAtTop(&pic)?;
        let name = g.sprite(cw - 8.0, 20.0)?;
        name.SetOffset(Vector3 { x: 4.0, y: icon + 9.0, z: 0.0 })?;
        name.SetBrush(&g.paint(cw - 8.0, 20.0, self.monitor.scale, |c| {
            // 밝은 배경에서도 읽히도록 옅은 그림자를 먼저 깐다.
            for (dy, color) in [(1.6, Rgba::hexa(0, 0.35)), (1.0, Rgba::hex(0xFFFFFF))] {
                c.text(&a.name, style(12.5, Weight::Medium, color), 0.0, dy, cw - 8.0, Align::Center, false)?;
            }
            Ok(())
        })?)?;
        v.Children()?.InsertAtTop(&name)?;
        self.strip.Children()?.InsertAtTop(&v)?;
        Ok(v)
    }

    /// 입력한 글자에 맞는 앱만 남기고 앞으로 모은다.
    fn search(&self) -> Result<()> {
        {
            let mut st = self.st.borrow_mut();
            let st = &mut *st;
            let q = format!("{}{}", st.query, st.typing);
            let was = std::mem::replace(&mut st.shown, find(&st.list, q.trim()));
            for slot in 0..st.shown.len().min(self.grid.page()) {
                let i = st.shown[slot];
                if st.tiles[i].is_none() {
                    st.tiles[i] = Some(self.tile(&st.list[i])?);
                }
            }
            for (i, v) in st.tiles.iter().enumerate() {
                let Some(v) = v else { continue };
                match st.shown.iter().position(|s| *s == i) {
                    Some(slot) => {
                        let to = self.spot(slot);
                        if was.contains(&i) {
                            motion::offset(v, to.x, to.y, motion::Spring::Snappy)?;
                        } else {
                            v.StopAnimation(h!("Offset"))?;
                            v.SetOffset(to)?;
                            motion::fade(v, 1.0, 140)?;
                        }
                    }
                    None if was.contains(&i) => motion::fade(v, 0.0, 110)?,
                    None => v.SetOpacity(0.0)?,
                }
            }
            st.pick = (!q.trim().is_empty() && !st.shown.is_empty()).then_some(0);
        }
        self.turn(0)?;
        self.ring()
    }
    fn pages(&self) -> usize {
        self.st.borrow().shown.len().div_ceil(self.grid.page()).max(1)
    }
    fn turn(&self, page: usize) -> Result<()> {
        let n = self.pages();
        let page = page.min(n - 1);
        self.st.borrow_mut().page = page;
        motion::offset(&self.strip, -(page as f32) * self.grid.w, 0.0, motion::Spring::Snappy)?;
        self.dots.Children()?.RemoveAll()?;
        for i in 0..if n > 1 { n } else { 0 } {
            let d = gfx().round_rect(7.0, 7.0, 3.5, Rgba::hexa(0xFFFFFF, if i == page { 0.95 } else { 0.38 }))?;
            d.SetOffset(Vector3 { x: self.dot(i, n) - 3.5, y: self.grid.dots() - 3.5, z: 0.0 })?;
            self.dots.Children()?.InsertAtTop(&d)?;
        }
        Ok(())
    }
    fn dot(&self, i: usize, n: usize) -> f32 {
        self.grid.w / 2.0 + (i as f32 - (n - 1) as f32 / 2.0) * DOT
    }
    /// 고른 칸 뒤에 밝은 판을 깐다.
    fn ring(&self) -> Result<()> {
        let pick = self.st.borrow().pick;
        if let Some(slot) = pick {
            let (x, y) = self.grid.at(slot);
            self.ring.SetOffset(Vector3 { x: x + (self.grid.cell.0 - self.grid.icon) / 2.0 - 9.0, y: y - 5.0, z: 0.0 })?;
        }
        self.ring.SetOpacity(if pick.is_some() { 1.0 } else { 0.0 })
    }
    fn step(&self, d: isize) -> Result<()> {
        let (n, pick, page) = {
            let st = self.st.borrow();
            (st.shown.len() as isize, st.pick, st.page)
        };
        if n == 0 {
            return Ok(());
        }
        let to = pick.map_or((page * self.grid.page()) as isize, |p| p as isize + d).clamp(0, n - 1) as usize;
        self.st.borrow_mut().pick = Some(to);
        if to / self.grid.page() != page {
            self.turn(to / self.grid.page())?;
        }
        self.ring()
    }
    fn draw_field(&self) -> Result<()> {
        let st = self.st.borrow();
        let text = format!("{}{}", st.query, st.typing);
        let (w, h) = FIELD;
        self.field.SetBrush(&gfx().paint(w, h, self.monitor.scale, |c| {
            let white = |a| Rgba::hexa(0xFFFFFF, a);
            c.fill_round(rect(0.0, 0.0, w, h), h / 2.0, white(0.42))?;
            c.fill_round(rect(1.0, 1.0, w - 2.0, h - 2.0), h / 2.0 - 1.0, Rgba::hexa(0x20222C, 0.42))?;
            c.svg(&Icon::Search.svg(white(0.85)), 24.0, (10.0, (h - 15.0) / 2.0), 15.0)?;
            let st = |a| style(13.5, Weight::Regular, white(a));
            let (shown, a) = if text.is_empty() { (t("검색", "Search"), 0.60) } else { (text.as_str(), 1.0) };
            let (tw, th) = measure(shown, st(a), 4000.0, false);
            let room = w - 32.0 - 16.0;
            c.text(shown, st(a), 32.0, (h - th) / 2.0, room, Align::Left, false)?;
            let x = 32.0 + if text.is_empty() { -1.5 } else { tw.min(room) + 0.5 };
            c.fill_round(rect(x, 7.0, 1.4, h - 14.0), 0.7, white(0.9))
        })?)
    }
    fn typed(&self) {
        self.draw_field().and_then(|_| self.search()).log("Launchpad 찾기");
    }
    fn run(&self, slot: usize) {
        let target = {
            let st = self.st.borrow();
            st.shown.get(slot).map(|i| (st.list[*i].launch.clone(), st.tiles[*i].clone()))
        };
        let Some((launch, tile)) = target else { return };
        if let Some(v) = tile {
            let _ = motion::scale(&v, 1.25, motion::Spring::Snappy);
        }
        apps::launch(&launch, "");
        close();
    }

    fn mouse(&self, lp: LPARAM) -> (f32, f32) {
        let (x, y) = point(lp);
        (x as f32 / self.monitor.scale, y as f32 / self.monitor.scale)
    }
    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let st = self.st.borrow();
        self.grid.slot(st.page, x, y).filter(|s| *s < st.shown.len())
    }
    fn dim(&self, slot: Option<usize>, to: f32) {
        let st = self.st.borrow();
        if let Some(v) = slot.and_then(|s| st.tiles[*st.shown.get(s)?].as_ref()) {
            let _ = motion::fade(v, to, 90);
        }
    }
    fn release(&self, x: f32, y: f32) -> Result<()> {
        let Some((sx, sy, slot)) = self.st.borrow_mut().press.take() else { return Ok(()) };
        let _ = unsafe { ReleaseCapture() };
        self.dim(slot, 1.0);
        let (page, n) = (self.st.borrow().page, self.pages());
        // 옆으로 끌면 쪽을 넘긴다.
        if (x - sx).abs() > 60.0 && (x - sx).abs() > (y - sy).abs() {
            return self.turn(if x < sx { page + 1 } else { page.saturating_sub(1) });
        }
        if (y - self.grid.dots()).abs() < 12.0
            && let Some(i) = (0..n).filter(|_| n > 1).find(|i| (x - self.dot(*i, n)).abs() < DOT / 2.0) {
                return self.turn(i);
            }
        match slot {
            Some(s) if self.hit(x, y) == slot => self.run(s),
            Some(_) => {}
            None if ((x - self.grid.w / 2.0).abs() < FIELD.0 / 2.0) && y < 36.0 + FIELD.1 + 8.0 => {}
            None => self.dismiss(),
        }
        Ok(())
    }
    fn wheel(&self, d: i32) -> Result<()> {
        // 한 번 굴릴 때 한 쪽만 넘긴다. 잠깐 멈추면 다시 센다.
        unsafe { SetTimer(Some(self.window.hwnd), T_WHEEL, 180, None) };
        let (sum, page) = {
            let mut st = self.st.borrow_mut();
            let was = st.wheel;
            st.wheel += d;
            if was.abs() >= 120 {
                return Ok(());
            }
            (st.wheel, st.page)
        };
        if sum.abs() < 120 {
            return Ok(());
        }
        self.turn(if sum < 0 { page + 1 } else { page.saturating_sub(1) })
    }
    fn key(&self, k: VIRTUAL_KEY) -> Result<()> {
        let page = self.st.borrow().page;
        match k {
            VK_ESCAPE => {
                if self.st.borrow().query.is_empty() {
                    self.dismiss();
                } else {
                    self.st.borrow_mut().query.clear();
                    self.typed();
                }
                Ok(())
            }
            VK_RETURN => {
                if let Some(s) = self.st.borrow().pick {
                    let _ = unsafe { PostMessageW(Some(self.window.hwnd), WM_MORE, WPARAM(1), LPARAM(s as isize)) };
                }
                Ok(())
            }
            VK_LEFT => self.step(-1),
            VK_RIGHT => self.step(1),
            VK_UP => self.step(-(self.grid.cols as isize)),
            VK_DOWN => self.step(self.grid.cols as isize),
            VK_PRIOR => self.turn(page.saturating_sub(1)),
            VK_NEXT => self.turn(page + 1),
            _ => Ok(()),
        }
    }
    /// 한글 입력기가 조합하는 글자를 검색 칸 안에 바로 보여 준다.
    fn compose(&self, flags: u32) {
        let read = |kind: IME_COMPOSITION_STRING| unsafe {
            let c = ImmGetContext(self.window.hwnd);
            let n = ImmGetCompositionStringW(c, kind, None, 0).max(0) as usize;
            let mut b = vec![0u16; n / 2];
            ImmGetCompositionStringW(c, kind, Some(b.as_mut_ptr().cast()), n as u32);
            let _ = ImmReleaseContext(self.window.hwnd, c);
            String::from_utf16_lossy(&b)
        };
        {
            let mut st = self.st.borrow_mut();
            if flags & GCS_RESULTSTR.0 != 0 {
                st.query += &read(GCS_RESULTSTR);
                st.typing.clear();
            }
            if flags & GCS_COMPSTR.0 != 0 {
                st.typing = read(GCS_COMPSTR);
            }
        }
        self.typed();
    }
}
const FIELD: (f32, f32) = (240.0, 30.0);

impl Handler for Pad {
    fn message(&self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        if self.closing.get() && !matches!(msg, WM_TIMER) {
            return None;
        }
        let r = match msg {
            WM_LBUTTONDOWN => {
                let (x, y) = self.mouse(lp);
                let slot = self.hit(x, y);
                self.dim(slot, 0.55);
                self.st.borrow_mut().press = Some((x, y, slot));
                unsafe { SetCapture(hwnd) };
                Ok(())
            }
            WM_LBUTTONUP => {
                let (x, y) = self.mouse(lp);
                self.release(x, y)
            }
            WM_MOUSEWHEEL => self.wheel((wp.0 >> 16) as u16 as i16 as i32),
            WM_MOUSEHWHEEL => self.wheel(-((wp.0 >> 16) as u16 as i16 as i32)),
            WM_KEYDOWN => self.key(VIRTUAL_KEY(wp.0 as u16)),
            WM_CHAR => {
                let c = char::from_u32(wp.0 as u32);
                {
                    let mut st = self.st.borrow_mut();
                    match c {
                        Some('\u{8}') => {
                            st.query.pop();
                        }
                        Some(c) if !c.is_control() && st.query.chars().count() < 60 => st.query.push(c),
                        _ => return Some(LRESULT(0)),
                    }
                }
                self.typed();
                Ok(())
            }
            WM_IME_SETCONTEXT => {
                // 조합 창을 따로 띄우지 않게 한다.
                return Some(unsafe { DefWindowProcW(hwnd, msg, wp, LPARAM(lp.0 & !(ISC_SHOWUICOMPOSITIONWINDOW as isize))) });
            }
            WM_IME_STARTCOMPOSITION => Ok(()),
            WM_IME_COMPOSITION => {
                self.compose(lp.0 as u32);
                Ok(())
            }
            WM_IME_ENDCOMPOSITION => {
                if !std::mem::take(&mut self.st.borrow_mut().typing).is_empty() {
                    self.typed();
                }
                Ok(())
            }
            WM_MORE if wp.0 == 1 => {
                self.run(lp.0 as usize);
                Ok(())
            }
            WM_MORE => self.more().map(|left| {
                if left {
                    let _ = unsafe { PostMessageW(Some(hwnd), WM_MORE, WPARAM(0), LPARAM(0)) };
                }
            }),
            WM_ACTIVATE if wp.0 & 0xFFFF == WA_INACTIVE as usize => {
                if current().is_some_and(|p| p.window.hwnd == hwnd) {
                    close();
                }
                Ok(())
            }
            WM_TIMER => {
                let _ = unsafe { KillTimer(Some(hwnd), wp.0) };
                match wp.0 {
                    T_CLOSE => {
                        CLOSING.take();
                    }
                    T_WHEEL => self.st.borrow_mut().wheel = 0,
                    // 앞서 닫힌 창 때문에 앞자리를 빼앗겼으면 한 번 더 가져온다.
                    T_FRONT if !self.closing.get() => {
                        if unsafe { GetForegroundWindow() } != hwnd {
                            apps::front(hwnd);
                        }
                        shell::raise_docks();
                    }
                    _ => {}
                }
                Ok(())
            }
            _ => return None,
        };
        r.log("Launchpad 입력");
        Some(LRESULT(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 초성과_치는_도중의_글자로도_찾는다() {
        for q in ["ㅋ", "크", "클", "크로", "크롬", "ㅋㄹ", "chrome", "CHR", ""] {
            assert!(matches("Chrome 크롬", q), "{q}");
        }
        for q in ["큰", "크림", "롬크", "chrone"] {
            assert!(!matches("Chrome 크롬", q), "{q}");
        }
        assert!(matches("파일 탐색기", "파일탐") && matches("파일 탐색기", "ㅍㅇㅌㅅㄱ") && matches("읽기", "일") && matches("발사", "밠"));
        assert!(matches("값어치", "가") && matches("값어치", "값") && !matches("값어치", "각"));
    }
    #[test]
    fn 칸_자리와_마우스_자리가_맞는다() {
        for (w, h) in [(1280.0, 720.0), (1920.0, 1080.0), (900.0, 1600.0)] {
            let g = Grid::new(w, h, 76.0);
            for s in 0..g.page() * 2 {
                let (x, y) = g.at(s);
                let page = s / g.page();
                assert_eq!(g.slot(page, x - page as f32 * w + g.cell.0 / 2.0, y + 20.0), Some(s));
            }
            assert!(g.dots() < h - 76.0 && g.at(g.page() - 1).1 + g.icon + 30.0 < g.dots());
        }
    }
    #[test]
    fn 앱이_아닌_항목을_뺀다() {
        assert!(is_noise("Uninstall Foo", "x") && is_noise("Foo 제거", "x") && is_noise("Foo", "https://a.b") && is_noise("Manual", r"C:\a\b.pdf"));
        assert!(!is_noise("메모장", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App"));
    }
}
