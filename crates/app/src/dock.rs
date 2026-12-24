//! 화면 아래 Dock. 보이는 창(클릭 통과)과 입력 창을 나눠, 확대된 아이콘이나 그림자가 다른 앱의 클릭을 막지 않게 한다.
use crate::apps::{self, Pixels};
use crate::fan;
use crate::look;
use crate::menu::{self, Item};
use crate::monitor::Monitor;
use crate::shell::{self, Entry};
use kit::config::Config;
use kit::gfx::{Canvas, gfx};
use kit::glass::Glass;
use kit::i18n::t;
use kit::text::{Align, Weight, label, style};
use kit::theme::Theme;
use kit::window::{Handler, Spec, Window};
use kit::windows::UI::Composition::*;
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::Graphics::Gdi::ScreenToClient;
use kit::windows::Win32::UI::Controls::WM_MOUSELEAVE;
use kit::windows::Win32::UI::Input::KeyboardAndMouse::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use kit::{LogErr, Vector2, Vector3, motion};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

const PAD: f32 = 6.0;
const GAP: f32 = 6.0;
const LABEL_ROOM: f32 = 64.0;
const HIDE_TIMER: usize = 1;
/// 다운로드 스택에 보여 줄 파일을 `FILES`에 다 읽어 두었다.
const WM_FAN: u32 = WM_APP + 41;
static FILES: std::sync::Mutex<Vec<fan::File>> = std::sync::Mutex::new(vec![]);
/// 앱이 뜨지 않아도 이만큼만 튄다.
const BOUNCES: i32 = 14;

#[derive(Clone, PartialEq)]
enum Kind {
    App(Entry),
    /// 고정한 앱 | 최근 앱 | 다운로드와 휴지통 사이의 선
    Separator(u8),
    Downloads,
    Trash(bool),
}
impl Kind {
    fn key(&self) -> String {
        match self {
            Self::App(e) => e.key.clone(),
            Self::Separator(i) => format!("|{i}"),
            Self::Downloads => "downloads".into(),
            Self::Trash(_) => "trash".into(),
        }
    }
    fn width(&self, size: f32) -> f32 {
        if matches!(self, Self::Separator(_)) { 15.0 } else { size + 2.0 }
    }
}

struct Tile {
    kind: Kind,
    visual: ContainerVisual,
    icon: SpriteVisual,
    dot: Option<SpriteVisual>,
    /// `B`: 확대 전 중심 x좌표
    props: CompositionPropertySet,
    base: f32,
}

struct Drag {
    key: String,
    start: (f32, f32),
    moved: bool,
}

struct State {
    tiles: Vec<Tile>,
    leaving: Vec<ContainerVisual>,
    /// 막대의 확대 전 왼쪽·오른쪽 끝
    bar: (f32, f32),
    hover: Option<String>,
    label: Option<(String, Glass)>,
    inside: bool,
    tucked: bool,
    drag: Option<Drag>,
    suppressed: bool,
    /// 앱이 많아 화면을 넘치면 Dock 전체를 줄이는 배율
    fit: f32,
}

pub struct Dock {
    pub monitor: Monitor,
    view: Window,
    input: Window,
    glass: Glass,
    /// 숨길 때 통째로 내려가는 층
    slide: ContainerVisual,
    icons: ContainerVisual,
    labels: ContainerVisual,
    /// C: 커서, K: 확대 정도(0~1), M: 최대 확대율-1, R: 영향 범위, L·E: 막대 양 끝
    props: CompositionPropertySet,
    theme: Theme,
    size: f32,
    mag: f32,
    autohide: bool,
    st: RefCell<State>,
}

/// 확대했을 때 `p`에 있던 점이 옮겨 갈 x좌표. 커서 바로 아래 점은 움직이지 않는다.
fn warp(p: &str) -> String {
    let d = format!("Clamp({p}-p.C,-p.R,p.R)");
    format!("({p}+p.K*0.5*p.M*({d}+p.R*0.318310*Sin(3.141593*{d}/p.R)))")
}

impl Dock {
    pub fn new(monitor: Monitor, cfg: &Config, theme: Theme) -> Result<Rc<Self>> {
        let size = cfg.dock_size;
        let mag = if cfg.dock_magnify { cfg.dock_magnify_size.max(size) } else { size };
        let g = gfx();
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let mut fail = None;
        let dock = Rc::new_cyclic(|me: &Weak<Self>| {
            let build = || -> Result<Self> {
                let view = Window::new(
                    Spec { class: "MacThemeDock", title: "Dock", ex: ex | WS_EX_LAYERED | WS_EX_TRANSPARENT, style: WS_POPUP, rect: monitor.rect, parent: None, visual: true },
                    me.clone(),
                )?;
                unsafe { SetLayeredWindowAttributes(view.hwnd, COLORREF(0), 255, LWA_ALPHA)? };
                let input = Window::new(
                    Spec { class: "MacThemeDockInput", title: "Dock", ex, style: WS_POPUP, rect: monitor.rect, parent: None, visual: false },
                    me.clone(),
                )?;
                let bar_h = size + PAD * 2.0;
                // Dock은 화면 아래 가운데에 놓인다. 아주 흐린 그림이라 막대 너비가 바뀌며 늘어나도 티가 나지 않는다.
                let top = 1.0 - (bar_h + GAP) * monitor.scale / (monitor.rect.bottom - monitor.rect.top).max(1) as f32;
                let still = crate::monitor::still(&monitor, &theme, [0.25, top.clamp(0.0, 1.0), 0.75, 1.0]);
                let glass = Glass::over(&theme, (bar_h * 0.40).min(32.0), monitor.scale, true, still.as_ref())?;
                let (slide, icons, labels) = (g.container()?, g.container()?, g.container()?);
                slide.Children()?.InsertAtTop(&glass.root)?;
                slide.Children()?.InsertAtTop(&icons)?;
                slide.Children()?.InsertAtTop(&labels)?;
                view.root.Children()?.InsertAtTop(&slide)?;
                let props = g.compositor.CreatePropertySet()?;
                for (k, v) in [("C", 0.0), ("K", 0.0), ("M", mag / size - 1.0), ("R", size * 2.7), ("L", 0.0), ("E", 0.0)] {
                    props.InsertScalar(&HSTRING::from(k), v)?;
                }
                Ok(Self {
                    monitor,
                    view,
                    input,
                    glass,
                    slide,
                    icons,
                    labels,
                    props,
                    theme,
                    size,
                    mag,
                    autohide: cfg.dock_autohide,
                    st: RefCell::new(State {
                        tiles: vec![],
                        leaving: vec![],
                        bar: (0.0, 0.0),
                        hover: None,
                        label: None,
                        inside: false,
                        tucked: false,
                        drag: None,
                        suppressed: false,
                        fit: 1.0,
                    }),
                })
            };
            build().map_err(|e| fail = Some(e)).unwrap_or_else(|_| {
                // new_cyclic은 실패를 돌려줄 수 없다. 감시 프로세스가 작업 표시줄을 되살린다.
                kit::log("Dock 창을 만들지 못했습니다");
                std::process::exit(3)
            })
        });
        if let Some(e) = fail {
            return Err(e);
        }
        dock.bind_bar()?;
        dock.view.place(monitor.rect.left, dock.view_top(), monitor.width(), dock.px(dock.view_h()), Some(HWND_TOPMOST));
        Ok(dock)
    }

    /// 확대했을 때 막대가 한쪽으로 늘어나는 폭
    fn spread(&self) -> f32 {
        0.5 * (self.mag - self.size) * 2.7
    }
    fn px(&self, dip: f32) -> i32 {
        (dip * self.monitor.scale).round() as i32
    }
    fn view_w(&self) -> f32 {
        self.monitor.width() as f32 / self.monitor.scale
    }
    fn view_h(&self) -> f32 {
        self.mag + PAD + GAP + LABEL_ROOM
    }
    fn view_top(&self) -> i32 {
        self.monitor.rect.bottom - self.px(self.view_h())
    }
    fn bar_h(&self) -> f32 {
        self.size + PAD * 2.0
    }
    /// 화면 아래에서 막대가 차지하는 높이(DIP).
    pub fn floor(&self) -> f32 {
        self.bar_h() + GAP * 2.0
    }
    /// 최대화한 창 아래로 비워 둘 높이(픽셀).
    pub fn reserved(&self) -> i32 {
        if self.autohide { 0 } else { self.px(self.bar_h() + GAP * 2.0) }
    }

    fn expression(&self, text: &str) -> Result<ExpressionAnimation> {
        let e = gfx().compositor.CreateExpressionAnimationWithExpression(&HSTRING::from(text))?;
        e.SetReferenceParameter(h!("p"), &self.props)?;
        Ok(e)
    }
    fn bind_bar(&self) -> Result<()> {
        let (l, r, h) = (warp("p.L"), warp("p.E"), self.bar_h());
        let y = self.view_h() - GAP - h;
        self.glass.root.StartAnimation(h!("Offset"), &self.expression(&format!("Vector3({l},{y},0)"))?)?;
        let size = self.expression(&format!("Vector2({r}-{l},{h})"))?;
        self.glass.root.StartAnimation(h!("Size"), &size)?;
        self.glass.clip.StartAnimation(h!("Size"), &size)
    }

    fn animate_scalar(props: &CompositionPropertySet, name: &HSTRING, to: f32, ms: i64) -> Result<()> {
        if motion::reduced() || ms == 0 {
            return props.InsertScalar(name, to);
        }
        let c = &gfx().compositor;
        let a = c.CreateScalarKeyFrameAnimation()?;
        let ease = c.CreateCubicBezierEasingFunction(Vector2 { x: 0.32, y: 0.72 }, Vector2 { x: 0.0, y: 1.0 })?;
        a.InsertKeyFrameWithEasingFunction(1.0, to, &ease)?;
        a.SetDuration(kit::windows::Foundation::TimeSpan { duration: ms * 10_000 })?;
        props.StartAnimation(name, &a)
    }

    // ── 내용 ──

    pub fn sync(&self, entries: &[Entry], trash_full: bool) {
        self.try_sync(entries, trash_full).log("Dock 갱신");
    }
    fn try_sync(&self, entries: &[Entry], trash_full: bool) -> Result<()> {
        let mut want: Vec<Kind> = entries.iter().cloned().map(Kind::App).collect();
        if let Some(i) = entries.iter().position(|e| !e.pinned).filter(|i| *i > 0) {
            want.insert(i, Kind::Separator(0));
        }
        want.extend([Kind::Separator(1), Kind::Downloads, Kind::Trash(trash_full)]);
        let mut st = self.st.borrow_mut();
        let first = st.tiles.is_empty();
        for v in st.leaving.drain(..) {
            self.icons.Children()?.Remove(&v)?;
        }
        let mut old = std::mem::take(&mut st.tiles);
        for kind in want {
            let key = kind.key();
            if let Some(i) = old.iter().position(|o| o.kind.key() == key) {
                let mut tile = old.remove(i);
                if matches!((&tile.kind, &kind), (Kind::Trash(a), Kind::Trash(b)) if a != b) {
                    self.paint_icon(&tile.icon, &kind)?;
                }
                if let (Kind::App(e), Some(dot)) = (&kind, &tile.dot) {
                    motion::fade(dot, if e.windows.is_empty() { 0.0 } else { 1.0 }, 180)?;
                    if !e.windows.is_empty() && matches!(&tile.kind, Kind::App(o) if o.windows.is_empty()) {
                        // 앱이 떴으니 그만 튄다.
                        tile.icon.StopAnimation(h!("Offset.Y"))?;
                        motion::offset(&tile.icon, (tile.kind.width(self.size) - self.size) / 2.0, 0.0, motion::Spring::Snappy)?;
                    }
                }
                tile.kind = kind;
                st.tiles.push(tile);
            } else {
                st.tiles.push(self.make_tile(kind, first)?);
            }
        }
        for o in old {
            motion::fade(&o.visual, 0.0, 160)?;
            motion::scale(&o.icon, 0.4, motion::Spring::Snappy)?;
            st.leaving.push(o.visual);
        }
        self.layout(&mut st, first)?;
        drop(st);
        self.place_input();
        Ok(())
    }

    fn layout(&self, st: &mut State, instant: bool) -> Result<()> {
        let total: f32 = st.tiles.iter().map(|t| t.kind.width(self.size)).sum();
        let mut x = (self.view_w() - total) / 2.0;
        let ms = if instant { 0 } else { 320 };
        let fit = fit(self.view_w(), total + (PAD + self.spread()) * 2.0);
        if (fit - st.fit).abs() > 0.001 {
            st.fit = fit;
            self.slide.SetCenterPoint(Vector3 { x: self.view_w() / 2.0, y: self.view_h(), z: 0.0 })?;
            motion::scale(&self.slide, fit, motion::Spring::Snappy)?;
        }
        st.bar = (x - PAD, x + total + PAD);
        Self::animate_scalar(&self.props, h!("L"), st.bar.0, ms)?;
        Self::animate_scalar(&self.props, h!("E"), st.bar.1, ms)?;
        let dragging = st.drag.as_ref().filter(|d| d.moved).map(|d| d.key.clone());
        for t in &mut st.tiles {
            let w = t.kind.width(self.size);
            let base = x + w / 2.0;
            x += w;
            let fresh = t.base < 0.0;
            t.base = base;
            if dragging.as_deref() != Some(&t.kind.key()) {
                Self::animate_scalar(&t.props, h!("B"), base, if fresh { 0 } else { ms })?;
            }
        }
        Ok(())
    }

    fn make_tile(&self, kind: Kind, instant: bool) -> Result<Tile> {
        let g = gfx();
        let w = kind.width(self.size);
        let visual = g.container()?;
        visual.SetSize(Vector2 { x: w, y: self.size })?;
        visual.SetAnchorPoint(Vector2 { x: 0.5, y: 1.0 })?;
        // 확대는 AnchorPoint(아래 가운데)를 기준으로 일어나므로 CenterPoint는 원점에 둔다.
        let props = g.compositor.CreatePropertySet()?;
        props.InsertScalar(h!("B"), 0.0)?;
        let y = self.view_h() - GAP - PAD;
        let move_x = self.expression(&format!("Vector3({},{y},0)", warp("t.B")))?;
        move_x.SetReferenceParameter(h!("t"), &props)?;
        visual.StartAnimation(h!("Offset"), &move_x)?;

        let icon = g.sprite(self.size, self.size)?;
        icon.SetCenterPoint(Vector3 { x: self.size / 2.0, y: self.size / 2.0, z: 0.0 })?;
        let mut dot = None;
        if matches!(kind, Kind::Separator(_)) {
            icon.SetSize(Vector2 { x: 1.0, y: self.size * 0.78 })?;
            icon.SetOffset(Vector3 { x: w / 2.0, y: self.size * 0.11, z: 0.0 })?;
            icon.SetBrush(&g.compositor.CreateColorBrushWithColor(self.theme.text2().alpha(0.28).ui())?)?;
        } else {
            icon.SetOffset(Vector3 { x: (w - self.size) / 2.0, y: 0.0, z: 0.0 })?;
            let grow = self.expression("Vector3(1+p.K*0.5*p.M*(1+Cos(3.141593*Clamp(t.B-p.C,-p.R,p.R)/p.R)),1+p.K*0.5*p.M*(1+Cos(3.141593*Clamp(t.B-p.C,-p.R,p.R)/p.R)),1)")?;
            grow.SetReferenceParameter(h!("t"), &props)?;
            visual.StartAnimation(h!("Scale"), &grow)?;
            self.paint_icon(&icon, &kind)?;
            if let Kind::App(e) = &kind {
                let d = g.round_rect(4.0, 4.0, 2.0, self.theme.text().alpha(0.72))?;
                d.SetOffset(Vector3 { x: w / 2.0 - 2.0, y: self.size + 0.5, z: 0.0 })?;
                d.SetOpacity(if e.windows.is_empty() { 0.0 } else { 1.0 })?;
                visual.Children()?.InsertAtTop(&d)?;
                dot = Some(d);
            }
        }
        visual.Children()?.InsertAtTop(&icon)?;
        if !instant && !matches!(kind, Kind::Separator(_)) {
            motion::appear(&icon, 0.4)?;
        }
        self.icons.Children()?.InsertAtTop(&visual)?;
        Ok(Tile { kind, visual, icon, dot, props, base: -1.0 })
    }

    fn paint_icon(&self, icon: &SpriteVisual, kind: &Kind) -> Result<()> {
        // 가장 크게 확대된 크기로 한 번만 그려 두면 확대 중에도 선명하다.
        let k = self.monitor.scale * self.mag / self.size;
        let brush = match kind {
            Kind::App(e) => {
                let mac = if e.own_icon.is_none() { look::picture(&e.id) } else { None };
                let px: Option<Pixels> = if e.own_icon.is_some() || mac.is_some() { None } else { apps::icon(&e.launch) };
                gfx().paint(self.size, self.size, k, |c| match (e.own_icon, &mac) {
                    (Some(f), _) => f(c, self.size),
                    (_, Some(p)) => apps::draw_whole(c, p, self.size, 1.0),
                    _ => apps::draw_plate(c, px.as_ref(), self.size, &self.theme),
                })?
            }
            // imageres.dll의 번호: 184 다운로드 폴더, 54 가득 찬 휴지통, 55 빈 휴지통
            Kind::Downloads => {
                let px = crate::icons::picture(184).or_else(|| fan::downloads().and_then(|d| apps::icon(&d.to_string_lossy())));
                gfx().paint(self.size, self.size, k, |c| px.as_ref().map_or(Ok(()), |p| apps::draw_whole(c, p, self.size, 0.92)))?
            }
            Kind::Trash(full) => {
                let px = crate::icons::picture(if *full { 54 } else { 55 });
                gfx().paint(self.size, self.size, k, |c| match &px {
                    Some(p) => apps::draw_whole(c, p, self.size, 0.90),
                    None => draw_trash(c, self.size, *full, self.theme.dark),
                })?
            }
            Kind::Separator(_) => return Ok(()),
        };
        brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::MagLinearMinLinearMipLinear)?;
        icon.SetBrush(&brush)
    }

    // ── 입력 ──

    fn place_input(&self) {
        let st = self.st.borrow();
        let (mut l, mut r) = st.bar;
        let mut h = self.bar_h() + GAP;
        if st.tucked {
            h = 2.0 / self.monitor.scale;
        } else if st.inside && self.mag > self.size {
            (l, r) = (l - self.spread(), r + self.spread());
            h = self.mag + PAD + GAP;
        }
        let mid = self.view_w() / 2.0;
        (l, r) = (mid + (l - mid) * st.fit, mid + (r - mid) * st.fit);
        if !st.tucked {
            h *= st.fit;
        }
        let (l, r) = (l.max(0.0), r.min(self.view_w()));
        let hpx = self.px(h).max(2);
        self.input.place(self.monitor.rect.left + self.px(l), self.monitor.rect.bottom - hpx, self.px(r - l), hpx, None);
    }

    pub fn hwnd(&self) -> HWND {
        self.input.hwnd
    }
    pub fn set_visible(&self, on: bool) {
        self.st.borrow_mut().suppressed = !on;
        if on {
            self.raise();
        }
        self.view.show(on);
        self.input.show(on);
        if on && self.autohide {
            let away = !self.st.borrow().inside;
            self.tuck(away);
        }
    }
    pub fn raise(&self) {
        for w in [&self.view, &self.input] {
            unsafe {
                let _ = SetWindowPos(w.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
    }
    fn tuck(&self, away: bool) {
        self.st.borrow_mut().tucked = away;
        let y = if away { self.bar_h() + GAP + 40.0 } else { 0.0 };
        motion::offset(&self.slide, 0.0, y, motion::Spring::Snappy).log("Dock 숨김");
        self.place_input();
    }

    /// 커서 위치. Dock을 줄여 그렸으면 줄이기 전 좌표로 바꾼다.
    fn cursor(&self) -> (f32, f32) {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
            let _ = ScreenToClient(self.view.hwnd, &mut p);
        }
        let (mid, floor, k) = (self.view_w() / 2.0, self.view_h(), self.st.borrow().fit);
        (mid + (p.x as f32 / self.monitor.scale - mid) / k, floor + (p.y as f32 / self.monitor.scale - floor) / k)
    }
    fn hit(&self, x: f32) -> Option<String> {
        let st = self.st.borrow();
        st.tiles
            .iter()
            .filter(|t| !matches!(t.kind, Kind::Separator(_)))
            .find(|t| (x - t.base).abs() <= t.kind.width(self.size) / 2.0)
            .map(|t| t.kind.key())
    }

    fn mouse_move(&self) -> Result<()> {
        let (x, y) = self.cursor();
        let bar = self.st.borrow().bar;
        self.props.InsertScalar(h!("C"), x.clamp(bar.0, bar.1))?;
        if !self.st.borrow().inside {
            self.st.borrow_mut().inside = true;
            let mut e = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.input.hwnd, dwHoverTime: 0 };
            unsafe {
                let _ = TrackMouseEvent(&mut e);
                let _ = KillTimer(Some(self.input.hwnd), HIDE_TIMER);
            }
            if self.st.borrow().tucked {
                self.tuck(false);
            }
            Self::animate_scalar(&self.props, h!("K"), 1.0, 170)?;
            self.place_input();
        }
        if self.drag_move(x, y)? {
            return self.set_hover(None);
        }
        self.set_hover(self.hit(x))
    }

    fn mouse_leave(&self) -> Result<()> {
        self.st.borrow_mut().inside = false;
        Self::animate_scalar(&self.props, h!("K"), 0.0, 260)?;
        self.set_hover(None)?;
        self.place_input();
        if self.autohide {
            unsafe { SetTimer(Some(self.input.hwnd), HIDE_TIMER, 450, None) };
        }
        Ok(())
    }

    fn set_hover(&self, key: Option<String>) -> Result<()> {
        // 펼친 스택과 이름표가 겹치지 않게 한다.
        let key = key.filter(|_| !fan::is_open());
        let mut st = self.st.borrow_mut();
        if st.hover == key {
            return Ok(());
        }
        st.hover = key.clone();
        if let Some((_, g)) = st.label.take() {
            self.labels.Children()?.Remove(&g.root)?;
        }
        let Some(tile) = key.and_then(|k| st.tiles.iter().find(|t| t.kind.key() == k)) else { return Ok(()) };
        let name = match &tile.kind {
            Kind::App(e) => e.name.clone(),
            Kind::Trash(_) => t("휴지통", "Trash").into(),
            Kind::Downloads => t("다운로드", "Downloads").into(),
            Kind::Separator(_) => return Ok(()),
        };
        let scale = self.monitor.scale;
        let (text, w, h) = label(&name, style(13.0, Weight::Medium, self.theme.text()), None, Align::Left, false, scale)?;
        let (w, h) = (w.min(320.0) + 22.0, h + 11.0);
        let g = Glass::new(&self.theme, h / 2.0, scale, true)?;
        g.resize(w, h)?;
        text.SetOffset(Vector3 { x: 11.0, y: 5.0, z: 0.0 })?;
        g.content.Children()?.InsertAtTop(&text)?;
        g.root.SetAnchorPoint(Vector2 { x: 0.5, y: 1.0 })?;
        let y = self.view_h() - GAP - PAD - self.mag - 9.0;
        let follow = self.expression(&format!("Vector3({},{y},0)", warp("t.B")))?;
        follow.SetReferenceParameter(h!("t"), &tile.props)?;
        g.root.StartAnimation(h!("Offset"), &follow)?;
        g.root.SetOpacity(0.0)?;
        motion::fade(&g.root, 1.0, 110)?;
        self.labels.Children()?.InsertAtTop(&g.root)?;
        let k = tile.kind.key();
        st.label = Some((k, g));
        Ok(())
    }

    fn press(&self, down: bool) -> Result<()> {
        if down && fan::close() {
            return Ok(());
        }
        let (x, y) = self.cursor();
        let key = self.hit(x);
        let mut st = self.st.borrow_mut();
        let Some(tile) = st.tiles.iter().find(|t| Some(t.kind.key()) == key) else { return Ok(()) };
        motion::scale(&tile.icon, if down { 0.88 } else { 1.0 }, motion::Spring::Bouncy)?;
        if down {
            st.drag = key.map(|key| Drag { key, start: (x, y), moved: false });
            unsafe { SetCapture(self.input.hwnd) };
        }
        Ok(())
    }

    /// 고정한 앱을 끌어 순서를 바꾼다. 끄는 중이면 true.
    fn drag_move(&self, x: f32, y: f32) -> Result<bool> {
        let mut st = self.st.borrow_mut();
        let Some(d) = &mut st.drag else { return Ok(false) };
        if !d.moved && (x - d.start.0).abs() < 6.0 {
            return Ok(false);
        }
        d.moved = true;
        let key = d.key.clone();
        let Some(from) = st.tiles.iter().position(|t| t.kind.key() == key) else { return Ok(false) };
        if !matches!(&st.tiles[from].kind, Kind::App(e) if e.pinned) {
            return Ok(false);
        }
        st.tiles[from].props.StopAnimation(h!("B"))?;
        st.tiles[from].props.InsertScalar(h!("B"), x)?;
        st.tiles[from].visual.SetOpacity(if y < -40.0 { 0.45 } else { 1.0 })?;
        let to = st.tiles.iter().position(|t| matches!(&t.kind, Kind::App(e) if e.pinned) && (x - t.base).abs() < self.size / 2.0);
        if let Some(to) = to.filter(|to| *to != from) {
            let tile = st.tiles.remove(from);
            st.tiles.insert(to, tile);
            self.layout(&mut st, false)?;
        }
        Ok(true)
    }

    fn release(&self) -> Result<()> {
        unsafe {
            let _ = ReleaseCapture();
        }
        let Some(d) = self.st.borrow_mut().drag.take() else { return Ok(()) };
        let (_, y) = self.cursor();
        let (kind, order) = {
            let mut st = self.st.borrow_mut();
            let Some(tile) = st.tiles.iter().find(|t| t.kind.key() == d.key) else { return Ok(()) };
            motion::scale(&tile.icon, 1.0, motion::Spring::Bouncy)?;
            tile.visual.SetOpacity(1.0)?;
            let kind = tile.kind.clone();
            self.layout(&mut st, false)?;
            let order: Vec<String> = st.tiles.iter().filter(|t| matches!(&t.kind, Kind::App(e) if e.pinned)).map(|t| t.kind.key()).collect();
            (kind, order)
        };
        if d.moved {
            if let Kind::App(e) = &kind {
                // Dock 위로 멀리 끌어내면 고정을 푼다.
                if e.pinned && y < -40.0 { shell::unpin(&e.key) } else { shell::reorder(&order) }
            }
            return Ok(());
        }
        if !matches!(&kind, Kind::App(e) if e.launch == apps::APPS) {
            crate::launchpad::close();
        }
        match kind {
            Kind::App(e) => {
                if e.windows.is_empty() && e.launch != apps::APPS {
                    self.set_hover(None)?;
                    self.bounce(&e.key)?;
                }
                shell::click(&e);
            }
            Kind::Trash(_) => apps::launch("shell:RecycleBinFolder", ""),
            Kind::Downloads => {
                let hwnd = self.input.hwnd.0 as isize;
                std::thread::spawn(move || unsafe {
                    use kit::windows::Win32::System::Com::*;
                    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                    let files = fan::load();
                    *FILES.lock().unwrap() = files;
                    let _ = PostMessageW(Some(HWND(hwnd as _)), WM_FAN, WPARAM(0), LPARAM(0));
                    CoUninitialize();
                });
            }
            Kind::Separator(_) => {}
        }
        Ok(())
    }

    fn bounce(&self, key: &str) -> Result<()> {
        let st = self.st.borrow();
        match st.tiles.iter().find(|t| t.kind.key() == key) {
            Some(t) => motion::bounce(&t.icon, 0.0, self.size * 0.42, BOUNCES),
            None => Ok(()),
        }
    }

    /// Dock 좌표 `x`에 있는 아이콘 바로 위의 화면 좌표
    fn above(&self, x: f32) -> (i32, i32) {
        let (mid, k) = (self.view_w() / 2.0, self.st.borrow().fit);
        (self.monitor.rect.left + self.px(mid + (x - mid) * k), self.monitor.rect.bottom - self.px((GAP + PAD + self.mag + 6.0) * k))
    }
    fn open_fan(&self, files: &[fan::File]) {
        let base = self.st.borrow().tiles.iter().find(|t| t.kind == Kind::Downloads).map(|t| t.base);
        self.set_hover(None).log("이름표");
        if let Some(x) = base {
            fan::show(files, self.above(x), &self.monitor, &self.theme);
        }
    }

    fn context(&self) {
        let (x, _) = self.cursor();
        let key = self.hit(x);
        let found = {
            let st = self.st.borrow();
            st.tiles.iter().find(|t| Some(t.kind.key()) == key).map(|t| (t.kind.clone(), t.base))
        };
        self.set_hover(None).log("이름표");
        let (kind, base) = found.unwrap_or((Kind::Separator(0), x));
        let at = self.above(base);
        let open = |items: &[Item]| menu::popup(items, at, menu::Anchor::Bottom, &self.monitor, &self.theme);
        match kind {
            Kind::App(e) => {
                let mut items: Vec<Item> = e.windows.iter().take(12).map(|w| Item::new(&apps::title(*w))).collect();
                let n = items.len();
                if n > 0 {
                    items.push(Item::sep());
                }
                items.push(Item::new(t("Dock에 유지", "Keep in Dock")).check(e.pinned));
                items.push(Item::new(if n > 0 { t("새로운 윈도우", "New Window") } else { t("열기", "Open") }));
                if n > 0 {
                    items.push(Item::sep());
                    items.push(Item::new(t("가리기", "Hide")));
                    items.push(Item::new(t("종료", "Quit")));
                }
                // 신호등 단추를 입힐 수 있는 앱에만 끄고 켜는 항목을 보여 준다.
                let cfg = shell::config();
                let exe = e.id.exe.clone().filter(|x| n > 0 && cfg.titlebars && crate::policy::verified() && !crate::policy::blocked_by_name(x, &[]));
                if let Some(x) = &exe {
                    items.insert(n + 3, Item::new(t("신호등 단추 사용", "Use Traffic Light Buttons")).check(!crate::policy::blocked_by_name(x, &cfg.titlebar_exclude)));
                }
                let Some(mut i) = open(&items) else { return };
                if let Some(x) = &exe {
                    if i == n + 3 {
                        return shell::toggle_titlebar(x);
                    }
                    i -= (i > n + 3) as usize;
                }
                let sep = (n > 0) as usize;
                match i {
                    i if i < n => apps::activate(e.windows[i]),
                    i if i == n + sep => if e.pinned { shell::unpin(&e.key) } else { shell::pin(&e) },
                    i if i == n + sep + 1 => apps::launch(&e.launch, &e.args),
                    i if i == n + sep + 3 => e.windows.iter().for_each(|w| unsafe {
                        let _ = ShowWindowAsync(*w, SW_MINIMIZE);
                    }),
                    _ => shell::quit(&e.windows),
                }
            }
            Kind::Trash(full) => match open(&[Item::new(t("열기", "Open")), Item::sep(), Item::new(t("휴지통 비우기…", "Empty Trash…")).enable(full)]) {
                Some(0) => apps::launch("shell:RecycleBinFolder", ""),
                // Windows의 확인 창을 그대로 띄워 실수로 지우지 않게 한다.
                Some(2) => unsafe {
                    let _ = kit::windows::Win32::UI::Shell::SHEmptyRecycleBinW(None, None, 0);
                    shell::refresh();
                },
                _ => {}
            },
            Kind::Downloads => {
                if let (Some(0), Some(d)) = (open(&[Item::new(t("“다운로드” 열기", "Open “Downloads”"))]), fan::downloads()) {
                    apps::launch(&d.to_string_lossy(), "");
                }
            }
            Kind::Separator(_) => {
                let c = shell::config();
                let items = [
                    Item::new(t("확대", "Magnification")).check(c.dock_magnify),
                    Item::new(t("자동으로 가리기", "Hide Automatically")).check(c.dock_autohide),
                    Item::sep(),
                    Item::new(t("Dock 설정…", "Dock Settings…")),
                ];
                match open(&items) {
                    Some(0) => shell::edit(|c| c.dock_magnify = !c.dock_magnify),
                    Some(1) => shell::edit(|c| c.dock_autohide = !c.dock_autohide),
                    Some(3) => shell::open_settings("dock"),
                    _ => {}
                }
            }
        }
    }
}

impl Handler for Dock {
    fn message(&self, hwnd: HWND, msg: u32, wp: WPARAM, _: LPARAM) -> Option<LRESULT> {
        if hwnd != self.input.hwnd {
            return None;
        }
        let r = match msg {
            WM_MOUSEMOVE => self.mouse_move(),
            WM_MOUSELEAVE => self.mouse_leave(),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => self.press(true),
            WM_LBUTTONUP => self.release(),
            WM_RBUTTONUP => {
                self.context();
                Ok(())
            }
            WM_FAN => {
                let files = std::mem::take(&mut *FILES.lock().unwrap());
                self.open_fan(&files);
                Ok(())
            }
            WM_MOUSEACTIVATE => return Some(LRESULT(MA_NOACTIVATE as isize)),
            WM_TIMER if wp.0 == HIDE_TIMER => {
                unsafe {
                    let _ = KillTimer(Some(hwnd), HIDE_TIMER);
                }
                if !self.st.borrow().inside && !self.st.borrow().suppressed {
                    self.tuck(true);
                }
                Ok(())
            }
            crate::taskbar::WM_APPBAR => {
                shell::appbar(wp);
                Ok(())
            }
            _ => return None,
        };
        r.log("Dock 입력");
        Some(LRESULT(0))
    }
}

/// 막대 너비가 화면보다 넓으면 줄일 배율
fn fit(view: f32, bar: f32) -> f32 {
    ((view - GAP * 2.0) / bar).clamp(0.3, 1.0)
}
fn draw_trash(c: &Canvas, s: f32, full: bool, dark: bool) -> Result<()> {
    let (body, edge, lid) = if dark { ("#c9ced6", "#ffffff", 0.62) } else { ("#eef1f5", "#8f98a6", 0.88) };
    let paper = if full {
        r##"<path d="M17 21l6-9 7 5 6-7 8 6 5-3 1 9z" fill="#ffffff" stroke="#b8bfca" stroke-width="0.900" stroke-linejoin="round"/><path d="M23 12l3 7M36 10l-1 9M44 16l-3 5" stroke="#cfd5de" stroke-width="0.900" fill="none"/>"##
    } else {
        ""
    };
    let svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="{body}" stop-opacity="0.95"/><stop offset="0.3" stop-color="#ffffff" stop-opacity="{lid}"/><stop offset="1" stop-color="{body}" stop-opacity="0.72"/></linearGradient></defs>{paper}<path d="M13.500 20h37l-3.600 34.200a4.500 4.500 0 0 1-4.500 4H21.600a4.500 4.500 0 0 1-4.500-4z" fill="url(#g)" stroke="{edge}" stroke-opacity="0.55" stroke-width="1"/><path d="M23 27l1.700 24M32 27v24M41 27l-1.700 24" stroke="#7d8695" stroke-opacity="0.42" stroke-width="1.700" stroke-linecap="round" fill="none"/><rect x="11" y="17" width="42" height="5" rx="2.500" fill="{body}" stroke="{edge}" stroke-opacity="0.6" stroke-width="0.900"/></svg>"##
    );
    c.svg(&svg, 64.0, (0.0, 0.0), s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 앱이_많을_때만_줄인다() {
        assert_eq!(fit(1280.0, 900.0), 1.0);
        let k = fit(1280.0, 1600.0);
        assert!(k < 1.0 && 1600.0 * k <= 1280.0);
        assert_eq!(fit(100.0, 1e6), 0.3);
    }
}
