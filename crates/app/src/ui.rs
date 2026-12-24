//! 설정·설치 화면용 창 틀과 위젯. 상태가 바뀔 때만 그리고, 움직임은 합성기가 맡는다.
use kit::gfx::{Canvas, Rgba, gfx, rect};
use kit::glass::{Glass, SHADOW};
use kit::icons::Icon;
use kit::text::{Align, Style, Weight, label, measure, style};
use kit::theme::{self, Theme};
use kit::window::{Handler, Spec, Window, point};
use kit::windows::UI::Composition::*;
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::Graphics::Direct2D::{D2D1_ELLIPSE, D2D1_ROUNDED_RECT};
use kit::windows::Win32::UI::Controls::WM_MOUSELEAVE;
use kit::windows::Win32::UI::Input::KeyboardAndMouse::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use kit::{LogErr, Vector2, Vector3, motion};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// 값이 바뀌었을 때 부른다. 켬/끔은 1/0, 선택은 번호, 슬라이더는 값 그대로.
pub type Action = Rc<dyn Fn(&Rc<Ui>, f32)>;
pub fn action(f: impl Fn(&Rc<Ui>, f32) + 'static) -> Action {
    Rc::new(f)
}

pub const TITLEBAR: f32 = 52.0;
pub const SIDEBAR: f32 = 214.0;
const ROW: f32 = 44.0;

fn v3(x: f32, y: f32) -> Vector3 {
    Vector3 { x, y, z: 0.0 }
}

#[derive(Clone, Copy, PartialEq)]
enum Light {
    Close,
    Minimize,
    Zoom,
}

enum Kind {
    Light(Light),
    Button { face: ContainerVisual, veil: SpriteVisual },
    Toggle { on: Cell<bool>, fill: SpriteVisual, knob: SpriteVisual },
    Slider { value: Cell<f32>, min: f32, max: f32, step: f32, fill: SpriteVisual, knob: SpriteVisual },
    /// 고른 칸으로 미끄러지는 표시가 있는 묶음. 구획 단추, 색 고르기, 그림 고르기에 함께 쓴다.
    Choice { index: Cell<usize>, cells: Vec<(f32, f32)>, pill: ContainerVisual },
}

struct Control {
    page: bool,
    rect: (f32, f32, f32, f32),
    kind: Kind,
    act: Option<Action>,
}

pub struct Ui {
    pub window: Window,
    pub theme: Theme,
    pub scale: f32,
    pub size: (f32, f32),
    glass: Glass,
    page: RefCell<ContainerVisual>,
    controls: RefCell<Vec<Rc<Control>>>,
    lights: SpriteVisual,
    lights_state: Cell<(bool, bool)>,
    ring: SpriteVisual,
    focus: Cell<Option<usize>>,
    active: RefCell<Option<Rc<Control>>>,
    over: RefCell<Option<Rc<Control>>>,
    tracking: Cell<bool>,
    /// 닫기 단추와 Alt+F4를 막아야 하는 동안(설치 중) true
    pub locked: Cell<bool>,
    pub on_message: RefCell<Option<Box<dyn Fn(&Rc<Ui>, u32, WPARAM, LPARAM) -> bool>>>,
    me: std::rc::Weak<Ui>,
}

impl Ui {
    pub fn new(class: &str, title: &str, w: f32, h: f32, theme: Theme, sidebar: bool) -> Result<Rc<Self>> {
        let mon = {
            let mut p = POINT::default();
            unsafe {
                let _ = GetCursorPos(&mut p);
                crate::monitor::Monitor::from(kit::windows::Win32::Graphics::Gdi::MonitorFromPoint(p, kit::windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTOPRIMARY))
            }
            .ok_or_else(Error::empty)?
        };
        let s = mon.scale;
        let (pw, ph) = (((w + SHADOW * 2.0) * s) as i32, ((h + SHADOW * 2.0) * s) as i32);
        let (x, y) = ((mon.work.left + mon.work.right - pw) / 2, (mon.work.top + mon.work.bottom - ph) / 2);
        let g = gfx();
        let glass = Glass::new(&theme.dense(), theme::WINDOW_RADIUS, s, true)?;
        glass.resize(w, h)?;
        glass.root.SetOffset(v3(SHADOW, SHADOW))?;
        // 사이드바는 유리 그대로 두고 내용 쪽만 불투명하게 덮어 글자가 또렷하게 보이도록 한다.
        let left = if sidebar { SIDEBAR } else { 0.0 };
        if sidebar {
            let side = g.round_rect(SIDEBAR, h, 0.0, theme.sidebar())?;
            glass.content.Children()?.InsertAtTop(&side)?;
        }
        let body = g.round_rect(w - left, h, 0.0, theme.window())?;
        body.SetOffset(v3(left, 0.0))?;
        glass.content.Children()?.InsertAtTop(&body)?;
        let page = g.container()?;
        glass.content.Children()?.InsertAtTop(&page)?;
        let lights = g.sprite(64.0, 24.0)?;
        lights.SetOffset(v3(14.0, 14.0))?;
        glass.content.Children()?.InsertAtTop(&lights)?;
        let ring = g.sprite(0.0, 0.0)?;
        glass.content.Children()?.InsertAtTop(&ring)?;

        let ui = Rc::new_cyclic(|me: &std::rc::Weak<Ui>| Ui {
            window: Window::new(
                Spec {
                    class,
                    title,
                    ex: WS_EX_APPWINDOW,
                    style: WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
                    rect: RECT { left: x, top: y, right: x + pw, bottom: y + ph },
                    parent: None,
                    visual: true,
                },
                me.clone(),
            )
            .expect("창"),
            theme,
            scale: s,
            size: (w, h),
            glass,
            page: RefCell::new(page),
            controls: RefCell::new(vec![]),
            lights,
            lights_state: Cell::new((true, true)),
            ring,
            focus: Cell::new(None),
            active: RefCell::new(None),
            over: RefCell::new(None),
            tracking: Cell::new(false),
            locked: Cell::new(false),
            on_message: RefCell::new(None),
            me: me.clone(),
        });
        ui.window.root.Children()?.InsertAtTop(&ui.glass.root)?;
        ui.paint_lights(false, true)?;
        for (i, l) in [Light::Close, Light::Minimize, Light::Zoom].into_iter().enumerate() {
            ui.push(Control { page: false, rect: (16.0 + i as f32 * 20.0, 16.0, 18.0, 20.0), kind: Kind::Light(l), act: None });
        }
        Ok(ui)
    }
    fn rc(&self) -> Option<Rc<Ui>> {
        self.me.upgrade()
    }

    pub fn open(&self) {
        let r = &self.glass.root;
        let _ = r.SetCenterPoint(v3(self.size.0 / 2.0, self.size.1 / 2.0));
        motion::appear(r, 0.96).log("창 등장");
        unsafe {
            // 앞으로 나올 권한이 없는 상태로 실행돼도 다른 창에 가려지지 않게 한다.
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
            let _ = SetWindowPos(self.window.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(self.window.hwnd, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
            let _ = SetForegroundWindow(self.window.hwnd);
        }
    }
    pub fn close(&self) {
        unsafe { PostQuitMessage(0) };
    }

    fn paint_lights(&self, hover: bool, active: bool) -> Result<()> {
        if self.lights_state.replace((hover, active)) == (hover, active) {
            return Ok(());
        }
        let t = self.theme;
        self.lights.SetBrush(&gfx().paint(64.0, 24.0, self.scale, |c| {
            for (i, col) in [theme::CLOSE, theme::MINIMIZE, theme::ZOOM].into_iter().enumerate() {
                let (cx, cy) = (12.0 + i as f32 * 20.0, 12.0);
                let off = !(active || hover) || i == 2 || (i == 0 && self.locked.get());
                let base = if off { if t.dark { Rgba::hex(0x55555A) } else { Rgba::hex(0xD3D3D8) } } else { col };
                let e = D2D1_ELLIPSE { point: Vector2 { x: cx, y: cy }, radiusX: 6.5, radiusY: 6.5 };
                let b = c.gradient((cx, 5.0), (cx, 19.0), &[(0.0, base.mix(Rgba::hex(0xFFFFFF), 0.28)), (0.5, base), (1.0, base.mix(Rgba::hex(0), 0.06))])?;
                unsafe {
                    c.dc.FillEllipse(&e, &b);
                    let edge = D2D1_ELLIPSE { radiusX: 6.2, radiusY: 6.2, ..e };
                    c.dc.DrawEllipse(&edge, &c.brush(Rgba::hexa(0, 0.13))?, 0.6, None);
                }
                if hover && !off {
                    let d = if i == 0 { "M9 9l6 6M15 9l-6 6" } else { "M8 12h8" };
                    let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{d}" stroke="#000000" stroke-opacity="0.58" stroke-width="2.2" stroke-linecap="round"/></svg>"##);
                    c.svg(&svg, 24.0, (cx - 6.5, cy - 6.5), 13.0)?;
                }
            }
            Ok(())
        })?)
    }

    fn push(&self, c: Control) {
        self.controls.borrow_mut().push(Rc::new(c));
    }
    fn layer(&self, page: bool) -> Result<VisualCollection> {
        if page { self.page.borrow().Children() } else { self.glass.content.Children() }
    }

    /// 페이지 내용을 비우고 새로 채운다. `slide`가 참이면 살짝 떠오르며 나타난다.
    pub fn replace_page(&self, slide: bool) -> Result<()> {
        self.controls.borrow_mut().retain(|c| !c.page);
        self.set_focus(None);
        self.over.replace(None);
        self.active.replace(None);
        let new = gfx().container()?;
        let old = self.page.replace(new.clone());
        self.glass.content.Children()?.InsertAbove(&new, &old)?;
        self.glass.content.Children()?.Remove(&old)?;
        if slide && !motion::reduced() {
            new.SetOpacity(0.0)?;
            new.SetOffset(v3(0.0, 10.0))?;
            motion::fade(&new, 1.0, 200)?;
            motion::offset(&new, 0.0, 0.0, motion::Spring::Snappy)?;
        }
        Ok(())
    }

    // ── 그리기 조각 ──

    pub fn text(&self, s: &str, st: Style, x: f32, y: f32, w: f32, align: Align, wrap: bool) -> Result<f32> {
        let (v, _, h) = label(s, st, Some(w), align, wrap, self.scale)?;
        v.SetOffset(v3(x, y))?;
        self.layer(true)?.InsertAtTop(&v)?;
        Ok(h)
    }
    pub fn paint(&self, x: f32, y: f32, w: f32, h: f32, f: impl FnOnce(&Canvas) -> Result<()>) -> Result<SpriteVisual> {
        let v = gfx().sprite(w, h)?;
        v.SetBrush(&gfx().paint(w, h, self.scale, f)?)?;
        v.SetOffset(v3(x, y))?;
        self.layer(true)?.InsertAtTop(&v)?;
        Ok(v)
    }
    /// 페이지가 바뀌어도 남는 그림을 페이지 아래에 깐다.
    pub fn backdrop(&self, x: f32, y: f32, w: f32, h: f32, f: impl FnOnce(&Canvas) -> Result<()>) -> Result<()> {
        let v = gfx().sprite(w, h)?;
        v.SetBrush(&gfx().paint(w, h, self.scale, f)?)?;
        v.SetOffset(v3(x, y))?;
        self.glass.content.Children()?.InsertBelow(&v, &*self.page.borrow())
    }
    /// 내용이 바뀌는 한 줄 글. 돌려준 함수로 문구를 바꾼다.
    pub fn live_text(&self, st: Style, x: f32, y: f32, w: f32, align: Align) -> Result<impl Fn(&str) + 'static> {
        let h = measure("가", st, w, false).1;
        let v = gfx().sprite(w, h)?;
        v.SetOffset(v3(x, y))?;
        self.layer(true)?.InsertAtTop(&v)?;
        let scale = self.scale;
        Ok(move |s: &str| {
            gfx().paint(w, h, scale, |c| c.text(s, st, 0.0, 0.0, w, align, false)).and_then(|b| v.SetBrush(&b)).log("문구");
        })
    }
    /// 다시 만든 창을 이전 창 자리에 바로 띄운다.
    pub fn take_place(&self, old: &Ui) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetWindowRect(old.window.hwnd, &mut r);
            let _ = SetWindowPos(self.window.hwnd, None, r.left, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_SHOWWINDOW);
            let _ = SetForegroundWindow(self.window.hwnd);
        }
    }
    pub fn card(&self, x: f32, y: f32, w: f32, h: f32) -> Result<()> {
        let t = self.theme;
        self.paint(x, y, w, h, |c| {
            c.fill_round(rect(0.0, 0.0, w, h), 12.0, t.card())?;
            let r = D2D1_ROUNDED_RECT { rect: rect(0.5, 0.5, w - 1.0, h - 1.0), radiusX: 11.5, radiusY: 11.5 };
            unsafe { c.dc.DrawRoundedRectangle(&r, &c.brush(t.separator())?, 1.0, None) };
            Ok(())
        })?;
        Ok(())
    }

    // ── 위젯 ──

    pub fn button(&self, s: &str, x: f32, y: f32, w: f32, h: f32, primary: bool, act: Action) -> Result<()> {
        let t = self.theme;
        let face = gfx().container()?;
        face.SetSize(Vector2 { x: w, y: h })?;
        face.SetOffset(v3(x, y))?;
        face.SetCenterPoint(v3(w / 2.0, h / 2.0))?;
        let fg = if primary { Rgba::hex(0xFFFFFF) } else { t.text() };
        let bg = if primary { t.accent } else { t.fill() };
        let st = style(if h > 34.0 { 14.0 } else { 13.0 }, Weight::Medium, fg);
        let skin = gfx().sprite(w, h)?;
        skin.SetBrush(&gfx().paint(w, h, self.scale, |c| {
            c.fill_round(rect(0.0, 0.0, w, h), h / 2.0, bg)?;
            if primary {
                let g = c.gradient((0.0, 0.0), (0.0, h), &[(0.0, Rgba::hexa(0xFFFFFF, 0.22)), (0.6, Rgba::hexa(0xFFFFFF, 0.0))])?;
                unsafe { c.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(0.0, 0.0, w, h), radiusX: h / 2.0, radiusY: h / 2.0 }, &g) };
            }
            c.text(s, st, 0.0, (h - measure(s, st, w, false).1) / 2.0, w, Align::Center, false)
        })?)?;
        let veil = gfx().round_rect(w, h, h / 2.0, if t.dark || primary { Rgba::hex(0xFFFFFF) } else { Rgba::hex(0) })?;
        veil.SetOpacity(0.0)?;
        face.Children()?.InsertAtTop(&skin)?;
        face.Children()?.InsertAtTop(&veil)?;
        self.layer(true)?.InsertAtTop(&face)?;
        self.push(Control { page: true, rect: (x, y, w, h), kind: Kind::Button { face, veil }, act: Some(act) });
        Ok(())
    }

    /// 오른쪽 끝이 `right`에 오도록 놓는다.
    pub fn toggle(&self, right: f32, cy: f32, on: bool, act: Action) -> Result<()> {
        let (w, h) = (42.0, 22.0);
        let (x, y) = (right - w, cy - h / 2.0);
        let t = self.theme;
        let g = gfx();
        let root = g.container()?;
        root.SetOffset(v3(x, y))?;
        let off = g.round_rect(w, h, h / 2.0, if t.dark { Rgba::hexa(0xFFFFFF, 0.18) } else { Rgba::hexa(0, 0.14) })?;
        let fill = g.round_rect(w, h, h / 2.0, t.accent)?;
        fill.SetOpacity(on as u8 as f32)?;
        let knob = self.knob(25.0, 18.0)?;
        knob.SetOffset(v3(if on { w - 27.0 } else { 2.0 }, 2.0))?;
        for v in [&off, &fill, &knob] {
            root.Children()?.InsertAtTop(v)?;
        }
        self.layer(true)?.InsertAtTop(&root)?;
        self.push(Control { page: true, rect: (x, y, w, h), kind: Kind::Toggle { on: Cell::new(on), fill, knob }, act: Some(act) });
        Ok(())
    }
    fn knob(&self, w: f32, h: f32) -> Result<SpriteVisual> {
        let k = gfx().sprite(w, h)?;
        k.SetBrush(&gfx().paint(w, h, self.scale, |c| {
            // 흰 카드 위에서도 손잡이가 보이도록 가장자리를 두 겹으로 눌러 준다.
            c.fill_round(rect(0.0, 0.0, w, h), h / 2.0, Rgba::hexa(0, 0.10))?;
            c.fill_round(rect(0.4, 0.7, w - 0.8, h - 1.0), h / 2.0 - 0.4, Rgba::hexa(0, 0.14))?;
            c.fill_round(rect(0.8, 0.6, w - 1.6, h - 1.8), h / 2.0 - 0.9, Rgba::hex(0xFFFFFF))
        })?)?;
        Ok(k)
    }

    pub fn slider(&self, x: f32, cy: f32, w: f32, value: f32, (min, max, step): (f32, f32, f32), act: Action) -> Result<()> {
        let t = self.theme;
        let g = gfx();
        let root = g.container()?;
        root.SetOffset(v3(x, cy - 9.0))?;
        let track = g.round_rect(w, 4.0, 2.0, if t.dark { Rgba::hexa(0xFFFFFF, 0.18) } else { Rgba::hexa(0, 0.12) })?;
        track.SetOffset(v3(0.0, 7.0))?;
        let fill = g.round_rect(0.0, 4.0, 0.0, t.accent)?;
        fill.SetOffset(v3(0.0, 7.0))?;
        let knob = self.knob(24.0, 18.0)?;
        for v in [&track, &fill, &knob] {
            root.Children()?.InsertAtTop(v)?;
        }
        self.layer(true)?.InsertAtTop(&root)?;
        let c = Control { page: true, rect: (x, cy - 11.0, w, 22.0), kind: Kind::Slider { value: Cell::new(value), min, max, step, fill, knob }, act: Some(act) };
        c.slide_to(value)?;
        self.push(c);
        Ok(())
    }

    fn choice(&self, page: bool, r: (f32, f32, f32, f32), index: usize, cells: Vec<(f32, f32)>, pill: ContainerVisual, act: Action) -> Result<()> {
        pill.SetOffset(v3(r.0 + cells[index].0, r.1 + cells[index].1))?;
        self.push(Control { page, rect: r, kind: Kind::Choice { index: Cell::new(index), cells, pill }, act: Some(act) });
        Ok(())
    }

    /// 구획 단추. 오른쪽 끝이 `right`에 오도록 놓고 전체 폭을 돌려준다.
    pub fn segmented(&self, right: f32, cy: f32, items: &[&str], index: usize, act: Action) -> Result<f32> {
        let t = self.theme;
        let st = style(12.5, Weight::Medium, t.text());
        let cw = (items.iter().map(|s| measure(s, st, 300.0, false).0).fold(0.0, f32::max) + 26.0).ceil();
        let (w, h) = (cw * items.len() as f32 + 4.0, 26.0);
        let (x, y) = (right - w, cy - h / 2.0);
        self.paint(x, y, w, h, |c| c.fill_round(rect(0.0, 0.0, w, h), h / 2.0, t.fill()))?;
        let pill = gfx().container()?;
        let face = gfx().sprite(cw, h - 4.0)?;
        face.SetBrush(&gfx().paint(cw, h - 4.0, self.scale, |c| {
            c.fill_round(rect(0.0, 0.6, cw, h - 4.6), 11.0, Rgba::hexa(0, 0.10))?;
            c.fill_round(rect(0.3, 0.2, cw - 0.6, h - 5.0), 10.6, if t.dark { Rgba::hex(0x636368) } else { Rgba::hex(0xFFFFFF) })
        })?)?;
        pill.Children()?.InsertAtTop(&face)?;
        self.layer(true)?.InsertAtTop(&pill)?;
        self.paint(x, y, w, h, |c| {
            for (i, s) in items.iter().enumerate() {
                c.text(s, st, 2.0 + cw * i as f32, (h - measure(s, st, cw, false).1) / 2.0, cw, Align::Center, false)?;
            }
            Ok(())
        })?;
        self.choice(true, (x, y, w, h), index, (0..items.len()).map(|i| (2.0 + cw * i as f32, 2.0)).collect(), pill, act)?;
        Ok(w)
    }

    pub fn swatches(&self, right: f32, cy: f32, colors: &[Rgba], index: usize, act: Action) -> Result<()> {
        let (d, w) = (26.0, 26.0 * colors.len() as f32);
        let (x, y) = (right - w, cy - d / 2.0);
        let dot = |c: &Canvas, cx: f32, r: f32, col: Rgba| -> Result<()> {
            let e = D2D1_ELLIPSE { point: Vector2 { x: cx, y: d / 2.0 }, radiusX: r, radiusY: r };
            unsafe { c.dc.FillEllipse(&e, &c.brush(col)?) };
            Ok(())
        };
        self.paint(x, y, w, d, |c| colors.iter().enumerate().try_for_each(|(i, col)| dot(c, d * (i as f32 + 0.5), 8.5, *col)))?;
        let pill = gfx().container()?;
        let mark = gfx().sprite(d, d)?;
        mark.SetBrush(&gfx().paint(d, d, self.scale, |c| dot(c, d / 2.0, 3.2, Rgba::hex(0xFFFFFF)))?)?;
        pill.Children()?.InsertAtTop(&mark)?;
        self.layer(true)?.InsertAtTop(&pill)?;
        self.choice(true, (x, y, w, d), index, (0..colors.len()).map(|i| (d * i as f32, 0.0)).collect(), pill, act)
    }

    /// 그림 고르기. `paint(번호, 캔버스, 너비, 높이)`가 각 칸을 그린다.
    pub fn gallery(&self, x: f32, y: f32, cell: (f32, f32), gap: f32, names: &[&str], index: usize, paint: impl Fn(usize, &Canvas, f32, f32) -> Result<()>, act: Action) -> Result<()> {
        let t = self.theme;
        let (cw, ch) = cell;
        for (i, name) in names.iter().enumerate() {
            let cx = x + (cw + gap) * i as f32;
            self.paint(cx, y, cw, ch, |c| {
                let r = D2D1_ROUNDED_RECT { rect: rect(0.0, 0.0, cw, ch), radiusX: 9.0, radiusY: 9.0 };
                let geo = unsafe { c.d2d.CreateRoundedRectangleGeometry(&r)? }.cast()?;
                c.clipped(&geo, || paint(i, c, cw, ch))
            })?;
            self.text(name, style(12.0, Weight::Regular, t.text2()), cx - 4.0, y + ch + 7.0, cw + 8.0, Align::Center, false)?;
        }
        let pill = gfx().container()?;
        let (pw, ph) = (cw + 8.0, ch + 8.0);
        let ring = gfx().sprite(pw, ph)?;
        ring.SetBrush(&gfx().paint(pw, ph, self.scale, |c| {
            let r = D2D1_ROUNDED_RECT { rect: rect(1.5, 1.5, pw - 3.0, ph - 3.0), radiusX: 11.5, radiusY: 11.5 };
            unsafe { c.dc.DrawRoundedRectangle(&r, &c.brush(t.accent)?, 3.0, None) };
            Ok(())
        })?)?;
        pill.Children()?.InsertAtTop(&ring)?;
        self.layer(true)?.InsertAtTop(&pill)?;
        let cells = (0..names.len()).map(|i| ((cw + gap) * i as f32, 0.0)).collect();
        self.choice(true, (x - 4.0, y - 4.0, (cw + gap) * names.len() as f32, ph), index, cells, pill, act)
    }

    pub fn sidebar(&self, items: &[(Icon, Rgba, &str)], index: usize, act: Action) -> Result<()> {
        let t = self.theme;
        let (x, y, w, h) = (10.0, TITLEBAR + 6.0, SIDEBAR - 20.0, 32.0);
        let pill = gfx().container()?;
        pill.Children()?.InsertAtTop(&gfx().round_rect(w, h, 8.0, if t.dark { Rgba::hexa(0xFFFFFF, 0.13) } else { Rgba::hexa(0, 0.08) })?)?;
        self.glass.content.Children()?.InsertAtTop(&pill)?;
        for (i, (icon, color, name)) in items.iter().enumerate() {
            let v = gfx().sprite(w, h)?;
            v.SetBrush(&gfx().paint(w, h, self.scale, |c| {
                let geo = c.squircle(rect(8.0, 5.0, 22.0, 22.0))?.cast()?;
                let b = c.gradient((0.0, 5.0), (0.0, 27.0), &[(0.0, color.mix(Rgba::hex(0xFFFFFF), 0.24)), (1.0, *color)])?;
                unsafe { c.dc.FillGeometry(&geo, &b, None) };
                crate::apps::rim(c, &geo, 24.0)?;
                c.svg(&icon.svg(Rgba::hex(0xFFFFFF)), 24.0, (11.5, 8.5), 15.0)?;
                let st = style(13.0, Weight::Medium, t.text());
                c.text(name, st, 39.0, (h - measure(name, st, w, false).1) / 2.0, w - 44.0, Align::Left, false)
            })?)?;
            v.SetOffset(v3(x, y + i as f32 * h))?;
            self.glass.content.Children()?.InsertAtTop(&v)?;
        }
        let cells = (0..items.len()).map(|i| (0.0, i as f32 * h)).collect();
        self.choice(false, (x, y, w, h * items.len() as f32), index, cells, pill, act)
    }

    /// 진행 막대. 돌려준 함수로 0~1 값을 채운다.
    pub fn progress(&self, x: f32, y: f32, w: f32) -> Result<impl Fn(f32) + 'static> {
        let t = self.theme;
        let g = gfx();
        let root = g.container()?;
        root.SetOffset(v3(x, y))?;
        root.SetSize(Vector2 { x: w, y: 6.0 })?;
        root.SetClip(&g.clip_round(w, 6.0, 3.0)?)?;
        let track = g.round_rect(w, 6.0, 0.0, t.fill())?;
        let fill = g.round_rect(0.0, 6.0, 0.0, t.accent)?;
        root.Children()?.InsertAtTop(&track)?;
        root.Children()?.InsertAtTop(&fill)?;
        self.layer(true)?.InsertAtTop(&root)?;
        Ok(move |v: f32| {
            motion::size(&fill, w * v.clamp(0.0, 1.0), 6.0, 420).log("진행 막대");
        })
    }

    // ── 입력 ──

    fn hit(&self, x: f32, y: f32) -> Option<Rc<Control>> {
        self.controls.borrow().iter().rev().find(|c| x >= c.rect.0 && y >= c.rect.1 && x < c.rect.0 + c.rect.2 && y < c.rect.1 + c.rect.3).cloned()
    }
    fn hover(&self, to: Option<Rc<Control>>) -> Result<()> {
        let light = to.as_ref().is_some_and(|c| matches!(c.kind, Kind::Light(_)));
        self.paint_lights(light, self.lights_state.get().1)?;
        let old = self.over.replace(to.clone());
        if old.as_ref().map(Rc::as_ptr) == to.as_ref().map(Rc::as_ptr) {
            return Ok(());
        }
        for (c, v) in [(old, 0.0), (to, 0.09)] {
            if let Some(Kind::Button { veil, .. }) = c.as_ref().map(|c| &c.kind) {
                motion::fade(veil, v, 120)?;
            }
        }
        Ok(())
    }

    fn down(&self, x: f32, y: f32) -> Result<()> {
        self.set_focus(None);
        let Some(c) = self.hit(x, y) else {
            if y < TITLEBAR && x > 0.0 && y > 0.0 && x < self.size.0 {
                unsafe {
                    let _ = ReleaseCapture();
                    SendMessageW(self.window.hwnd, WM_NCLBUTTONDOWN, Some(WPARAM(HTCAPTION as usize)), Some(LPARAM(0)));
                }
            }
            return Ok(());
        };
        unsafe { SetCapture(self.window.hwnd) };
        match &c.kind {
            Kind::Button { face, .. } => motion::scale(face, 0.965, motion::Spring::Snappy)?,
            Kind::Light(_) => {
                let _ = self.lights.SetCenterPoint(v3(c.rect.0 - 14.0 + 10.0, 12.0));
                motion::scale(&self.lights, 1.12, motion::Spring::Bouncy)?;
            }
            Kind::Slider { .. } => c.drag(x)?,
            _ => {}
        }
        self.active.replace(Some(c));
        Ok(())
    }
    fn up(&self, x: f32, y: f32) -> Result<()> {
        let Some(c) = self.active.take() else { return Ok(()) };
        unsafe {
            let _ = ReleaseCapture();
        }
        let inside = self.hit(x, y).is_some_and(|h| Rc::ptr_eq(&h, &c));
        match &c.kind {
            Kind::Button { face, .. } => {
                motion::scale(face, 1.0, motion::Spring::Bouncy)?;
                if inside {
                    self.fire(&c, 1.0);
                }
            }
            Kind::Light(l) => {
                motion::scale(&self.lights, 1.0, motion::Spring::Bouncy)?;
                if inside {
                    unsafe {
                        let _ = match l {
                            Light::Close => PostMessageW(Some(self.window.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)),
                            Light::Minimize => {
                                let _ = ShowWindowAsync(self.window.hwnd, SW_MINIMIZE);
                                Ok(())
                            }
                            Light::Zoom => Ok(()),
                        };
                    }
                }
            }
            Kind::Toggle { .. } if inside => self.activate(&c)?,
            // 끄는 동안에는 손잡이만 움직이고, 놓았을 때 한 번만 저장한다.
            Kind::Slider { value, .. } => self.fire(&c, value.get()),
            Kind::Choice { cells, .. } if inside => {
                let (px, py) = (x - c.rect.0, y - c.rect.1);
                let row = cells.len() > 1 && cells[0].1 != cells[1].1;
                let i = cells.iter().rposition(|k| if row { py >= k.1 } else { px >= k.0 }).unwrap_or(0);
                self.choose(&c, i)?;
            }
            _ => {}
        }
        Ok(())
    }
    fn fire(&self, c: &Control, v: f32) {
        if let (Some(a), Some(me)) = (c.act.clone(), self.rc()) {
            a(&me, v);
        }
    }
    fn choose(&self, c: &Control, i: usize) -> Result<()> {
        if let Kind::Choice { index, cells, pill } = &c.kind
            && index.replace(i) != i {
                motion::offset(pill, c.rect.0 + cells[i].0, c.rect.1 + cells[i].1, motion::Spring::Snappy)?;
                self.fire(c, i as f32);
            }
        Ok(())
    }
    fn activate(&self, c: &Control) -> Result<()> {
        match &c.kind {
            Kind::Toggle { on, fill, knob } => {
                let v = !on.get();
                on.set(v);
                motion::fade(fill, v as u8 as f32, 180)?;
                motion::offset(knob, if v { c.rect.2 - 27.0 } else { 2.0 }, 2.0, motion::Spring::Bouncy)?;
                self.fire(c, v as u8 as f32);
            }
            Kind::Button { .. } => self.fire(c, 1.0),
            _ => {}
        }
        Ok(())
    }

    fn set_focus(&self, i: Option<usize>) {
        self.focus.set(i);
        let r = i.and_then(|i| self.controls.borrow().get(i).map(|c| c.rect));
        let draw = || -> Result<()> {
            let Some((x, y, w, h)) = r else { return self.ring.SetSize(Vector2::default()) };
            let (w, h) = (w + 8.0, h + 8.0);
            let col = self.theme.accent.alpha(0.6);
            self.ring.SetBrush(&gfx().paint(w, h, self.scale, |c| {
                let k = (h / 2.0).min(14.0);
                unsafe { c.dc.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: rect(1.5, 1.5, w - 3.0, h - 3.0), radiusX: k, radiusY: k }, &c.brush(col)?, 3.0, None) };
                Ok(())
            })?)?;
            self.ring.SetSize(Vector2 { x: w, y: h })?;
            self.ring.SetOffset(v3(x - 4.0, y - 4.0))
        };
        draw().log("초점 표시");
    }
    fn key(&self, k: VIRTUAL_KEY) -> Result<bool> {
        let n = self.controls.borrow().len();
        let step = |d: isize| {
            let mut i = self.focus.get().map(|i| i as isize).unwrap_or(if d > 0 { 2 } else { n as isize });
            loop {
                i = (i + d).rem_euclid(n.max(1) as isize);
                // 신호등 단추는 키보드 순서에서 뺀다. Alt+F4로 닫을 수 있다.
                if n <= 3 || i >= 3 {
                    break Some(i as usize);
                }
            }
        };
        if k == VK_TAB {
            let back = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
            self.set_focus(step(if back { -1 } else { 1 }));
            return Ok(true);
        }
        let Some(c) = self.focus.get().and_then(|i| self.controls.borrow().get(i).cloned()) else { return Ok(false) };
        let dir = match k {
            VK_LEFT | VK_UP => -1.0,
            VK_RIGHT | VK_DOWN => 1.0,
            VK_SPACE | VK_RETURN => {
                self.activate(&c)?;
                return Ok(true);
            }
            _ => return Ok(false),
        };
        match &c.kind {
            Kind::Slider { value, min, max, step, .. } => {
                let v = (value.get() + dir * step.max((max - min) / 20.0)).clamp(*min, *max);
                c.slide_to(v)?;
                self.fire(&c, v);
            }
            Kind::Choice { index, cells, .. } => {
                let i = (index.get() as f32 + dir).clamp(0.0, cells.len() as f32 - 1.0) as usize;
                self.choose(&c, i)?;
            }
            _ => {}
        }
        Ok(true)
    }
}

impl Control {
    fn slide_to(&self, v: f32) -> Result<()> {
        if let Kind::Slider { value, min, max, fill, knob, .. } = &self.kind {
            value.set(v);
            let x = (v - min) / (max - min) * (self.rect.2 - 24.0);
            knob.SetOffset(v3(x, 0.0))?;
            fill.SetSize(Vector2 { x: x + 12.0, y: 4.0 })?;
        }
        Ok(())
    }
    fn drag(&self, x: f32) -> Result<()> {
        if let Kind::Slider { min, max, step, .. } = &self.kind {
            let t = ((x - self.rect.0 - 12.0) / (self.rect.2 - 24.0)).clamp(0.0, 1.0);
            let v = min + t * (max - min);
            return self.slide_to(if *step > 0.0 { (v / step).round() * step } else { v });
        }
        Ok(())
    }
}

impl Handler for Ui {
    fn message(&self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        let xy = || {
            let (x, y) = point(lp);
            (x as f32 / self.scale - SHADOW, y as f32 / self.scale - SHADOW)
        };
        let r = match msg {
            WM_MOUSEMOVE => {
                if !self.tracking.replace(true) {
                    let mut e = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    let _ = unsafe { TrackMouseEvent(&mut e) };
                }
                let (x, y) = xy();
                let active = self.active.borrow().clone();
                match active {
                    Some(c) => c.drag(x),
                    None => self.hover(self.hit(x, y)),
                }
            }
            WM_MOUSELEAVE => {
                self.tracking.set(false);
                self.hover(None)
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let (x, y) = xy();
                self.down(x, y)
            }
            WM_LBUTTONUP => {
                let (x, y) = xy();
                self.up(x, y)
            }
            WM_KEYDOWN => match self.key(VIRTUAL_KEY(wp.0 as u16)) {
                Ok(true) => Ok(()),
                Ok(false) => return None,
                Err(e) => Err(e),
            },
            WM_ACTIVATE => self.paint_lights(self.lights_state.get().0, wp.0 & 0xFFFF != 0),
            WM_CLOSE => {
                if !self.locked.get() {
                    self.close();
                }
                Ok(())
            }
            _ => {
                let me = self.rc()?;
                let f = self.on_message.borrow();
                return f.as_ref().is_some_and(|f| f(&me, msg, wp, lp)).then_some(LRESULT(0));
            }
        };
        r.log("화면 입력");
        Some(LRESULT(0))
    }
}

// ── 설정 줄 묶음 ──

pub enum Tail {
    Toggle(bool, Action),
    Slider { value: f32, range: (f32, f32, f32), ends: (&'static str, &'static str), act: Action },
    Segments(Vec<&'static str>, usize, Action),
    Swatches(Vec<Rgba>, usize, Action),
    Button(String, Action),
    Value(String),
}
pub struct Row {
    pub title: String,
    pub note: Option<String>,
    pub tail: Tail,
}
pub fn row(title: &str, tail: Tail) -> Row {
    Row { title: title.into(), note: None, tail }
}
impl Row {
    pub fn note(mut self, s: &str) -> Self {
        self.note = Some(s.into());
        self
    }
    fn tail_width(&self) -> f32 {
        let st = |s: &str| measure(s, style(13.0, Weight::Medium, Rgba::hex(0)), 400.0, false).0;
        match &self.tail {
            Tail::Toggle(..) => 42.0,
            Tail::Slider { .. } => 270.0,
            Tail::Segments(v, ..) => v.iter().map(|s| st(s)).fold(0.0, f32::max).max(1.0) * v.len() as f32 + 28.0 * v.len() as f32,
            Tail::Swatches(v, ..) => 26.0 * v.len() as f32,
            Tail::Button(s, _) => st(s) + 32.0,
            Tail::Value(s) => st(s) + 4.0,
        }
    }
}

/// 위에서 아래로 쌓는 설정 페이지.
pub struct Page<'a> {
    pub ui: &'a Ui,
    pub x: f32,
    pub w: f32,
    pub y: f32,
}
impl<'a> Page<'a> {
    pub fn new(ui: &'a Ui, title: &str) -> Result<Self> {
        ui.text(title, style(15.0, Weight::Bold, ui.theme.text()), SIDEBAR + 24.0, 17.0, 360.0, Align::Left, false)?;
        Ok(Self { ui, x: SIDEBAR + 22.0, w: ui.size.0 - SIDEBAR - 44.0, y: TITLEBAR + 8.0 })
    }
    pub fn heading(&mut self, s: &str) -> Result<()> {
        let h = self.ui.text(s, style(12.5, Weight::Semibold, self.ui.theme.text2()), self.x + 12.0, self.y + 2.0, self.w, Align::Left, false)?;
        self.y += h + 9.0;
        Ok(())
    }
    pub fn note(&mut self, s: &str) -> Result<()> {
        let h = self.ui.text(s, style(12.0, Weight::Regular, self.ui.theme.text2()), self.x + 12.0, self.y - 6.0, self.w - 24.0, Align::Left, true)?;
        self.y += h + 6.0;
        Ok(())
    }
    pub fn group(&mut self, rows: Vec<Row>) -> Result<()> {
        let t = self.ui.theme;
        let note_style = style(11.5, Weight::Regular, t.text2());
        let sized: Vec<(Row, f32, f32)> = rows
            .into_iter()
            .map(|r| {
                let text_w = self.w - 44.0 - r.tail_width();
                let h = r.note.as_ref().map_or(ROW, |n| ROW + measure(n, note_style, text_w, true).1 + 1.0);
                (r, text_w, h)
            })
            .collect();
        let total: f32 = sized.iter().map(|r| r.2).sum();
        self.ui.card(self.x, self.y, self.w, total)?;
        let right = self.x + self.w - 14.0;
        let mut y = self.y;
        for (i, (r, text_w, h)) in sized.into_iter().enumerate() {
            if i > 0 {
                self.ui.paint(self.x + 14.0, y, self.w - 28.0, 1.0, |c| c.fill_round(rect(0.0, 0.0, 2000.0, 1.0), 0.0, t.separator()))?;
            }
            let st = style(13.0, Weight::Medium, t.text());
            let th = measure(&r.title, st, text_w, false).1;
            self.ui.text(&r.title, st, self.x + 14.0, y + (ROW - th) / 2.0, text_w, Align::Left, false)?;
            if let Some(n) = &r.note {
                self.ui.text(n, note_style, self.x + 14.0, y + (ROW + th) / 2.0 + 1.0, text_w, Align::Left, true)?;
            }
            let cy = y + h / 2.0;
            match r.tail {
                Tail::Toggle(on, a) => self.ui.toggle(right, cy, on, a)?,
                Tail::Slider { value, range, ends, act } => {
                    let small = style(11.0, Weight::Regular, t.text2());
                    let (lw, lh) = measure(ends.0, small, 99.0, false);
                    let rw = measure(ends.1, small, 99.0, false).0;
                    let x = right - 270.0;
                    self.ui.text(ends.0, small, x, cy - lh / 2.0, lw + 2.0, Align::Left, false)?;
                    self.ui.text(ends.1, small, right - rw - 1.0, cy - lh / 2.0, rw + 2.0, Align::Left, false)?;
                    self.ui.slider(x + lw + 10.0, cy, 270.0 - lw - rw - 21.0, value, range, act)?;
                }
                Tail::Segments(v, i, a) => {
                    self.ui.segmented(right, cy, &v, i, a)?;
                }
                Tail::Swatches(v, i, a) => self.ui.swatches(right + 4.0, cy, &v, i, a)?,
                Tail::Button(s, a) => {
                    let w = measure(&s, style(13.0, Weight::Medium, t.text()), 300.0, false).0 + 28.0;
                    self.ui.button(&s, right - w, cy - 13.0, w, 26.0, false, a)?;
                }
                Tail::Value(s) => {
                    let st = style(13.0, Weight::Regular, t.text2());
                    self.ui.text(&s, st, right - 300.0, cy - th / 2.0, 300.0, Align::Right, false)?;
                }
            }
            y += h;
        }
        self.y += total + 18.0;
        Ok(())
    }
}
