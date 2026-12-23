//! 셸 프로세스의 중심. 창 이벤트를 모아 Dock과 메뉴 막대에 전달한다.
use crate::apps::{self, Identity};
use crate::dock::Dock;
use crate::menubar::MenuBar;
use crate::monitor::Monitor;
use crate::status::{Monitoring, Status};
use crate::taskbar::{self, Reserve};
use crate::tray::Tray;
use kit::config::{Config, Pin};
use kit::gfx::Canvas;
use kit::theme::Theme;
use kit::window::{Handler, Spec, Window, run_loop};
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::UI::Accessibility::*;
use kit::windows::Win32::UI::Shell::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use kit::{LogErr, motion};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

pub const HUB: &str = "MacThemeHub";
/// 설정 앱이 저장을 마친 뒤 보낸다.
pub const WM_RELOAD: u32 = WM_APP + 1;
/// 정상 종료 요청. 작업 표시줄을 되돌리고 끝낸다.
pub const WM_STOP: u32 = WM_APP + 2;
pub const WM_STATUS: u32 = WM_APP + 3;

const T_SYNC: usize = 1;
const T_CLOCK: usize = 2;
const T_REBUILD: usize = 3;
const T_INPUT: usize = 4;
const T_GUARD: usize = 5;
const T_QUIET: usize = 6;

/// Dock 한 칸에 해당하는 앱.
#[derive(Clone)]
pub struct Entry {
    pub key: String,
    pub name: String,
    pub launch: String,
    pub args: String,
    pub pinned: bool,
    pub windows: Vec<HWND>,
    pub id: Identity,
    /// 앱이 가진 아이콘 대신 직접 그리는 항목
    pub own_icon: Option<fn(&Canvas, f32) -> Result<()>>,
}
impl PartialEq for Entry {
    fn eq(&self, o: &Self) -> bool {
        self.key == o.key && self.pinned == o.pinned && self.windows == o.windows && self.name == o.name
    }
}

struct Shell {
    hub: Window,
    cfg: RefCell<Config>,
    theme: Cell<Theme>,
    docks: RefCell<Vec<Rc<Dock>>>,
    bars: RefCell<Vec<Rc<MenuBar>>>,
    reserves: RefCell<Vec<Reserve>>,
    entries: RefCell<Vec<Entry>>,
    names: RefCell<HashMap<String, String>>,
    tray: Rc<Tray>,
    monitoring: Monitoring,
    status: RefCell<Status>,
    active: Cell<HWND>,
    monitors: RefCell<Vec<Monitor>>,
    covered: RefCell<Vec<bool>>,
    taskbar_created: u32,
    quiet: Cell<bool>,
}

thread_local!(static SHELL: RefCell<Option<Rc<Shell>>> = const { RefCell::new(None) });
fn shell() -> Option<Rc<Shell>> {
    SHELL.with_borrow(|s| s.clone())
}

struct HubHandler;
impl Handler for HubHandler {
    fn message(&self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        shell()?.message(hwnd, msg, wp, lp)
    }
}

pub fn run() -> i32 {
    let cfg = Config::load();
    motion::refresh(cfg.reduce_motion);
    let handler: Rc<dyn Handler> = Rc::new(HubHandler);
    let hub = match Window::new(
        Spec { class: HUB, title: "macos-theme", ex: WS_EX_TOOLWINDOW, style: WS_POPUP, rect: RECT::default(), parent: None, visual: false },
        Rc::downgrade(&handler),
    ) {
        Ok(h) => h,
        Err(e) => {
            kit::log(&format!("셸 창 생성 실패: {e}"));
            return 3;
        }
    };
    crate::state::remember_taskbar(taskbar::autohide());
    let hwnd = hub.hwnd;
    // 가짜 트레이 창보다 먼저 만들어야 앱 바 요청이 탐색기로 바로 간다.
    taskbar::hide();
    let monitoring = Monitoring::start(hwnd);
    let status = monitoring.read();
    let tray = match Tray::new() {
        Ok(t) => t,
        Err(_) => return 3,
    };
    let theme = Theme::load(&cfg);
    let s = Rc::new(Shell {
        hub,
        cfg: RefCell::new(cfg),
        theme: Cell::new(theme),
        docks: Default::default(),
        bars: Default::default(),
        reserves: Default::default(),
        entries: Default::default(),
        names: Default::default(),
        tray,
        monitoring,
        status: RefCell::new(status),
        active: Cell::new(HWND::default()),
        monitors: Default::default(),
        covered: Default::default(),
        taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
        quiet: Cell::new(false),
    });
    SHELL.set(Some(s.clone()));
    s.first_pins();
    s.rebuild();
    s.tray.announce();
    s.quiet.set(true);
    let hooks = hook_events();
    s.arm_clock();
    unsafe { SetTimer(Some(hwnd), T_GUARD, 3000, None) };
    kit::log("셸 시작");
    run_loop();
    for h in hooks {
        let _ = unsafe { UnhookWinEvent(h) };
    }
    s.reserves.borrow_mut().clear();
    taskbar::restore(crate::state::original_autohide());
    kit::log("셸 종료");
    0
}

fn hook_events() -> Vec<HWINEVENTHOOK> {
    [
        (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
        (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
        (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
        (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
        (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
        (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
    ]
    .map(|(a, b)| unsafe { SetWinEventHook(a, b, None, Some(event), 0, 0, WINEVENT_OUTOFCONTEXT) })
    .to_vec()
}

unsafe extern "system" fn event(_: HWINEVENTHOOK, ev: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    // 버튼이나 커서 같은 창 안쪽 요소의 이벤트는 바로 버린다.
    if object != OBJID_WINDOW.0 || child != 0 || hwnd.is_invalid() {
        return;
    }
    let Some(s) = shell() else { return };
    unsafe {
        if ev != EVENT_OBJECT_DESTROY && GetAncestor(hwnd, GA_ROOT) != hwnd {
            return;
        }
        if ev == EVENT_OBJECT_SHOW {
            let class = apps::class_name(hwnd);
            if class.starts_with("Shell_") && class.ends_with("TrayWnd") {
                if apps::title(hwnd) != crate::tray::TITLE {
                    taskbar::hide_one(hwnd);
                }
                return;
            }
        }
        if ev == EVENT_OBJECT_NAMECHANGE && !s.entries.borrow().iter().any(|e| e.windows.contains(&hwnd)) && !apps::is_app_window(hwnd) {
            return;
        }
        // 한 번에 몰려오는 이벤트를 묶어 한 번만 갱신한다.
        SetTimer(Some(s.hub.hwnd), T_SYNC, if ev == EVENT_SYSTEM_FOREGROUND { 15 } else { 60 }, None);
    }
}

impl Shell {
    fn first_pins(&self) {
        let mut c = self.cfg.borrow_mut();
        if c.dock_pins.is_none() {
            c.dock_pins = Some(apps::default_pins());
            c.save().log("설정 저장");
        }
    }

    /// 모니터 구성, 배율, 테마가 바뀌면 화면 요소를 새로 만든다.
    fn rebuild(&self) {
        let cfg = self.cfg.borrow().clone();
        motion::refresh(cfg.reduce_motion);
        self.theme.set(Theme::load(&cfg));
        let theme = self.theme.get();
        self.reserves.borrow_mut().clear();
        self.docks.borrow_mut().clear();
        self.bars.borrow_mut().clear();
        let monitors = Monitor::all();
        for m in &monitors {
            if let Some(b) = MenuBar::new(*m, theme).log("메뉴 막대") {
                let r = Reserve::new(b.window.hwnd);
                r.set(m.rect, ABE_TOP, b.reserved());
                self.reserves.borrow_mut().push(r);
                self.bars.borrow_mut().push(b);
            }
            if (m.primary || cfg.dock_all_monitors)
                && let Some(d) = Dock::new(*m, &cfg, theme).log("Dock") {
                    if d.reserved() > 0 {
                        let r = Reserve::new(d.hwnd());
                        r.set(m.rect, ABE_BOTTOM, d.reserved());
                        self.reserves.borrow_mut().push(r);
                    }
                    self.docks.borrow_mut().push(d);
                }
        }
        self.covered.replace(vec![true; monitors.len()]);
        self.monitors.replace(monitors);
        self.entries.borrow_mut().clear();
        self.sync(true);
    }

    fn name_of(&self, launch: &str) -> String {
        if let Some(n) = self.names.borrow().get(launch) {
            return n.clone();
        }
        let n = if launch.to_lowercase().ends_with(r"\explorer.exe") { kit::i18n::t("파일 탐색기", "File Explorer").to_string() } else { apps::display_name(launch) };
        self.names.borrow_mut().insert(launch.into(), n.clone());
        n
    }

    fn collect(&self) -> Vec<Entry> {
        let mut v: Vec<Entry> = self
            .cfg
            .borrow()
            .dock_pins
            .iter()
            .flatten()
            .map(|p| {
                let id = Identity::of_pin(p);
                Entry { key: key(&id), name: self.name_of(&p.launch), launch: p.launch.clone(), args: p.args.clone(), pinned: true, windows: vec![], id, own_icon: None }
            })
            .collect();
        let mut extra = vec![];
        for w in apps::windows() {
            let id = apps::identity(w);
            if let Some(e) = v.iter_mut().chain(extra.iter_mut()).find(|e: &&mut Entry| e.id.same(&id)) {
                e.windows.push(w);
                continue;
            }
            let launch = apps::launch_target(&id);
            if launch.is_empty() {
                continue;
            }
            extra.push(Entry { key: key(&id), name: self.name_of(&launch), launch, args: String::new(), pinned: false, windows: vec![w], id, own_icon: None });
        }
        // 새로 연 앱이 항상 오른쪽 끝에 붙도록 이전 순서를 유지한다.
        let old = self.entries.borrow();
        extra.sort_by_key(|e| old.iter().position(|o| o.key == e.key).unwrap_or(usize::MAX));
        v.extend(extra);
        v
    }

    fn sync(&self, force: bool) {
        self.tray.keep_front();
        let fg = unsafe { GetForegroundWindow() };
        if !fg.is_invalid() && apps::pid(fg) != std::process::id() {
            self.active.set(fg);
        }
        let entries = self.collect();
        if force || *self.entries.borrow() != entries {
            let full = apps::trash_full();
            for d in self.docks.borrow().iter() {
                d.sync(&entries, full);
            }
            self.entries.replace(entries);
        }
        self.status.borrow_mut().input = self.monitoring.read().input;
        self.update_bars();
        self.check_fullscreen();
    }

    fn update_bars(&self) {
        let app = active_entry_of(self).map(|e| e.name).unwrap_or_else(|| self.name_of(r"\explorer.exe"));
        let icons = self.tray.icons();
        for b in self.bars.borrow().iter() {
            b.update(&self.cfg.borrow(), &app, &self.status.borrow(), &icons);
        }
    }

    /// 전체 화면 앱이 있는 모니터에서는 Dock과 메뉴 막대를 치운다.
    fn check_fullscreen(&self) {
        let fg = unsafe { GetForegroundWindow() };
        let mut r = RECT::default();
        let real = !fg.is_invalid()
            && !matches!(apps::class_name(fg).as_str(), "Progman" | "WorkerW")
            && apps::pid(fg) != std::process::id()
            && unsafe { GetWindowRect(fg, &mut r) }.is_ok()
            // 제목 표시줄이 있는 최대화 창은 전체 화면이 아니다.
            && WINDOW_STYLE(unsafe { GetWindowLongPtrW(fg, GWL_STYLE) } as u32) & WS_CAPTION != WS_CAPTION
            && WINDOW_EX_STYLE(unsafe { GetWindowLongPtrW(fg, GWL_EXSTYLE) } as u32) & WS_EX_TOOLWINDOW == WINDOW_EX_STYLE(0);
        let cover: Vec<bool> = self
            .monitors
            .borrow()
            .iter()
            .map(|m| real && r.left <= m.rect.left && r.top <= m.rect.top && r.right >= m.rect.right && r.bottom >= m.rect.bottom)
            .collect();
        let old = self.covered.replace(cover.clone());
        for ((m, now), was) in self.monitors.borrow().iter().zip(cover).zip(old) {
            if now == was {
                continue;
            }
            for b in self.bars.borrow().iter().filter(|b| b.monitor.handle == m.handle) {
                b.window.show(!now);
                if !now {
                    b.raise();
                }
            }
            for d in self.docks.borrow().iter().filter(|d| d.monitor.handle == m.handle) {
                d.set_visible(!now);
            }
        }
    }

    /// 다음 분(또는 초)이 시작되는 순간에 한 번만 깨어난다.
    fn arm_clock(&self) {
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        let step = if self.cfg.borrow().menubar_seconds { 1000 } else { 60_000 };
        unsafe { SetTimer(Some(self.hub.hwnd), T_CLOCK, (step - ms % step) as u32 + 5, None) };
    }

    fn reload(&self) {
        let new = Config::load();
        if new != *self.cfg.borrow() {
            self.cfg.replace(new);
            self.rebuild();
            self.arm_clock();
        }
    }

    fn message(&self, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
        unsafe {
            match msg {
                WM_TIMER => {
                    if wp.0 != T_GUARD {
                        let _ = KillTimer(Some(hwnd), wp.0);
                    }
                    match wp.0 {
                        T_SYNC => self.sync(false),
                        T_CLOCK => {
                            self.update_bars();
                            self.arm_clock();
                        }
                        T_REBUILD => {
                            taskbar::hide();
                            self.rebuild();
                            self.tray.raise();
                        }
                        T_INPUT => {
                            self.status.borrow_mut().input = self.monitoring.read().input;
                            self.update_bars();
                        }
                        T_QUIET => self.quiet.set(false),
                        T_GUARD => {
                            // 시작 직후 탐색기가 작업 표시줄을 다시 띄우는 경우를 한 번 더 막는다.
                            let _ = KillTimer(Some(hwnd), T_GUARD);
                            taskbar::hide();
                            // 시작하는 동안 뒤로 밀려 놓친 아이콘이 있으면 다시 등록을 부탁한다.
                            if self.tray.keep_front() {
                                self.tray.announce();
                            }
                            SetTimer(Some(hwnd), T_QUIET, 500, None);
                            // 로그인 직후에는 화면 합성이 준비되지 않아 유리가 회색으로 굳으므로 이때 연다.
                            if crate::state::flag(crate::state::FIRST_RUN) {
                                crate::state::set_flag(crate::state::FIRST_RUN, false);
                                open_settings("");
                            }
                        }
                        _ => {}
                    }
                }
                WM_INPUT => {
                    if crate::status::is_hangul_key(lp) {
                        SetTimer(Some(hwnd), T_INPUT, 60, None);
                    }
                    return None;
                }
                WM_STATUS => {
                    if wp.0 == 1 {
                        self.monitoring.bind_audio();
                    }
                    let s = self.monitoring.read();
                    if *self.status.borrow() != s {
                        self.status.replace(s);
                        self.update_bars();
                    }
                }
                WM_POWERBROADCAST => {
                    motion::refresh(self.cfg.borrow().reduce_motion);
                    self.status.replace(self.monitoring.read());
                    self.update_bars();
                    self.arm_clock();
                }
                WM_TIMECHANGE => {
                    self.update_bars();
                    self.arm_clock();
                }
                WM_DISPLAYCHANGE | WM_DPICHANGED => {
                    SetTimer(Some(hwnd), T_REBUILD, 400, None);
                }
                WM_SETTINGCHANGE => {
                    let theme = Theme::load(&self.cfg.borrow());
                    motion::refresh(self.cfg.borrow().reduce_motion);
                    if theme != self.theme.get() {
                        SetTimer(Some(hwnd), T_REBUILD, 150, None);
                    }
                    return None;
                }
                WM_RELOAD => self.reload(),
                WM_STOP | WM_CLOSE => PostQuitMessage(0),
                // 로그아웃 때 작업 표시줄 설정을 원래대로 남겨 둔다.
                WM_ENDSESSION if wp.0 != 0 => taskbar::restore(crate::state::original_autohide()),
                m if m == self.taskbar_created => {
                    // 우리가 보낸 알림이 아니면 탐색기가 다시 시작된 것이다.
                    if !self.quiet.get() {
                        kit::log("탐색기 재시작 감지");
                        self.quiet.set(true);
                        SetTimer(Some(hwnd), T_REBUILD, 300, None);
                        SetTimer(Some(hwnd), T_GUARD, 3000, None);
                    }
                }
                _ => return None,
            }
        }
        Some(LRESULT(0))
    }
}

fn key(id: &Identity) -> String {
    id.aumid.clone().or_else(|| id.exe.clone()).unwrap_or_default().to_lowercase()
}
fn active_entry_of(s: &Shell) -> Option<Entry> {
    let w = s.active.get();
    s.entries.borrow().iter().find(|e| e.windows.contains(&w)).cloned()
}

// ── Dock과 메뉴 막대가 부르는 동작 ──

pub fn config() -> Config {
    shell().map(|s| s.cfg.borrow().clone()).unwrap_or_default()
}
pub fn edit(f: impl FnOnce(&mut Config)) {
    let Some(s) = shell() else { return };
    let mut c = s.cfg.borrow().clone();
    f(&mut c);
    c.save().log("설정 저장");
    // 호출한 창이 메시지를 처리하는 중일 수 있으므로 다시 만드는 일은 뒤로 미룬다.
    unsafe {
        let _ = PostMessageW(Some(s.hub.hwnd), WM_RELOAD, WPARAM(0), LPARAM(0));
    }
}
/// 고정 목록만 바뀐 경우. 화면을 새로 만들지 않고 움직임으로 반영한다.
fn edit_pins(f: impl FnOnce(&mut Vec<Pin>)) {
    let Some(s) = shell() else { return };
    f(s.cfg.borrow_mut().dock_pins.get_or_insert_default());
    s.cfg.borrow().save().log("설정 저장");
    s.sync(true);
}
fn pin_key(p: &Pin) -> String {
    key(&Identity::of_pin(p))
}
pub fn pin(e: &Entry) {
    let p = Pin { launch: e.launch.clone(), args: e.args.clone(), aumid: e.id.aumid.clone() };
    edit_pins(|v| v.push(p));
}
pub fn unpin(k: &str) {
    edit_pins(|v| v.retain(|p| pin_key(p) != k));
}
pub fn reorder(keys: &[String]) {
    edit_pins(|v| v.sort_by_key(|p| keys.iter().position(|k| *k == pin_key(p)).unwrap_or(usize::MAX)));
}
pub fn refresh() {
    if let Some(s) = shell() {
        s.sync(true);
    }
}
pub fn bars_dirty() {
    if let Some(s) = shell() {
        unsafe { SetTimer(Some(s.hub.hwnd), T_SYNC, 60, None) };
    }
}

pub fn click(e: &Entry) {
    let Some(s) = shell() else { return };
    let active = s.active.get();
    match e.windows.as_slice() {
        [] => apps::launch(&e.launch, &e.args),
        [w] if *w == active && !unsafe { IsIconic(*w) }.as_bool() => minimize(&[*w]),
        // 앞에 있는 앱을 다시 누르면 그 앱의 다음 창으로 넘어간다.
        w if w.contains(&active) => apps::activate(w[w.len() - 1]),
        w => apps::activate(w[0]),
    }
}
pub fn minimize(w: &[HWND]) {
    for h in w {
        let _ = unsafe { ShowWindowAsync(*h, SW_MINIMIZE) };
    }
}
pub fn minimize_others(e: &Entry) {
    if let Some(s) = shell() {
        for o in s.entries.borrow().iter().filter(|o| o.key != e.key) {
            minimize(&o.windows);
        }
    }
}
pub fn quit(w: &[HWND]) {
    for h in w {
        unsafe {
            let _ = PostMessageW(Some(*h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn active_entry() -> Option<Entry> {
    active_entry_of(&*shell()?)
}
pub fn active_window() -> Option<HWND> {
    let w = shell()?.active.get();
    apps::is_app_window(w).then_some(w)
}
pub fn half(w: HWND, left: bool) {
    use kit::windows::Win32::Graphics::Gdi::*;
    let Some(m) = Monitor::from(unsafe { MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) }) else { return };
    let half = (m.work.right - m.work.left) / 2;
    unsafe {
        let _ = ShowWindow(w, SW_RESTORE);
        let _ = SetWindowPos(w, None, m.work.left + if left { 0 } else { half }, m.work.top, half, m.work.bottom - m.work.top, SWP_NOZORDER | SWP_ASYNCWINDOWPOS);
    }
}
pub fn tray_click(hwnd: isize, uid: u32, right: bool, double: bool, at: POINT) {
    let Some(s) = shell() else { return };
    let icon = s.tray.icons().into_iter().find(|i| i.hwnd.0 as isize == hwnd && i.uid == uid);
    if let Some(i) = icon {
        i.click(right, double, at);
    }
}
pub fn nudge_volume(up: bool) {
    if let Some(s) = shell() {
        s.monitoring.nudge_volume(up);
    }
}
pub fn toggle_mute() {
    if let Some(s) = shell() {
        s.monitoring.toggle_mute();
    }
}
pub fn appbar(wp: WPARAM) {
    if let Some(s) = shell()
        && wp.0 as u32 == ABN_FULLSCREENAPP {
            s.check_fullscreen();
        }
}
pub fn open_settings(page: &str) {
    if let Ok(exe) = std::env::current_exe() {
        std::process::Command::new(exe).args(["--settings", page]).spawn().log("설정 열기");
    }
}
