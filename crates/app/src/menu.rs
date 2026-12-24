//! 유리 재질 팝업 메뉴. `TrackPopupMenu`처럼 고를 때까지 기다렸다가 고른 항목 번호를 돌려준다.
use crate::monitor::Monitor;
use kit::gfx::gfx;
use kit::glass::{Glass, SHADOW};
use kit::icons::Icon;
use kit::text::{Align, Weight, measure, style};
use kit::theme::Theme;
use kit::window::{Handler, Spec, Window, point};
use kit::windows::UI::Composition::SpriteVisual;
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::UI::Input::KeyboardAndMouse::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use kit::{LogErr, Vector3, motion};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

const ROW: f32 = 25.0;
const EDGE: f32 = 5.0;

#[derive(Clone, Debug)]
pub struct Item {
    text: String,
    shortcut: String,
    separator: bool,
    checked: bool,
    enabled: bool,
}
impl Item {
    pub fn new(text: &str) -> Self {
        Self { text: text.into(), shortcut: String::new(), separator: false, checked: false, enabled: true }
    }
    pub fn sep() -> Self {
        Self { separator: true, enabled: false, ..Self::new("") }
    }
    pub fn check(mut self, on: bool) -> Self {
        self.checked = on;
        self
    }
    pub fn enable(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
    pub fn key(mut self, s: &str) -> Self {
        self.shortcut = s.into();
        self
    }
    fn height(&self) -> f32 {
        if self.separator { 11.0 } else { ROW }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Anchor {
    /// 기준점이 메뉴 아래 가운데 (Dock)
    Bottom,
    /// 기준점이 메뉴 왼쪽 위 (메뉴 막대)
    TopLeft,
}

struct Popup {
    window: Window,
    items: Vec<Item>,
    tops: Vec<f32>,
    width: f32,
    highlight: SpriteVisual,
    rows: RefCell<Vec<Option<[SpriteVisual; 2]>>>,
    current: Cell<Option<usize>>,
    result: Cell<Option<usize>>,
    done: Cell<bool>,
    /// 마우스가 메뉴와 이 영역을 모두 벗어나면 닫는다.
    keep: Option<RECT>,
}

thread_local!(static OPEN: Cell<bool> = const { Cell::new(false) });

pub fn popup(items: &[Item], at: (i32, i32), anchor: Anchor, mon: &Monitor, theme: &Theme) -> Option<usize> {
    popup_near(items, at, anchor, mon, theme, None)
}
/// 마우스를 올려서 연 메뉴. `keep`은 메뉴를 연 자리다.
pub fn popup_near(items: &[Item], at: (i32, i32), anchor: Anchor, mon: &Monitor, theme: &Theme, keep: Option<RECT>) -> Option<usize> {
    if OPEN.replace(true) {
        return None;
    }
    let r = run(items, at, anchor, mon, theme, keep).log("메뉴").flatten();
    OPEN.set(false);
    r
}

fn run(items: &[Item], at: (i32, i32), anchor: Anchor, mon: &Monitor, theme: &Theme, keep: Option<RECT>) -> Result<Option<usize>> {
    let s = mon.scale;
    let st = style(13.0, Weight::Regular, theme.text());
    let on = |c| style(13.0, Weight::Regular, c);
    let checks = items.iter().any(|i| i.checked);
    let indent = if checks { 25.0 } else { 11.0 };
    let text_w = items.iter().map(|i| measure(&i.text, st, 340.0, false).0 + if i.shortcut.is_empty() { 0.0 } else { measure(&i.shortcut, st, 200.0, false).0 + 28.0 }).fold(0.0, f32::max);
    let w = (text_w.min(340.0) + indent + 16.0 + EDGE * 2.0).max(150.0).ceil();
    let mut tops = vec![];
    let mut y = EDGE;
    for i in items {
        tops.push(y);
        y += i.height();
    }
    let h = y + EDGE;
    let px = |v: f32| (v * s).round() as i32;
    let (ww, wh) = (px(w + SHADOW * 2.0), px(h + SHADOW * 2.0));
    let (x, y) = match anchor {
        Anchor::Bottom => (at.0 - ww / 2, at.1 - wh + px(SHADOW)),
        Anchor::TopLeft => (at.0 - px(SHADOW), at.1 - px(SHADOW)),
    };
    let m = px(6.0) - px(SHADOW);
    let x = x.clamp(mon.rect.left + m, (mon.rect.right - ww - m).max(mon.rect.left + m));
    let y = y.clamp(mon.rect.top + m, (mon.rect.bottom - wh - m).max(mon.rect.top + m));

    let glass = Glass::new(&theme.dense(), 11.0, s, true)?;
    glass.resize(w, h)?;
    glass.root.SetOffset(Vector3 { x: SHADOW, y: SHADOW, z: 0.0 })?;
    let highlight = gfx().round_rect(w - EDGE * 2.0, ROW, 7.0, theme.accent)?;
    highlight.SetOpacity(0.0)?;
    glass.content.Children()?.InsertAtTop(&highlight)?;
    let mut rows = vec![];
    for (i, top) in items.iter().zip(&tops) {
        if i.separator {
            let line = gfx().round_rect(w - 24.0, 1.0, 0.0, theme.separator())?;
            line.SetOffset(Vector3 { x: 12.0, y: top + 5.0, z: 0.0 })?;
            glass.content.Children()?.InsertAtTop(&line)?;
            rows.push(None);
            continue;
        }
        // 강조 상태의 흰 글자를 미리 그려 두고 투명도만 바꾼다.
        let normal = if i.enabled { theme.text() } else { theme.text2().alpha(0.32) };
        let make = |c| -> Result<SpriteVisual> {
            let v = gfx().sprite(w, ROW)?;
            v.SetBrush(&gfx().paint(w, ROW, s, |k| {
                let (_, th) = measure(&i.text, on(c), 340.0, false);
                let ty = (ROW - th) / 2.0;
                if i.checked {
                    k.svg(&Icon::Check.svg(c), 24.0, (EDGE + 5.0, (ROW - 13.0) / 2.0), 13.0)?;
                }
                k.text(&i.text, on(c), EDGE + indent, ty, w - indent - EDGE * 2.0 - 8.0, Align::Left, false)?;
                if !i.shortcut.is_empty() {
                    k.text(&i.shortcut, on(c.alpha(c.3 * 0.5)), 0.0, ty, w - EDGE - 11.0, Align::Right, false)?;
                }
                Ok(())
            })?)?;
            v.SetOffset(Vector3 { x: 0.0, y: *top, z: 0.0 })?;
            glass.content.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        let pair = [make(normal)?, make(kit::gfx::Rgba::hex(0xFFFFFF))?];
        pair[1].SetOpacity(0.0)?;
        rows.push(Some(pair));
    }

    let popup = Rc::new_cyclic(|me: &Weak<Popup>| Popup {
        window: Window::new(
            Spec {
                class: "MacThemeMenu",
                title: "",
                ex: WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                style: WS_POPUP,
                rect: RECT { left: x, top: y, right: x + ww, bottom: y + wh },
                parent: None,
                visual: true,
            },
            me.clone(),
        )
        .expect("메뉴 창"),
        items: items.to_vec(),
        tops,
        width: w,
        highlight,
        rows: RefCell::new(rows),
        current: Cell::new(None),
        result: Cell::new(None),
        done: Cell::new(false),
        keep,
    });
    popup.window.root.Children()?.InsertAtTop(&glass.root)?;
    glass.root.SetCenterPoint(match anchor {
        Anchor::Bottom => Vector3 { x: w / 2.0, y: h, z: 0.0 },
        Anchor::TopLeft => Vector3::default(),
    })?;
    motion::appear(&glass.root, 0.94)?;
    unsafe {
        let _ = ShowWindow(popup.window.hwnd, SW_SHOW);
        crate::apps::front(popup.window.hwnd);
        if keep.is_some() {
            SetTimer(Some(popup.window.hwnd), 1, 200, None);
        }
        let mut msg = MSG::default();
        while !popup.done.get() && GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if msg.message == WM_QUIT {
            PostQuitMessage(0);
        }
    }
    Ok(popup.result.get())
}

impl Popup {
    fn at(&self, lp: LPARAM) -> Option<usize> {
        let s = self.window.scale();
        let (x, y) = point(lp);
        let (x, y) = (x as f32 / s - SHADOW, y as f32 / s - SHADOW);
        if x < 0.0 || x > self.width {
            return None;
        }
        self.tops.iter().zip(&self.items).position(|(t, i)| y >= *t && y < t + i.height()).filter(|i| self.items[*i].enabled)
    }
    fn select(&self, to: Option<usize>) {
        let from = self.current.replace(to);
        if from == to {
            return;
        }
        let rows = self.rows.borrow();
        let set = |i: Option<usize>, v: f32| {
            if let Some([a, b]) = i.and_then(|i| rows[i].as_ref()) {
                let _ = a.SetOpacity(1.0 - v);
                let _ = b.SetOpacity(v);
            }
        };
        set(from, 0.0);
        set(to, 1.0);
        if let Some(i) = to {
            let _ = self.highlight.SetOffset(Vector3 { x: EDGE, y: self.tops[i], z: 0.0 });
        }
        let _ = self.highlight.SetOpacity(to.is_some() as u8 as f32);
    }
    fn step(&self, dir: isize) {
        let n = self.items.len() as isize;
        let mut i = self.current.get().map(|i| i as isize).unwrap_or(if dir > 0 { -1 } else { n });
        for _ in 0..n {
            i = (i + dir).rem_euclid(n);
            if self.items[i as usize].enabled {
                return self.select(Some(i as usize));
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
impl Handler for Popup {
    fn message(&self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_TIMER => {
                let (mut p, mut r) = (POINT::default(), RECT::default());
                let _ = unsafe { GetCursorPos(&mut p).and_then(|_| GetWindowRect(hwnd, &mut r)) };
                let inside = |r: &RECT| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
                if !inside(&r) && !self.keep.as_ref().is_some_and(inside) {
                    self.finish(None);
                }
            }
            WM_MOUSEMOVE => self.select(self.at(lp)),
            WM_LBUTTONUP | WM_RBUTTONUP => {
                if let Some(i) = self.at(lp) {
                    self.finish(Some(i));
                }
            }
            WM_LBUTTONDOWN => {
                let s = self.window.scale();
                let (x, y) = point(lp);
                let h = self.tops.last().copied().unwrap_or(0.0) + ROW + EDGE;
                let (x, y) = (x as f32 / s - SHADOW, y as f32 / s - SHADOW);
                if x < 0.0 || y < 0.0 || x > self.width || y > h {
                    self.finish(None);
                }
            }
            WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
                VK_ESCAPE => self.finish(None),
                VK_DOWN => self.step(1),
                VK_UP => self.step(-1),
                VK_RETURN | VK_SPACE => {
                    if let Some(i) = self.current.get() {
                        self.finish(Some(i));
                    }
                }
                _ => {}
            },
            WM_ACTIVATE if wp.0 & 0xFFFF == WA_INACTIVE as usize => self.finish(None),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
