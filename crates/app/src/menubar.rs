//! 화면 위 메뉴 막대. 내용이 바뀐 항목만 다시 그린다.
use crate::apps;
use crate::menu::{self, Anchor, Item};
use crate::monitor::Monitor;
use crate::panel;
use crate::shell;
use crate::status::Net;
use crate::tray::TrayIcon;
use kit::config::Config;
use kit::gfx::{Canvas, gfx, rect};
use kit::glass::Glass;
use kit::i18n::{kst_now, korean, t};
use kit::icons::Icon;
use kit::text::{apple_logo, Align, Style, Weight, measure, style};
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

pub const HEIGHT: f32 = 28.0;

#[derive(Clone, PartialEq, Debug)]
enum Id {
    Logo,
    App,
    Window,
    Tray(isize, u32),
    Input,
    Sound,
    Net,
    Battery,
    Controls,
    Clock,
}

struct Slot {
    id: Id,
    /// 같으면 다시 그리지 않는다.
    signature: String,
    visual: SpriteVisual,
    x: f32,
    w: f32,
}

pub struct MenuBar {
    pub monitor: Monitor,
    pub window: Window,
    glass: Glass,
    hover: SpriteVisual,
    /// 배경화면 밝기에 맞춘 색. 막대에서 여는 메뉴와 패널에는 설정한 색 그대로인 `base`를 넘긴다.
    theme: Theme,
    base: Theme,
    slots: RefCell<Vec<Slot>>,
    over: RefCell<Option<Id>>,
    tracking: Cell<bool>,
}

/// Windows에서 투명 효과를 껐으면 막대도 불투명하게 그린다.
fn see_through() -> bool {
    kit::theme::transparency()
}
/// PC에 설치된 Apple 글꼴의 로고 글자
fn mark(c: kit::gfx::Rgba) -> (String, f32, Paint<'static>) {
    let st = style(17.0, Weight::Bold, c);
    let (w, h) = measure("\u{F8FF}", st, 99.0, false);
    ("apple".into(), 31.0, Box::new(move |k| k.text("\u{F8FF}", st, (31.0 - w) / 2.0, (HEIGHT - h) / 2.0 - 0.5, w + 2.0, Align::Left, false)))
}
type Paint<'a> = Box<dyn Fn(&Canvas) -> Result<()> + 'a>;

impl MenuBar {
    pub fn new(monitor: Monitor, theme: Theme) -> Result<Rc<Self>> {
        let h = (HEIGHT * monitor.scale).round() as i32;
        let r = monitor.rect;
        // 배경화면이 그대로 비치도록 유리 대신 투명하게 두고, 글자색만 배경 밝기에 맞춘다.
        let base = theme;
        let theme = if see_through() { theme.on(crate::monitor::wallpaper_brightness(&monitor, HEIGHT)) } else { theme };
        let glass = Glass::bare(&theme, !see_through())?;
        glass.resize(monitor.width() as f32 / monitor.scale, HEIGHT)?;
        let hover = gfx().round_rect(10.0, HEIGHT - 6.0, 6.0, theme.text().alpha(0.12))?;
        hover.SetOpacity(0.0)?;
        glass.content.Children()?.InsertAtTop(&hover)?;
        let bar = Rc::new_cyclic(|me: &Weak<MenuBar>| MenuBar {
            monitor,
            window: Window::new(
                Spec {
                    class: "MacThemeMenuBar",
                    title: "Menu Bar",
                    ex: WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                    style: WS_POPUP,
                    rect: RECT { bottom: r.top + h, ..r },
                    parent: None,
                    visual: true,
                },
                me.clone(),
            )
            .expect("메뉴 막대 창"),
            glass,
            hover,
            theme,
            base,
            slots: RefCell::new(vec![]),
            over: RefCell::new(None),
            tracking: Cell::new(false),
        });
        bar.window.root.Children()?.InsertAtTop(&bar.glass.root)?;
        Ok(bar)
    }
    /// 배경화면이 바뀌어 글자색이 맞지 않게 되었는지
    pub fn stale(&self) -> bool {
        see_through() && self.theme.on(crate::monitor::wallpaper_brightness(&self.monitor, HEIGHT)).dark != self.theme.dark
    }
    pub fn reserved(&self) -> i32 {
        (HEIGHT * self.monitor.scale).round() as i32
    }
    pub fn raise(&self) {
        unsafe {
            let _ = SetWindowPos(self.window.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    fn font(&self, w: Weight) -> Style {
        style(13.0, w, self.theme.text())
    }

    pub fn update(&self, cfg: &Config, app: &str, status: &crate::status::Status, tray: &[TrayIcon]) {
        self.try_update(cfg, app, status, tray).log("메뉴 막대 갱신");
    }
    fn try_update(&self, cfg: &Config, app: &str, status: &crate::status::Status, tray: &[TrayIcon]) -> Result<()> {
        let c = self.theme.text();
        let icon = |i: Icon, size: f32| -> (String, f32, Paint) {
            (format!("{i:?}"), size + 14.0, Box::new(move |k| k.svg(&i.svg(c), 24.0, (7.0, (HEIGHT - size) / 2.0), size)))
        };
        let text = |s: String, w: Weight| -> (String, f32, Paint) {
            let st = self.font(w);
            let (tw, th) = measure(&s, st, 420.0, false);
            let sig = s.clone();
            (sig, tw + 18.0, Box::new(move |k| k.text(&s, st, 9.0, (HEIGHT - th) / 2.0, tw + 2.0, Align::Left, false)))
        };

        let mut left = vec![(Id::Logo, if apple_logo() { mark(c) } else { icon(Icon::Logo, 17.0) }), (Id::App, text(app.to_string(), Weight::Bold))];
        if shell::active_window().is_some() {
            left.push((Id::Window, text(t("윈도우", "Window").into(), Weight::Medium)));
        }
        let mut right: Vec<(Id, (String, f32, Paint))> = vec![(Id::Clock, text(clock(cfg), Weight::Medium))];
        right.push((Id::Controls, icon(Icon::Controls, 16.0)));
        if let Some((p, charging)) = status.battery {
            let w = if cfg.menubar_battery_percent { measure("100%", style(12.0, Weight::Medium, c), 99.0, false).0 + 5.0 } else { 0.0 };
            let show = cfg.menubar_battery_percent;
            right.push((
                Id::Battery,
                (
                    format!("{p}{charging}{show}"),
                    w + 36.0,
                    Box::new(move |k| {
                        if show {
                            let st = style(12.0, Weight::Medium, c);
                            k.text(&format!("{p}%"), st, 6.0, (HEIGHT - measure("0", st, 99.0, false).1) / 2.0, w, Align::Right, false)?;
                        }
                        k.svg(&Icon::Battery(p, charging).svg(c), 24.0, (w + 7.0, (HEIGHT - 22.0) / 2.0), 22.0)
                    }),
                ),
            ));
        }
        right.push((Id::Net, icon(match status.net { Net::Wifi => Icon::Wifi, Net::Wired => Icon::Ethernet, Net::Off => Icon::WifiOff }, 16.0)));
        if let Some(v) = status.volume {
            // 같은 단계 안의 변화로는 다시 그리지 않도록 대표값으로 묶는다.
            right.push((Id::Sound, icon(Icon::Speaker(match v { 0 => 0, 1..=33 => 33, 34..=66 => 66, _ => 100 }), 17.0)));
        }
        let mode = status.input.clone();
        let st = style(11.0, Weight::Bold, c);
        right.push((
            Id::Input,
            (
                mode.clone(),
                30.0,
                Box::new(move |k| {
                    let b = k.brush(c)?;
                    let r = kit::windows::Win32::Graphics::Direct2D::D2D1_ROUNDED_RECT { rect: rect(6.5, 6.5, 17.0, 15.0), radiusX: 4.0, radiusY: 4.0 };
                    unsafe { k.dc.DrawRoundedRectangle(&r, &b, 1.2, None) };
                    k.text(&mode, st, 6.5, (HEIGHT - measure(&mode, st, 99.0, false).1) / 2.0, 17.0, Align::Center, false)
                }),
            ),
        ));
        for i in tray {
            let img = i.image.clone();
            right.push((
                Id::Tray(i.hwnd.0 as isize, i.uid),
                (
                    format!("{}", i.revision),
                    27.0,
                    Box::new(move |k| {
                        if let Some(p) = &img {
                            let b = k.bitmap(&p.data, p.w, p.h)?;
                            k.draw_bitmap(&b, rect(5.5, (HEIGHT - 16.0) / 2.0, 16.0, 16.0));
                        }
                        Ok(())
                    }),
                ),
            ));
        }

        let mut old = self.slots.take();
        let mut new = vec![];
        let mut put = |id: Id, (signature, w, paint): (String, f32, Paint), x: f32| -> Result<()> {
            let w = w.ceil();
            let slot = match old.iter().position(|s| s.id == id) {
                Some(i) => {
                    let mut s = old.remove(i);
                    if s.signature != signature || s.w != w {
                        s.visual.SetSize(Vector2 { x: w, y: HEIGHT })?;
                        s.visual.SetBrush(&gfx().paint(w, HEIGHT, self.monitor.scale, |k| paint(k))?)?;
                        (s.signature, s.w) = (signature, w);
                    }
                    if s.x != x {
                        s.visual.SetOffset(Vector3 { x, y: 0.0, z: 0.0 })?;
                        s.x = x;
                    }
                    s
                }
                None => {
                    let visual = gfx().sprite(w, HEIGHT)?;
                    visual.SetBrush(&gfx().paint(w, HEIGHT, self.monitor.scale, |k| paint(k))?)?;
                    visual.SetOffset(Vector3 { x, y: 0.0, z: 0.0 })?;
                    self.glass.content.Children()?.InsertAtTop(&visual)?;
                    Slot { id, signature, visual, x, w }
                }
            };
            new.push(slot);
            Ok(())
        };
        let mut x = 8.0;
        for (id, item) in left {
            let w = item.1.ceil();
            put(id, item, x)?;
            x += w;
        }
        let mut r = self.monitor.width() as f32 / self.monitor.scale - 6.0;
        for (id, item) in right {
            r -= item.1.ceil();
            put(id, item, r)?;
        }
        for s in old {
            self.glass.content.Children()?.Remove(&s.visual)?;
        }
        self.slots.replace(new);
        Ok(())
    }

    fn hit(&self, lp: LPARAM) -> Option<(Id, f32, f32)> {
        let x = point(lp).0 as f32 / self.monitor.scale;
        self.slots.borrow().iter().find(|s| x >= s.x && x < s.x + s.w).map(|s| (s.id.clone(), s.x, s.w))
    }
    fn set_hover(&self, to: Option<(Id, f32, f32)>) -> Result<()> {
        let id = to.as_ref().map(|t| t.0.clone());
        if *self.over.borrow() == id {
            return Ok(());
        }
        let fresh = self.over.borrow().is_none();
        self.over.replace(id);
        if let Some((_, x, w)) = to {
            self.hover.SetSize(Vector2 { x: w, y: HEIGHT - 6.0 })?;
            self.hover.SetClip(&gfx().clip_round(w, HEIGHT - 6.0, 6.0)?)?;
            if fresh {
                self.hover.StopAnimation(h!("Offset"))?;
                self.hover.SetOffset(Vector3 { x, y: 3.0, z: 0.0 })?;
            } else {
                motion::offset(&self.hover, x, 3.0, motion::Spring::Snappy)?;
            }
            motion::fade(&self.hover, 1.0, 90)
        } else {
            motion::fade(&self.hover, 0.0, 140)
        }
    }

    fn press(&self, lp: LPARAM, right: bool, double: bool) {
        let Some((id, x, w)) = self.hit(lp) else { return };
        let s = self.monitor.scale;
        let y = self.monitor.rect.top + (HEIGHT * s) as i32 + (3.0 * s) as i32;
        let left = (self.monitor.rect.left + (x * s) as i32, y);
        let open = |items: &[Item], at, a| menu::popup(items, at, a, &self.monitor, &self.base);
        match id {
            Id::Tray(h, uid) => shell::tray_click(h, uid, right, double, POINT { x: left.0 + (w * s / 2.0) as i32, y }),
            Id::Sound if right => shell::toggle_mute(),
            Id::Logo => {
                let update = crate::update::staged().is_some();
                let items = [
                    Item::new(t("이 PC에 관하여", "About This PC")),
                    Item::sep(),
                    Item::new(t("시스템 설정…", "System Settings…")),
                    Item::new(if update { t("테마 업데이트 설치…", "Install Theme Update…") } else { t("테마 설정…", "Theme Settings…") }),
                    Item::sep(),
                    Item::new(t("강제 종료…", "Force Quit…")).key("Ctrl+Shift+Esc"),
                    Item::sep(),
                    Item::new(t("잠자기", "Sleep")),
                    Item::new(t("재시동…", "Restart…")),
                    Item::new(t("시스템 종료…", "Shut Down…")),
                    Item::sep(),
                    Item::new(t("화면 잠금", "Lock Screen")).key("Win+L"),
                    Item::new(t("로그아웃…", "Log Out…")),
                ];
                match open(&items, left, Anchor::TopLeft) {
                    Some(0) => apps::launch("ms-settings:about", ""),
                    Some(2) => apps::launch("ms-settings:", ""),
                    Some(3) => shell::open_settings(if update { "update" } else { "" }),
                    Some(5) => apps::launch("taskmgr.exe", ""),
                    Some(7) => crate::power::sleep(),
                    Some(8) => crate::power::confirm(crate::power::Action::Restart, &self.monitor, &self.base),
                    Some(9) => crate::power::confirm(crate::power::Action::Shutdown, &self.monitor, &self.base),
                    Some(11) => crate::power::lock(),
                    Some(12) => crate::power::confirm(crate::power::Action::Logoff, &self.monitor, &self.base),
                    _ => {}
                }
            }
            Id::App => {
                let Some(e) = shell::active_entry() else { return };
                let has = !e.windows.is_empty();
                let items = [
                    Item::new(&if korean() { format!("{} 가리기", e.name) } else { format!("Hide {}", e.name) }).enable(has),
                    Item::new(t("기타 가리기", "Hide Others")),
                    Item::sep(),
                    Item::new(&if korean() { format!("{} 종료", e.name) } else { format!("Quit {}", e.name) }).enable(has).key("Alt+F4"),
                ];
                match open(&items, left, Anchor::TopLeft) {
                    Some(0) => shell::minimize(&e.windows),
                    Some(1) => shell::minimize_others(&e),
                    Some(3) => shell::quit(&e.windows),
                    _ => {}
                }
            }
            Id::Window => {
                let Some(w) = shell::active_window() else { return };
                let max = unsafe { IsZoomed(w) }.as_bool();
                let windows = shell::active_entry().map(|e| e.windows).unwrap_or_default();
                let mut items = vec![
                    Item::new(t("최소화", "Minimize")),
                    Item::new(if max { t("이전 크기로", "Restore") } else { t("확대/축소", "Zoom") }),
                    Item::sep(),
                    Item::new(t("왼쪽 절반", "Left Half")).key("Win+←"),
                    Item::new(t("오른쪽 절반", "Right Half")).key("Win+→"),
                ];
                if !windows.is_empty() {
                    items.push(Item::sep());
                    items.extend(windows.iter().take(12).map(|h| Item::new(&apps::title(*h)).check(*h == w)));
                }
                let r = open(&items, left, Anchor::TopLeft);
                unsafe {
                    match r {
                        Some(0) => {
                            let _ = ShowWindowAsync(w, SW_MINIMIZE);
                        }
                        Some(1) => {
                            let _ = ShowWindowAsync(w, if max { SW_RESTORE } else { SW_MAXIMIZE });
                        }
                        Some(3) => shell::half(w, true),
                        Some(4) => shell::half(w, false),
                        Some(i) if i >= 6 => apps::activate(windows[i - 6]),
                        _ => {}
                    }
                }
            }
            Id::Clock => panel::toggle(panel::Kind::Notes, &self.monitor, &self.base),
            Id::Input => crate::power::keys(&[VK_HANGUL]),
            Id::Controls | Id::Sound | Id::Net | Id::Battery => panel::toggle(panel::Kind::Controls, &self.monitor, &self.base),
        }
        self.set_hover(None).log("메뉴 막대");
    }
}

fn clock(cfg: &Config) -> String {
    let k = kst_now();
    let (h12, sec) = ((k.hour + 11) % 12 + 1, if cfg.menubar_seconds { format!(":{:02}", k.second) } else { String::new() });
    if korean() {
        let day = ["일", "월", "화", "수", "목", "금", "토"][k.weekday];
        let date = if cfg.menubar_date { format!("{}월 {}일 ({day})  ", k.month, k.day) } else { String::new() };
        format!("{date}{} {h12}:{:02}{sec}", if k.hour < 12 { "오전" } else { "오후" }, k.minute)
    } else {
        let day = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][k.weekday];
        let mon = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][k.month as usize - 1];
        let date = if cfg.menubar_date { format!("{day} {mon} {}  ", k.day) } else { String::new() };
        format!("{date}{h12}:{:02}{sec} {}", k.minute, if k.hour < 12 { "AM" } else { "PM" })
    }
}

impl Handler for MenuBar {
    fn message(&self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        match msg {
            WM_MOUSEMOVE => {
                if !self.tracking.replace(true) {
                    let mut e = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    let _ = unsafe { TrackMouseEvent(&mut e) };
                }
                self.set_hover(self.hit(lp)).log("메뉴 막대");
            }
            WM_MOUSELEAVE => {
                self.tracking.set(false);
                self.set_hover(None).log("메뉴 막대");
            }
            WM_LBUTTONDOWN => self.press(lp, false, false),
            WM_LBUTTONDBLCLK => self.press(lp, false, true),
            WM_RBUTTONUP => self.press(lp, true, false),
            WM_MOUSEWHEEL => {
                if *self.over.borrow() == Some(Id::Sound) {
                    shell::nudge_volume((wp.0 >> 16) as i16 > 0);
                }
            }
            WM_MOUSEACTIVATE => return Some(LRESULT(MA_NOACTIVATE as isize)),
            crate::taskbar::WM_APPBAR => shell::appbar(wp),
            _ => return None,
        }
        Some(LRESULT(0))
    }
}
