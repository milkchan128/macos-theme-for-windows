//! 오른쪽 위에 뜨는 제어 센터와 알림 센터. 유리 조각을 쌓아 만들고, 닫으면 창과 작업 스레드를 모두 없앤다.
use crate::monitor::Monitor;
use crate::system::{self, ART, Cmd, Data, Note};
use crate::{apps, power, shell, state};
use kit::config::Appearance;
use kit::gfx::{Canvas, Rgba, gfx, rect};
use kit::glass::Glass;
use kit::i18n::{Kst, korean, kst, kst_now, t};
use kit::icons::Icon;
use kit::text::{Align, Weight, measure, style};
use kit::theme::Theme;
use kit::window::{Handler, Spec, Window, point};
use kit::windows::UI::Composition::*;
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::UI::Controls::WM_MOUSELEAVE;
use kit::windows::Win32::UI::Input::KeyboardAndMouse::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use kit::{LogErr, Vector2, Vector3, motion};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Controls,
    Notes,
}

/// 창 가장자리에 그림자가 잘리지 않도록 두는 여백
const EDGE: f32 = 30.0;
const GAP: f32 = 10.0;
/// 제어 센터의 한 칸. 네 칸이 한 줄이다.
const CELL: f32 = 70.0;
const SPACE: f32 = 14.0;
const CONTROLS_W: f32 = CELL * 4.0 + SPACE * 3.0;
const NOTES_W: f32 = 344.0;
/// 슬라이더 막대의 두께
const TRACK: f32 = 9.0;
const T_CLOSE: usize = 1;
const T_FRONT: usize = 2;

type Click = Rc<dyn Fn(&Panel)>;
type Slide = Rc<dyn Fn(&Panel, f32)>;
enum Act {
    Click(Click),
    Slide { set: Slide, fill: SpriteVisual, w: f32 },
}
struct Hit {
    rect: (f32, f32, f32, f32),
    veil: Option<SpriteVisual>,
    act: Act,
}

pub struct Panel {
    pub kind: Kind,
    pub monitor: Monitor,
    /// 뒤 배경 밝기에 맞춘 색
    theme: Theme,
    /// 사용자가 고른 어두운 모드
    dark_mode: bool,
    window: Window,
    body: ContainerVisual,
    hits: RefCell<Vec<Rc<Hit>>>,
    over: RefCell<Option<Rc<Hit>>>,
    drag: RefCell<Option<Rc<Hit>>>,
    tracking: Cell<bool>,
    scroll: Cell<f32>,
    overflow: Cell<f32>,
    /// 달력이 보여 주는 달. 이번 달에서 몇 달 떨어졌는지
    month: Cell<i64>,
    tx: RefCell<Option<Sender<Cmd>>>,
    size: (f32, f32),
    born: Instant,
    /// 패널을 열기 전에 쓰던 창
    before: HWND,
}

thread_local!(static OPEN: RefCell<Option<Rc<Panel>>> = const { RefCell::new(None) });

fn current() -> Option<Rc<Panel>> {
    OPEN.with_borrow(|o| o.clone())
}
/// 같은 패널을 다시 누르면 닫고, 다른 패널이면 바꿔 연다.
pub fn toggle(kind: Kind, monitor: &Monitor, theme: &Theme) {
    let was = current().filter(|p| p.kind == kind && p.monitor.handle == monitor.handle).is_some();
    if was {
        return dismiss();
    }
    close(true);
    open(kind, monitor, theme, true);
}
/// 닫고 원래 쓰던 창으로 돌아간다. 그냥 닫으면 Windows가 떠 있던 알림 배너에 초점을 주기도 한다.
fn dismiss() {
    if let Some(p) = current()
        && unsafe { GetForegroundWindow() } == p.window.hwnd
        && !p.before.is_invalid() {
            let _ = unsafe { SetForegroundWindow(p.before) };
        }
    close(true);
}
fn open(kind: Kind, monitor: &Monitor, theme: &Theme, animate: bool) {
    if let Some(p) = Panel::new(kind, monitor, theme, animate).log("패널") {
        let width = if kind == Kind::Controls { CONTROLS_W } else { NOTES_W };
        crate::banner::make_room(((width + EDGE - 10.0) * monitor.scale) as i32);
        OPEN.set(Some(p));
    }
}
pub fn close(animate: bool) {
    let Some(p) = OPEN.take() else { return };
    crate::banner::make_room(0);
    p.tx.take();
    if !animate || motion::reduced() {
        return;
    }
    let away = if p.kind == Kind::Notes { 40.0 } else { 0.0 };
    let _ = motion::fade(&p.body, 0.0, 130);
    let _ = motion::offset(&p.body, away, 0.0, motion::Spring::Snappy);
    unsafe { SetTimer(Some(p.window.hwnd), T_CLOSE, 150, None) };
    CLOSING.set(Some(p));
}
thread_local!(static CLOSING: RefCell<Option<Rc<Panel>>> = const { RefCell::new(None) });

/// 앞 창이 바뀌었을 때 셸이 부른다. 패널이 앞자리를 얻지 못한 채 떠 있어도 다른 창을 쓰기 시작하면 닫는다.
pub fn lost(to: HWND) {
    if let Some(p) = current()
        && p.born.elapsed() > Duration::from_millis(600)
        && to != p.window.hwnd
        && unsafe { GetForegroundWindow() } != p.window.hwnd
        && apps::pid(to) != std::process::id() {
            close(true);
        }
}

/// 상태가 바뀌었을 때 셸이 부른다. 슬라이더를 끄는 중에는 건드리지 않는다.
pub fn refresh() {
    if let Some(p) = current()
        && p.drag.borrow().is_none() {
            p.draw().log("패널 갱신");
        }
}
/// 색이나 화면 구성이 바뀌어 셸을 다시 만들 때, 열려 있던 패널도 새 모양으로 바꾼다.
pub fn rebuild(theme: &Theme) {
    let Some(p) = current() else { return };
    close(false);
    let Some(m) = Monitor::all().into_iter().find(|m| m.handle == p.monitor.handle) else { return };
    open(p.kind, &m, theme, false);
}

impl Panel {
    fn new(kind: Kind, monitor: &Monitor, theme: &Theme, animate: bool) -> Result<Rc<Self>> {
        let before = unsafe { GetForegroundWindow() };
        let s = monitor.scale;
        let w = EDGE * 2.0 + if kind == Kind::Controls { CONTROLS_W } else { NOTES_W };
        let top = monitor.rect.top + (crate::menubar::HEIGHT * s) as i32;
        let bottom = monitor.work.bottom.max(top + 200);
        let (pw, ph) = ((w * s) as i32, bottom - top);
        // 오른쪽 여백은 그림자 여백보다 좁게 보이도록 화면 밖으로 조금 넘긴다.
        let left = monitor.rect.right - pw + ((EDGE - 10.0) * s) as i32;
        let body = gfx().container()?;
        let p = Rc::new_cyclic(|me: &Weak<Panel>| Panel {
            kind,
            monitor: *monitor,
            theme: theme.over(crate::monitor::brightness(&RECT { left: left + (EDGE * s) as i32, top, right: monitor.rect.right, bottom: bottom.min(top + (640.0 * s) as i32) })),
            dark_mode: theme.dark,
            window: Window::new(
                Spec {
                    class: "MacThemePanel",
                    title: if kind == Kind::Controls { t("제어 센터", "Control Center") } else { t("알림 센터", "Notification Center") },
                    ex: WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                    style: WS_POPUP,
                    rect: RECT { left, top, right: left + pw, bottom },
                    parent: None,
                    visual: true,
                },
                me.clone(),
            )
            .expect("패널 창"),
            body,
            hits: Default::default(),
            over: Default::default(),
            drag: Default::default(),
            tracking: Cell::new(false),
            scroll: Cell::new(0.0),
            overflow: Cell::new(0.0),
            month: Cell::new(0),
            tx: RefCell::new(None),
            size: (w, ph as f32 / s),
            born: Instant::now(),
            before,
        });
        p.window.root.Children()?.InsertAtTop(&p.body)?;
        p.tx.replace(Some(system::watch(shell::hub().unwrap_or_default(), kind == Kind::Notes)));
        p.draw()?;
        if animate {
            if kind == Kind::Notes {
                p.body.SetOpacity(0.0)?;
                p.body.SetOffset(Vector3 { x: if motion::reduced() { 0.0 } else { 60.0 }, y: 0.0, z: 0.0 })?;
                motion::fade(&p.body, 1.0, 180)?;
                motion::offset(&p.body, 0.0, 0.0, motion::Spring::Snappy)?;
            } else {
                p.body.SetCenterPoint(Vector3 { x: w - EDGE, y: 0.0, z: 0.0 })?;
                motion::appear(&p.body, 0.9)?;
            }
        }
        #[cfg(debug_assertions)]
        if crate::preview::data().is_some() {
            let _ = unsafe { ShowWindow(p.window.hwnd, SW_SHOWNA) };
            return Ok(p);
        }
        unsafe {
            let _ = ShowWindow(p.window.hwnd, SW_SHOW);
        }
        crate::apps::front(p.window.hwnd);
        unsafe { SetTimer(Some(p.window.hwnd), T_FRONT, 200, None) };
        Ok(p)
    }
    fn send(&self, c: Cmd) {
        if let Some(tx) = &*self.tx.borrow() {
            let _ = tx.send(c);
        }
    }

    fn draw(&self) -> Result<()> {
        self.body.Children()?.RemoveAll()?;
        self.hits.borrow_mut().clear();
        self.over.take();
        let d = system::data();
        match self.kind {
            Kind::Controls => self.controls(&d),
            Kind::Notes => self.notes(&d),
        }
    }

    // ── 조각 ──

    fn tile(&self, x: f32, y: f32, w: f32, h: f32, radius: f32) -> Result<ContainerVisual> {
        let g = Glass::new(&self.theme, radius, self.monitor.scale, true)?;
        g.resize(w, h)?;
        g.root.SetOffset(Vector3 { x, y, z: 0.0 })?;
        self.body.Children()?.InsertAtTop(&g.root)?;
        Ok(g.content)
    }
    fn paint(&self, on: &ContainerVisual, x: f32, y: f32, w: f32, h: f32, f: impl FnOnce(&Canvas) -> Result<()>) -> Result<()> {
        let v = gfx().sprite(w, h)?;
        v.SetOffset(Vector3 { x, y, z: 0.0 })?;
        v.SetBrush(&gfx().paint(w, h, self.monitor.scale, f)?)?;
        on.Children()?.InsertAtTop(&v)
    }
    /// `on` 안의 `(x, y)`에 눌리는 영역을 둔다. `at`은 `on`의 왼쪽 위 좌표.
    fn click(&self, on: &ContainerVisual, at: (f32, f32), r: (f32, f32, f32, f32), radius: f32, f: impl Fn(&Panel) + 'static) -> Result<()> {
        let veil = gfx().round_rect(r.2, r.3, radius, self.theme.text().alpha(0.10))?;
        veil.SetOffset(Vector3 { x: r.0, y: r.1, z: 0.0 })?;
        veil.SetOpacity(0.0)?;
        on.Children()?.InsertAtTop(&veil)?;
        self.hits.borrow_mut().push(Rc::new(Hit { rect: (at.0 + r.0, at.1 + r.1, r.2, r.3), veil: Some(veil), act: Act::Click(Rc::new(f)) }));
        Ok(())
    }

    // ── 제어 센터 ──

    /// 켜진 기능은 어두운 배경에서는 흰 바탕에 강조색 아이콘, 밝은 배경에서는 강조색 바탕에 흰 아이콘으로 보인다.
    fn lit(&self) -> (Rgba, Rgba) {
        let white = Rgba::hex(0xFFFFFF);
        if self.theme.dark { (white, self.theme.accent) } else { (self.theme.accent, white) }
    }
    /// 동그란 아이콘과 글. `on`이 None이면 이 PC에 없는 기능이라 꺼진 모습으로 보인다.
    fn switch(&self, x: f32, y: f32, icon: Icon, name: &str, note: &str, on: Option<bool>, f: impl Fn(&Panel, bool) + 'static) -> Result<()> {
        let (w, h) = (CELL * 2.0 + SPACE, CELL);
        let c = self.tile(x, y, w, h, h / 2.0)?;
        let lit = on == Some(true);
        let th = self.theme;
        let (plate, ink) = if lit { self.lit() } else { (th.text().alpha(0.18), th.text()) };
        self.paint(&c, 0.0, 0.0, w, h, |k| {
            let d = 40.0;
            let p = (h - d) / 2.0;
            k.fill_round(rect(p, p, d, d), d / 2.0, plate)?;
            k.svg(&icon.svg(ink), 24.0, (p + 9.0, p + 9.0), 22.0)?;
            let tx = p + d + 8.0;
            let tw = w - tx - 12.0;
            let (ns, bs) = (style(13.0, Weight::Semibold, th.text()), style(12.0, Weight::Regular, th.text2()));
            let nh = measure(name, ns, tw, false).1;
            if note.is_empty() {
                return k.text(name, ns, tx, (h - nh) / 2.0, tw, Align::Left, false);
            }
            let top = (h - nh - 1.0 - measure(note, bs, tw, false).1) / 2.0;
            k.text(name, ns, tx, top, tw, Align::Left, false)?;
            k.text(note, bs, tx, top + nh + 1.0, tw, Align::Left, false)
        })?;
        self.click(&c, (x, y), (0.0, 0.0, w, h), h / 2.0, move |p| f(p, !lit))
    }
    fn round(&self, x: f32, y: f32, icon: Icon, lit: bool, f: impl Fn(&Panel) + 'static) -> Result<()> {
        let c = self.tile(x, y, CELL, CELL, CELL / 2.0)?;
        let (plate, ink) = self.lit();
        let text = self.theme.text();
        self.paint(&c, 0.0, 0.0, CELL, CELL, |k| {
            if lit {
                k.fill_round(rect(0.0, 0.0, CELL, CELL), CELL / 2.0, plate)?;
            }
            k.svg(&icon.svg(if lit { ink } else { text }), 24.0, ((CELL - 30.0) / 2.0, (CELL - 30.0) / 2.0), 30.0)
        })?;
        self.click(&c, (x, y), (0.0, 0.0, CELL, CELL), CELL / 2.0, f)
    }
    /// 제목을 누르면 해당 설정이 열린다. `side`는 막대 오른쪽의 동그란 단추.
    fn slider(&self, x: f32, y: f32, name: &str, icons: (Icon, Icon), v: f32, set: impl Fn(&Panel, f32) + 'static, uri: &'static str, side: Option<Icon>) -> Result<()> {
        let (w, h) = (CONTROLS_W, CELL);
        let c = self.tile(x, y, w, h, 26.0)?;
        let th = self.theme;
        let (cy, tx, right) = (46.0, 40.0, if side.is_some() { 80.0 } else { 40.0 });
        let tw = w - tx - right;
        self.paint(&c, 0.0, 0.0, w, h, |k| {
            k.text(name, style(13.0, Weight::Semibold, th.text()), 18.0, 12.0, w - 60.0, Align::Left, false)?;
            k.svg(&icons.0.svg(th.text()), 24.0, (17.0, cy - 7.5), 15.0)?;
            k.svg(&icons.1.svg(th.text()), 24.0, (tx + tw + 8.0, cy - 9.5), 19.0)?;
            if let Some(i) = side {
                k.fill_round(rect(w - 42.0, cy - 13.0, 26.0, 26.0), 13.0, th.text().alpha(0.18))?;
                k.svg(&i.svg(th.text()), 24.0, (w - 37.0, cy - 8.0), 16.0)?;
            }
            Ok(())
        })?;
        let bar = gfx().container()?;
        bar.SetSize(Vector2 { x: tw, y: TRACK })?;
        bar.SetOffset(Vector3 { x: tx, y: cy - TRACK / 2.0, z: 0.0 })?;
        bar.SetClip(&gfx().clip_round(tw, TRACK, TRACK / 2.0)?)?;
        let fill = gfx().sprite(tw, TRACK)?;
        for (s, color) in [(&gfx().sprite(tw, TRACK)?, th.text().alpha(0.22)), (&fill, if th.dark { Rgba::hexa(0xFFFFFF, 0.92) } else { th.accent })] {
            s.SetBrush(&gfx().compositor.CreateColorBrushWithColor(color.ui())?)?;
            bar.Children()?.InsertAtTop(s)?;
        }
        c.Children()?.InsertAtTop(&bar)?;
        self.click(&c, (x, y), (10.0, 6.0, w - 20.0, 26.0), 10.0, move |_| leave(uri))?;
        if side.is_some() {
            self.click(&c, (x, y), (w - 42.0, cy - 13.0, 26.0, 26.0), 13.0, move |_| leave(uri))?;
        }
        let hit = Hit { rect: (x + tx - 10.0, y + cy - 14.0, tw + 20.0, 28.0), veil: None, act: Act::Slide { set: Rc::new(set), fill, w: tw } };
        hit.show(v)?;
        self.hits.borrow_mut().push(Rc::new(hit));
        Ok(())
    }

    /// 배치는 macOS 제어 센터의 네 칸 격자를 따르고, macOS에만 있는 기능은 Windows에서 같은 일을 하는 기능으로 잇는다.
    fn controls(&self, d: &Data) -> Result<()> {
        let (x, mut y) = (EDGE, GAP);
        let step = CELL + SPACE;
        let col = |i: usize| x + i as f32 * step;
        let on_off = |v: Option<bool>| match v {
            Some(true) => t("켬", "On"),
            Some(false) => t("끔", "Off"),
            None => t("장치 없음", "No Device"),
        };
        let st = shell::status();
        // 네트워크: Wi-Fi 장치가 없으면 유선 연결 상태를 보여 준다.
        let name = if d.network.is_empty() { t("연결 안 됨", "Not Connected").to_string() } else { d.network.clone() };
        if d.wifi.is_some() {
            let note = if d.wifi == Some(true) { name } else { on_off(d.wifi).into() };
            self.switch(x, y, if d.wifi == Some(true) { Icon::Wifi } else { Icon::WifiOff }, "Wi-Fi", &note, d.wifi, |p, on| p.send(Cmd::Wifi(on)))?;
        } else {
            let up = !d.network.is_empty();
            self.switch(x, y, if up { Icon::Ethernet } else { Icon::WifiOff }, t("네트워크", "Network"), &name, Some(up), |_, _| leave("ms-settings:network"))?;
        }
        self.media(col(2), y, d)?;
        y += step;

        let bt = d.bluetooth;
        self.round(x, y, Icon::Bluetooth, bt == Some(true), move |p| match bt {
            Some(on) => p.send(Cmd::Bluetooth(!on)),
            None => leave("ms-settings:bluetooth"),
        })?;
        self.round(col(1), y, Icon::Share, false, |_| leave("ms-settings:crossdevice"))?;
        y += step;

        let quiet = d.quiet;
        self.switch(x, y, Icon::Moon, t("집중 모드", "Focus"), if quiet == Some(true) { t("방해금지", "Do Not Disturb") } else { "" }, quiet, move |p, on| if quiet.is_some() { p.send(Cmd::Quiet(on)) } else { leave("ms-settings:notifications") })?;
        self.round(col(2), y, Icon::Stage, false, |_| {
            close(false);
            power::task_view();
        })?;
        self.round(col(3), y, Icon::Project, false, |_| leave("ms-settings-displays-topology:projection"))?;
        y += step;

        if let Some(v) = d.brightness {
            self.slider(x, y, t("디스플레이", "Display"), (Icon::Sun, Icon::Sun), v, |p, v| p.send(Cmd::Brightness(v)), "ms-settings:display", None)?;
            y += step;
        }
        if let Some(v) = st.volume {
            self.slider(x, y, t("사운드", "Sound"), (Icon::Speaker(1), Icon::Speaker(100)), v as f32 / 100.0, |_, v| shell::set_volume(v), "ms-settings:sound", Some(Icon::Output))?;
            y += step;
        }

        self.round(x, y, Icon::Palette, self.dark_mode, |p| {
            let to = if p.dark_mode { Appearance::Light } else { Appearance::Dark };
            state::set_appearance(to);
            shell::edit(|c| c.appearance = to);
        })?;
        for (i, icon, uri) in [(1, Icon::Calculator, "calculator:"), (2, Icon::Timer, "ms-clock:"), (3, Icon::Capture, "ms-screenclip:")] {
            self.round(col(i), y, icon, false, move |_| leave(uri))?;
        }
        y += step;
        // Windows에만 있는 기능(VPN, 핫스팟 등)으로 가는 길을 남겨 둔다.
        let (label, w) = (t("Windows 빠른 설정", "Windows Quick Settings"), 170.0);
        self.pill(x + (CONTROLS_W - w) / 2.0, y, w, label, |_| leave("ms-actioncenter:controlcenter/&showFooter=true"))
    }

    fn pill(&self, x: f32, y: f32, w: f32, text: &str, f: impl Fn(&Panel) + 'static) -> Result<()> {
        let h = 32.0;
        let c = self.tile(x, y, w, h, h / 2.0)?;
        let st = style(12.5, Weight::Medium, self.theme.text());
        let th = measure(text, st, w, false).1;
        self.paint(&c, 0.0, 0.0, w, h, |k| k.text(text, st, 8.0, (h - th) / 2.0, w - 16.0, Align::Center, false))?;
        self.click(&c, (x, y), (0.0, 0.0, w, h), h / 2.0, f)
    }

    fn media(&self, x: f32, y: f32, d: &Data) -> Result<()> {
        let s = CELL * 2.0 + SPACE;
        let c = self.tile(x, y, s, s, 34.0)?;
        let th = self.theme;
        let m = d.media.clone();
        let (title, artist) = m.as_ref().map_or((t("재생 중이 아님", "Not Playing").to_string(), String::new()), |m| (m.title.clone(), m.artist.clone()));
        let playing = m.as_ref().is_some_and(|m| m.playing);
        let ink = if m.is_some() { th.text() } else { th.text().alpha(0.28) };
        self.paint(&c, 0.0, 0.0, s, s, |k| {
            let r = rect(16.0, 16.0, 46.0, 46.0);
            match m.as_ref().and_then(|m| m.art.as_ref()) {
                Some(a) => {
                    let b = k.bitmap(a, ART, ART)?;
                    let geo = k.squircle(r)?.cast()?;
                    k.clipped(&geo, || {
                        k.draw_bitmap(&b, r);
                        Ok(())
                    })?;
                }
                None => {
                    k.fill_round(r, 12.0, th.text().alpha(0.14))?;
                    k.svg(&Icon::Music.svg(th.text2()), 24.0, (27.0, 27.0), 24.0)?;
                }
            }
            k.text(&title, style(13.0, Weight::Semibold, th.text()), 16.0, 70.0, s - 32.0, Align::Left, false)?;
            k.text(&artist, style(12.0, Weight::Regular, th.text2()), 16.0, 88.0, s - 32.0, Align::Left, false)?;
            for (i, icon) in [Icon::Previous, if playing { Icon::Pause } else { Icon::Play }, Icon::Next].into_iter().enumerate() {
                k.svg(&icon.svg(ink), 24.0, (s / 2.0 - 13.0 + (i as f32 - 1.0) * 43.0, 111.0), 26.0)?;
            }
            Ok(())
        })?;
        if m.is_some() {
            for (i, cmd) in [Cmd::Previous, Cmd::Toggle, Cmd::Next].into_iter().enumerate() {
                self.click(&c, (x, y), (s / 2.0 - 18.0 + (i as f32 - 1.0) * 43.0, 106.0, 36.0, 36.0), 18.0, move |p| p.send(cmd.clone()))?;
            }
        }
        Ok(())
    }

    // ── 알림 센터 ──

    fn notes(&self, d: &Data) -> Result<()> {
        let x = EDGE;
        let mut y = GAP - self.scroll.get();
        let th = self.theme;
        y = self.calendar(x, y)? + GAP;
        match &d.notes {
            _ if !d.ready => {}
            None => {
                self.pill(x, y, NOTES_W, t("알림 접근이 꺼져 있습니다. 설정 열기", "Notification access is off. Open Settings"), |_| leave("ms-settings:privacy-notifications"))?;
                y += 32.0;
            }
            Some(v) if v.is_empty() => {
                let c = self.tile(x, y, NOTES_W, 58.0, 20.0)?;
                self.paint(&c, 0.0, 0.0, NOTES_W, 58.0, |k| k.text(t("새로운 알림 없음", "No New Notifications"), style(13.0, Weight::Medium, th.text2()), 0.0, 20.0, NOTES_W, Align::Center, false))?;
                y += 58.0;
            }
            Some(v) => {
                for n in v.iter().take(40) {
                    y = self.note(x, y, n)? + GAP;
                }
                self.pill(x + NOTES_W - 104.0, y, 104.0, t("모두 지우기", "Clear All"), |p| {
                    p.scroll.set(0.0);
                    p.send(Cmd::Clear);
                })?;
                y += 32.0;
            }
        }
        self.overflow.set((y + self.scroll.get() + EDGE - self.size.1).max(0.0));
        Ok(())
    }

    fn note(&self, x: f32, y: f32, n: &Note) -> Result<f32> {
        let th = self.theme;
        let tx = 58.0;
        let tw = NOTES_W - tx - 16.0;
        let (ts, bs) = (style(13.0, Weight::Semibold, th.text()), style(12.5, Weight::Regular, th.text().alpha(0.78)));
        let line = measure("가", bs, 99.0, false).1;
        let body_h = if n.body.is_empty() { 0.0 } else { measure(&n.body, bs, tw, true).1.min(line * 4.0) };
        let h = (32.0 + 18.0 + body_h + 14.0).max(66.0);
        // 화면 밖 알림은 자리만 잡아 둔다. 스크롤하면 다시 그린다.
        if y + h < 0.0 || y > self.size.1 {
            return Ok(y + h);
        }
        let c = self.tile(x, y, NOTES_W, h, 20.0)?;
        let icon = if n.aumid.is_empty() { None } else { apps::icon(&format!(r"shell:AppsFolder\{}", n.aumid)) };
        self.paint(&c, 12.0, 14.0, 36.0, 36.0, |k| apps::draw_plate(k, icon.as_ref(), 36.0, &th))?;
        self.paint(&c, 0.0, 0.0, NOTES_W, h, |k| {
            k.text(&n.app, style(11.5, Weight::Medium, th.text2()), tx, 12.0, tw - 70.0, Align::Left, false)?;
            k.text(&ago(n.at), style(11.5, Weight::Regular, th.text2()), tx, 12.0, tw, Align::Right, false)?;
            k.text(&n.title, ts, tx, 29.0, tw, Align::Left, false)
        })?;
        if body_h > 0.0 {
            self.paint(&c, tx, 47.0, tw, body_h, |k| k.text(&n.body, bs, 0.0, 0.0, tw, Align::Left, true))?;
        }
        let (id, target) = (n.id, n.aumid.clone());
        self.click(&c, (x, y), (0.0, 0.0, NOTES_W, h), 20.0, move |p| {
            p.send(Cmd::Dismiss(id));
            if !target.is_empty() {
                leave(&format!(r"shell:AppsFolder\{target}"));
            }
        })?;
        // 닫기 단추는 카드보다 나중에 넣어 먼저 눌리게 한다.
        self.paint(&c, 2.0, 2.0, 20.0, 20.0, |k| {
            k.fill_round(rect(1.0, 1.0, 18.0, 18.0), 9.0, th.card())?;
            k.svg(&Icon::Close.svg(th.text2()), 24.0, (4.0, 4.0), 12.0)
        })?;
        self.click(&c, (x, y), (2.0, 2.0, 20.0, 20.0), 10.0, move |p| p.send(Cmd::Dismiss(id)))?;
        Ok(y + h)
    }

    fn calendar(&self, x: f32, y: f32) -> Result<f32> {
        let th = self.theme;
        let now = kst_now();
        let (year, month) = add_months(now.year, now.month, self.month.get());
        let (first, days) = month_shape(year, month);
        let rows = (first + days as usize).div_ceil(7);
        let (cell, row) = ((NOTES_W - 24.0) / 7.0, 30.0);
        let h = 86.0 + rows as f32 * row + 12.0;
        let c = self.tile(x, y, NOTES_W, h, 24.0)?;
        self.paint(&c, 0.0, 0.0, NOTES_W, h, |k| {
            k.text(&month_title(year, month), style(17.0, Weight::Bold, th.text()), 18.0, 16.0, 200.0, Align::Left, false)?;
            k.svg(&Icon::ChevronLeft.svg(th.text2()), 24.0, (NOTES_W - 78.0, 19.0), 18.0)?;
            k.svg(&Icon::ChevronRight.svg(th.text2()), 24.0, (NOTES_W - 40.0, 19.0), 18.0)?;
            let names = if korean() { ["일", "월", "화", "수", "목", "금", "토"] } else { ["S", "M", "T", "W", "T", "F", "S"] };
            for (i, n) in names.iter().enumerate() {
                k.text(n, style(11.5, Weight::Semibold, th.text2()), 12.0 + i as f32 * cell, 56.0, cell, Align::Center, false)?;
            }
            for d in 1..=days {
                let i = first + d as usize - 1;
                let (cx, cy) = (12.0 + (i % 7) as f32 * cell, 78.0 + (i / 7) as f32 * row);
                let today = (year, month, d) == (now.year, now.month, now.day);
                if today {
                    k.fill_round(rect(cx + cell / 2.0 - 13.0, cy, 26.0, 26.0), 13.0, th.accent)?;
                }
                let ink = if today { Rgba::hex(0xFFFFFF) } else if i.is_multiple_of(7) { if th.clear { th.text2() } else { Rgba::hex(0xE5484D) } } else { th.text() };
                let st = style(13.0, if today { Weight::Bold } else { Weight::Medium }, ink);
                let (_, dh) = measure("0", st, 99.0, false);
                k.text(&d.to_string(), st, cx, cy + (26.0 - dh) / 2.0, cell, Align::Center, false)?;
            }
            Ok(())
        })?;
        for (dx, step) in [(NOTES_W - 84.0, -1), (NOTES_W - 46.0, 1)] {
            self.click(&c, (x, y), (dx, 13.0, 30.0, 30.0), 9.0, move |p| {
                p.month.set(p.month.get() + step);
                p.draw().log("달력");
            })?;
        }
        Ok(y + h)
    }

    // ── 입력 ──

    fn at(&self, lp: LPARAM) -> ((f32, f32), Option<Rc<Hit>>) {
        let (px, py) = point(lp);
        let (x, y) = (px as f32 / self.monitor.scale, py as f32 / self.monitor.scale);
        let hit = self.hits.borrow().iter().rev().find(|h| x >= h.rect.0 && y >= h.rect.1 && x < h.rect.0 + h.rect.2 && y < h.rect.1 + h.rect.3).cloned();
        ((x, y), hit)
    }
    fn hover(&self, to: Option<Rc<Hit>>) {
        let old = self.over.replace(to.clone());
        if match (&old, &to) { (Some(a), Some(b)) => Rc::ptr_eq(a, b), (None, None) => true, _ => false } {
            return;
        }
        for (h, v) in [(old, 0.0), (to, 1.0)] {
            if let Some(v2) = h.as_ref().and_then(|h| h.veil.as_ref()) {
                let _ = motion::fade(v2, v, 110);
            }
        }
    }
    fn slide_to(&self, h: &Hit, x: f32) {
        if let Act::Slide { set, w, .. } = &h.act {
            let v = ((x - h.rect.0 - 10.0) / w).clamp(0.0, 1.0);
            h.show(v).log("슬라이더");
            set(self, v);
        }
    }
}

impl Hit {
    fn show(&self, v: f32) -> Result<()> {
        if let Act::Slide { fill, w, .. } = &self.act {
            // 막대 전체는 이미 둥글게 잘려 있으므로 채운 길이만 바꾼다.
            fill.SetSize(Vector2 { x: w * v.clamp(0.0, 1.0), y: TRACK })?;
        }
        Ok(())
    }
}

/// 다른 화면을 띄우기 전에 패널을 닫는다.
fn leave(target: &str) {
    close(true);
    apps::launch(target, "");
}

fn ago(at: i64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let m = (now - at).max(0) / 60;
    let k: Kst = kst(at);
    match (m, korean()) {
        (0, true) => "지금".into(),
        (0, false) => "now".into(),
        (1..60, true) => format!("{m}분 전"),
        (1..60, false) => format!("{m}m ago"),
        (60..1440, true) => format!("{}시간 전", m / 60),
        (60..1440, false) => format!("{}h ago", m / 60),
        (_, true) => format!("{}월 {}일", k.month, k.day),
        (_, false) => format!("{}/{}", k.month, k.day),
    }
}
fn add_months(year: i64, month: u32, by: i64) -> (i64, u32) {
    let n = year * 12 + month as i64 - 1 + by;
    (n.div_euclid(12), n.rem_euclid(12) as u32 + 1)
}
/// (1일의 요일, 그달의 날 수). 0 = 일요일
fn month_shape(year: i64, month: u32) -> (usize, u32) {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [31, 28 + leap as u32, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][month as usize - 1];
    // 사카모토 공식
    let y = if month < 3 { year - 1 } else { year };
    let t = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][month as usize - 1];
    ((y + y / 4 - y / 100 + y / 400 + t + 1).rem_euclid(7) as usize, days)
}
fn month_title(year: i64, month: u32) -> String {
    if korean() {
        return format!("{year}년 {month}월");
    }
    let n = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    format!("{} {year}", n[month as usize - 1])
}

impl Handler for Panel {
    fn message(&self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_MOUSEMOVE => {
                if !self.tracking.replace(true) {
                    let mut e = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    let _ = unsafe { TrackMouseEvent(&mut e) };
                }
                let ((x, _), hit) = self.at(lp);
                let drag = self.drag.borrow().clone();
                match drag {
                    Some(h) => self.slide_to(&h, x),
                    None => self.hover(hit),
                }
            }
            WM_MOUSELEAVE => {
                self.tracking.set(false);
                self.hover(None);
            }
            WM_LBUTTONDOWN => {
                let ((x, _), hit) = self.at(lp);
                match hit {
                    Some(h) if matches!(h.act, Act::Slide { .. }) => {
                        self.drag.replace(Some(h.clone()));
                        unsafe { SetCapture(hwnd) };
                        self.slide_to(&h, x);
                    }
                    Some(_) => {}
                    // 비어 있는 곳을 누르면 바깥을 누른 것과 같다.
                    None => dismiss(),
                }
            }
            WM_LBUTTONUP => {
                if self.drag.take().is_some() {
                    let _ = unsafe { ReleaseCapture() };
                } else if let Some(Act::Click(f)) = self.at(lp).1.as_deref().map(|h| &h.act) {
                    f.clone()(self);
                }
            }
            WM_CAPTURECHANGED => {
                self.drag.take();
            }
            WM_MOUSEWHEEL => {
                let dy = -((wp.0 >> 16) as i16 as f32) / 120.0 * 70.0;
                let to = (self.scroll.get() + dy).clamp(0.0, self.overflow.get());
                if to != self.scroll.replace(to) {
                    self.draw().log("스크롤");
                }
            }
            WM_KEYDOWN if VIRTUAL_KEY(wp.0 as u16) == VK_ESCAPE => dismiss(),
            WM_ACTIVATE if wp.0 & 0xFFFF == WA_INACTIVE as usize => {
                if current().is_some_and(|p| p.window.hwnd == hwnd) {
                    close(true);
                }
            }
            // 앞서 닫힌 창 때문에 앞자리를 빼앗겼으면 한 번 더 가져온다.
            WM_TIMER if wp.0 == T_FRONT => unsafe {
                let _ = KillTimer(Some(hwnd), T_FRONT);
                if GetForegroundWindow() != hwnd && current().is_some_and(|p| p.window.hwnd == hwnd) {
                    apps::front(hwnd);
                }
            },
            WM_TIMER if wp.0 == T_CLOSE => {
                let _ = unsafe { KillTimer(Some(hwnd), T_CLOSE) };
                CLOSING.take();
            }
            _ => return None,
        }
        Some(LRESULT(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 달력의_첫_요일과_날_수() {
        assert_eq!(month_shape(2026, 12), (2, 31)); // 2026-12-01 화요일
        assert_eq!(month_shape(2024, 2), (4, 29)); // 2024-02-01 목요일
        assert_eq!(month_shape(2027, 1), (5, 31)); // 2027-01-01 금요일
    }
    #[test]
    fn 달을_넘기면_해가_바뀐다() {
        assert_eq!(add_months(2026, 12, 1), (2027, 1));
        assert_eq!(add_months(2026, 1, -1), (2025, 12));
        assert_eq!(add_months(2026, 12, -24), (2024, 12));
    }
}
