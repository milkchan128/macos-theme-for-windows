//! 설정 앱. 셸과 다른 프로세스로 떠서, 닫으면 메모리를 모두 돌려준다.
use crate::ui::{Page, Tail, Ui, action, row};
use crate::{fonts, install, policy, shell, state, update, watchdog};
use kit::config::{Accent, Appearance, Config};
use kit::gfx::{Rgba, rect};
use kit::i18n::t;
use kit::icons::{self, Icon};
use kit::text::{Align, Weight, apple_family, style};
use kit::theme::Theme;
use kit::window::run_loop;
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use kit::{LogErr, image, motion};
use std::cell::{Cell, RefCell};
use std::process::Command;
use std::rc::Rc;
use std::sync::Mutex;

pub const CLASS: &str = "MacThemeSettings";
const WM_PAGE: u32 = WM_APP + 30;
/// 뒤에서 돌던 작업의 상태가 바뀌었다.
const WM_REFRESH: u32 = WM_APP + 31;

fn pages() -> [(&'static str, Icon, u32, &'static str); 8] {
    [
        ("general", Icon::Gear, 0x8E8E93, t("일반", "General")),
        ("appearance", Icon::Palette, 0x5E5CE6, t("모양", "Appearance")),
        ("dock", Icon::Dock, 0x0A7AFF, "Dock"),
        ("menubar", Icon::MenuBar, 0x32ADE6, t("메뉴 막대", "Menu Bar")),
        ("windows", Icon::Window, 0xFF9F0A, t("윈도우", "Windows")),
        ("fonts", Icon::Text, 0xF0603A, t("글꼴", "Fonts")),
        ("update", Icon::Update, 0x34C759, t("소프트웨어 업데이트", "Software Update")),
        ("about", Icon::Info, 0x7D7D82, t("정보", "About")),
    ]
}

thread_local! {
    static PAGE: Cell<usize> = const { Cell::new(0) };
    static AGAIN: Cell<bool> = const { Cell::new(false) };
    static THUMBS: RefCell<Vec<Option<(u32, u32, Vec<u8>)>>> = const { RefCell::new(vec![]) };
}

pub fn run(page: &str) -> i32 {
    let index = pages().iter().position(|p| p.0 == page);
    if let Ok(w) = unsafe { FindWindowW(&HSTRING::from(CLASS), None) } {
        unsafe {
            if let Some(i) = index {
                let _ = PostMessageW(Some(w), WM_PAGE, WPARAM(i), LPARAM(0));
            }
            if IsIconic(w).as_bool() {
                let _ = ShowWindow(w, SW_RESTORE);
            }
            let _ = SetForegroundWindow(w);
        }
        return 0;
    }
    PAGE.set(index.unwrap_or(0));
    let mut old: Option<Rc<Ui>> = None;
    loop {
        AGAIN.set(false);
        let Some(ui) = build().log("설정 창") else { return 1 };
        match &old {
            Some(o) => ui.take_place(o),
            None => ui.open(),
        }
        old = Some(ui);
        run_loop();
        if !AGAIN.get() {
            return 0;
        }
    }
}
/// 색이나 배율이 바뀌면 같은 자리에 창을 새로 만든다.
fn rebuild(ui: &Ui) {
    AGAIN.set(true);
    ui.close();
}

fn build() -> Result<Rc<Ui>> {
    let cfg = Config::load();
    motion::refresh(cfg.reduce_motion);
    let ui = Ui::new(CLASS, t("테마 설정", "Theme Settings"), 780.0, 560.0, Theme::load(&cfg), true)?;
    let items: Vec<_> = pages().iter().map(|p| (p.1, Rgba::hex(p.2), p.3)).collect();
    ui.sidebar(
        &items,
        PAGE.get(),
        action(|ui, v| {
            PAGE.set(v as usize);
            show(ui, true);
        }),
    )?;
    ui.on_message.replace(Some(Box::new(|ui, msg, wp, _| {
        match msg {
            WM_PAGE => {
                PAGE.set(wp.0.min(pages().len() - 1));
                rebuild(ui);
            }
            WM_REFRESH => show(ui, false),
            WM_SETTINGCHANGE if Theme::load(&Config::load()) != ui.theme => rebuild(ui),
            WM_DPICHANGED => rebuild(ui),
            _ => return false,
        }
        true
    })));
    show(&ui, false);
    Ok(ui)
}

fn show(ui: &Rc<Ui>, slide: bool) {
    let draw = || -> Result<()> {
        ui.replace_page(slide)?;
        let i = PAGE.get();
        let mut p = Page::new(ui, pages()[i].3)?;
        let c = Config::load();
        match i {
            0 => general(&mut p, &c),
            1 => appearance(&mut p, &c),
            2 => dock(&mut p, &c),
            3 => menubar(&mut p, &c),
            4 => windows(&mut p, &c),
            5 => font_page(&mut p),
            6 => update_page(&mut p, &c),
            _ => about(&mut p),
        }
    };
    draw().log("설정 페이지");
}

fn edit(f: impl FnOnce(&mut Config)) {
    // 셸이 고정 목록을 바꿨을 수 있으므로 저장 직전에 다시 읽는다.
    let mut c = Config::load();
    f(&mut c);
    c.save().log("설정 저장");
    if let Some(h) = watchdog::hub() {
        let _ = unsafe { PostMessageW(Some(h), shell::WM_RELOAD, WPARAM(0), LPARAM(0)) };
    }
}
fn flip(on: bool, set: fn(&mut Config, bool)) -> Tail {
    Tail::Toggle(on, action(move |_, v| edit(|c| set(c, v > 0.5))))
}
fn installed() -> bool {
    std::env::current_exe().is_ok_and(|e| e.starts_with(kit::paths::install_dir()))
}

/// 시간이 걸리는 일을 화면을 멈추지 않고 처리한 뒤 페이지를 새로 그린다.
fn background(ui: &Ui, f: impl FnOnce(&dyn Fn()) + Send + 'static) {
    let h = ui.window.hwnd.0 as isize;
    std::thread::spawn(move || {
        let refresh = move || {
            let _ = unsafe { PostMessageW(Some(HWND(h as _)), WM_REFRESH, WPARAM(0), LPARAM(0)) };
        };
        f(&refresh);
        refresh();
    });
}

fn general(p: &mut Page, c: &Config) -> Result<()> {
    p.group(vec![
        row(
            t("테마 사용", "Use Theme"),
            Tail::Toggle(
                watchdog::hub().is_some(),
                action(|ui, v| {
                    let on = v > 0.5;
                    background(ui, move |_| if on { watchdog::launch() } else { update::stop_shell() })
                }),
            ),
        )
        .note(t("끄면 Windows 기본 작업 표시줄로 바로 돌아갑니다.", "Turn off to return to the standard Windows taskbar right away.")),
        row(t("로그인할 때 자동으로 시작", "Start at Login"), flip(c.autostart, |c, v| c.autostart = v)),
        row(t("동작 줄이기", "Reduce Motion"), flip(c.reduce_motion, |c, v| c.reduce_motion = v))
            .note(t("Windows 애니메이션 효과를 끄거나 배터리 절약 모드를 켜면 자동으로 줄어듭니다.", "Also applies when Windows animations are off or battery saver is on.")),
    ])?;
    p.group(vec![
        row(t("긴급 해제", "Emergency Release"), Tail::Value("Ctrl + Alt + Shift + F12".into()))
            .note(t("화면에 문제가 생기면 누르세요. 기본 작업 표시줄이 돌아오고, 다시 누르면 테마가 켜집니다.", "Press if something looks wrong. The standard taskbar returns; press again to turn the theme back on.")),
    ])?;
    if installed() {
        p.group(vec![
            row(
                t("테마 제거", "Remove Theme"),
                Tail::Button(
                    t("제거…", "Remove…").into(),
                    action(|ui, _| {
                        Command::new(install::exe()).arg("--uninstall").spawn().log("제거 화면");
                        ui.close();
                    }),
                ),
            )
            .note(t("배경화면, 글꼴, 작업 표시줄을 설치하기 전으로 되돌립니다.", "Restores your wallpaper, fonts and taskbar to how they were.")),
        ])?;
    }
    Ok(())
}

fn appearance(p: &mut Page, c: &Config) -> Result<()> {
    let modes = [Appearance::Auto, Appearance::Light, Appearance::Dark];
    let colors = Accent::ALL.iter().map(|a| a.color(p.ui.theme.dark)).collect();
    p.group(vec![
        row(
            t("화면 모드", "Appearance"),
            Tail::Segments(
                vec![t("자동", "Auto"), t("라이트", "Light"), t("다크", "Dark")],
                modes.iter().position(|m| *m == c.appearance).unwrap_or(0),
                action(move |ui, v| {
                    let m = modes[v as usize];
                    edit(|c| c.appearance = m);
                    state::set_appearance(m);
                    rebuild(ui);
                }),
            ),
        )
        .note(t("라이트와 다크는 Windows 앱에도 함께 적용됩니다.", "Light and Dark also apply to Windows apps.")),
        row(
            t("강조 색상", "Accent Color"),
            Tail::Swatches(
                colors,
                Accent::ALL.iter().position(|a| *a == c.accent).unwrap_or(0),
                action(|ui, v| {
                    edit(|c| c.accent = Accent::ALL[v as usize]);
                    rebuild(ui);
                }),
            ),
        ),
        row(
            "Liquid Glass",
            Tail::Slider { value: c.glass_tint, range: (0.0, 1.0, 0.0), ends: (t("투명", "Clear"), t("불투명", "Tinted")), act: action(|_, v| edit(|c| c.glass_tint = v)) },
        ),
    ])?;
    p.heading(t("배경화면", "Wallpaper"))?;
    let names = [t("석양", "Sunset"), t("밤", "Night"), t("지층", "Strata"), t("원래 배경화면", "Original")];
    let now = state::wallpaper_index();
    let (gap, w) = (14.0, (p.w - 14.0 * 3.0) / 4.0);
    let h = (w * 0.6).round();
    let fill = p.ui.theme.fill();
    p.ui.gallery(
        p.x,
        p.y + 4.0,
        (w, h),
        gap,
        &names,
        now,
        |i, k, w, h| match thumb(i, (w * k.scale) as u32, (h * k.scale) as u32) {
            Some((pw, ph, px)) => {
                k.draw_bitmap(&k.bitmap(&px, pw, ph)?, rect(0.0, 0.0, w, h));
                Ok(())
            }
            None => {
                k.fill_round(rect(0.0, 0.0, w, h), 0.0, fill)?;
                k.svg(&Icon::Palette.svg(Rgba::hexa(0x808080, 0.8)), 24.0, (w / 2.0 - 11.0, h / 2.0 - 11.0), 22.0)
            }
        },
        action(|_, v| state::set_wallpaper(v as usize, kit::paths::exe_dir())),
    )
}
/// 4K 그림을 매번 풀지 않도록 줄인 그림을 창이 떠 있는 동안만 들고 있는다.
fn thumb(i: usize, w: u32, h: u32) -> Option<(u32, u32, Vec<u8>)> {
    if i >= state::WALLPAPERS.len() {
        return None;
    }
    THUMBS.with_borrow_mut(|v| {
        v.resize(state::WALLPAPERS.len(), None);
        if v[i].as_ref().is_none_or(|x| (x.0, x.1) != (w, h)) {
            v[i] = image::cover(&state::wallpaper_file(i), w, h).log("배경화면 미리 보기").map(|px| (w, h, px));
        }
        v[i].clone()
    })
}

fn dock(p: &mut Page, c: &Config) -> Result<()> {
    let ends = (t("작게", "Small"), t("크게", "Large"));
    p.group(vec![
        row(t("크기", "Size"), Tail::Slider { value: c.dock_size, range: (32.0, 96.0, 1.0), ends, act: action(|_, v| edit(|c| c.dock_size = v)) }),
        row(t("확대", "Magnification"), flip(c.dock_magnify, |c, v| c.dock_magnify = v)),
        row(t("확대 크기", "Magnified Size"), Tail::Slider { value: c.dock_magnify_size, range: (40.0, 128.0, 1.0), ends, act: action(|_, v| edit(|c| c.dock_magnify_size = v)) }),
    ])?;
    p.group(vec![
        row(t("자동으로 가리기", "Automatically Hide the Dock"), flip(c.dock_autohide, |c, v| c.dock_autohide = v))
            .note(t("마우스를 화면 아래 끝으로 옮기면 다시 나타납니다.", "Move the pointer to the bottom edge to show it again.")),
        row(t("모든 모니터에 표시", "Show on All Displays"), flip(c.dock_all_monitors, |c, v| c.dock_all_monitors = v)),
    ])?;
    p.note(t("앱을 Dock에 고정하려면 실행 중인 앱을 마우스 오른쪽 단추로 누르세요.", "To keep an app in the Dock, right-click it while it is running."))
}

fn menubar(p: &mut Page, c: &Config) -> Result<()> {
    p.group(vec![
        row(t("날짜 표시", "Show Date"), flip(c.menubar_date, |c, v| c.menubar_date = v)),
        row(t("초 표시", "Show Seconds"), flip(c.menubar_seconds, |c, v| c.menubar_seconds = v))
            .note(t("매초 화면을 갱신하므로 전력을 조금 더 씁니다.", "Updates every second and uses slightly more power.")),
        row(t("배터리 잔량 표시", "Show Battery Percentage"), flip(c.menubar_battery_percent, |c, v| c.menubar_battery_percent = v)),
        row(t("알림을 오른쪽 위에 표시", "Show Notifications at Top Right"), flip(c.banners_top, |c, v| c.banners_top = v)),
    ])?;
    p.note(t("시계는 PC의 시간대와 관계없이 한국 시간으로 표시됩니다.", "The clock always shows Korean time, whatever time zone your PC uses."))
}

fn windows(p: &mut Page, c: &Config) -> Result<()> {
    let r = row(t("신호등 단추", "Traffic Light Buttons"), if policy::verified() { flip(c.titlebars, |c, v| c.titlebars = v) } else { Tail::Value(t("지원하지 않는 Windows 버전", "Unsupported Windows version").into()) });
    let e = if policy::verified() { flip(c.explorer, |c, v| c.explorer = v) } else { Tail::Value(t("지원하지 않는 Windows 버전", "Unsupported Windows version").into()) };
    p.group(vec![r.note(t(
        "Windows 기본 제목 표시줄을 쓰는 앱에 적용됩니다. 게임, 백신, 금융 보안 프로그램에는 적용하지 않습니다.",
        "Applies to apps that use the standard Windows title bar. Games, antivirus and banking security software are left alone.",
    )), row(t("파일 탐색기 꾸미기", "Style File Explorer"), e)])?;
    p.heading(t("적용하지 않을 앱", "Excluded Apps"))?;
    let mut rows: Vec<_> = c
        .titlebar_exclude
        .iter()
        .take(6)
        .map(|x| {
            let name = x.clone();
            row(
                x,
                Tail::Button(
                    t("빼기", "Remove").into(),
                    action(move |ui, _| {
                        edit(|c| c.titlebar_exclude.retain(|n| *n != name));
                        show(ui, false);
                    }),
                ),
            )
        })
        .collect();
    rows.push(row(
        if rows.is_empty() { t("추가한 앱이 없습니다", "No apps added") } else { t("다른 앱", "Another app") },
        Tail::Button(
            t("앱 추가…", "Add App…").into(),
            action(|ui, _| {
                if let Some(f) = pick_exe(ui.window.hwnd) {
                    edit(|c| {
                        if !c.titlebar_exclude.iter().any(|x| x.eq_ignore_ascii_case(&f)) {
                            c.titlebar_exclude.push(f);
                        }
                    });
                }
                show(ui, false);
            }),
        ),
    ));
    p.group(rows)?;
    p.note(t(
        "안티치트가 실행되는 게임을 하는 동안에는 새로 연 창에도 적용하지 않습니다. Dock에서 앱을 오른쪽 단추로 눌러 끌 수도 있습니다.",
        "While a game with anti-cheat is running, newly opened windows are left alone too. You can also right-click an app in the Dock.",
    ))
}
fn pick_exe(owner: HWND) -> Option<String> {
    use kit::windows::Win32::System::Com::*;
    use kit::windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use kit::windows::Win32::UI::Shell::*;
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let name = HSTRING::from(t("프로그램", "Programs"));
        d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: w!("*.exe") }]).ok()?;
        d.Show(Some(owner)).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        std::path::Path::new(&s?).file_name().map(|n| n.to_string_lossy().into_owned())
    }
}

struct FontState {
    busy: bool,
    restart: bool,
    error: Option<String>,
}
static FONTS: Mutex<FontState> = Mutex::new(FontState { busy: false, restart: false, error: None });

fn font_page(p: &mut Page) -> Result<()> {
    let name = if apple_family().is_some() { "Apple SD Gothic Neo" } else { "Pretendard" };
    p.group(vec![row(t("화면 글꼴", "Interface Font"), Tail::Value(name.into())).note(t(
        "이 PC에 Apple SD Gothic Neo가 설치되어 있으면 그 글꼴을, 없으면 함께 설치된 Pretendard를 씁니다.",
        "Uses Apple SD Gothic Neo if it is installed on this PC, otherwise the bundled Pretendard.",
    ))])?;
    let s = FONTS.lock().unwrap();
    let tail = if s.busy {
        Tail::Value(t("바꾸는 중…", "Changing…").into())
    } else if !installed() {
        Tail::Value(t("설치한 뒤에 쓸 수 있습니다", "Available after installation").into())
    } else {
        Tail::Toggle(
            fonts::applied(),
            action(|ui, v| {
                FONTS.lock().unwrap().busy = true;
                let arg = if v > 0.5 { "on" } else { "off" };
                background(ui, move |refresh| {
                    refresh();
                    let r = install::elevate(&["--fonts", arg]);
                    let mut s = FONTS.lock().unwrap();
                    s.busy = false;
                    s.restart |= r.is_ok();
                    s.error = r.err();
                });
            }),
        )
    };
    p.group(vec![row(t("Windows 전체에 적용", "Apply Across Windows"), tail).note(t(
        "Windows와 앱이 쓰는 Segoe UI와 맑은 고딕을 위 글꼴로 바꿉니다. 끄면 원래 글꼴로 돌아갑니다.",
        "Replaces Segoe UI and Malgun Gothic used by Windows and apps. Turn off to restore them.",
    ))])?;
    if s.restart {
        p.group(vec![row(t("다시 시작하면 적용됩니다", "Restart to Apply"), Tail::Button(t("지금 다시 시작", "Restart Now").into(), action(|_, _| install::restart_windows())))])?;
    }
    match &s.error {
        Some(e) => p.note(e),
        None => Ok(()),
    }
}

#[derive(Clone)]
enum Check {
    Idle,
    Busy(u32),
    Latest,
    Failed(String),
}
static CHECK: Mutex<Check> = Mutex::new(Check::Idle);

fn update_page(p: &mut Page, c: &Config) -> Result<()> {
    let now = CHECK.lock().unwrap().clone();
    let staged = update::staged();
    let check = Tail::Button(
        t("지금 확인", "Check Now").into(),
        action(|ui, _| {
            *CHECK.lock().unwrap() = Check::Busy(0);
            background(ui, |refresh| {
                refresh();
                let r = update::check().and_then(|r| match r {
                    Some(r) => {
                        let mut last = 0;
                        update::download(&r, |v| {
                            let n = (v * 100.0) as u32;
                            if n >= last + 5 {
                                last = n;
                                *CHECK.lock().unwrap() = Check::Busy(n);
                                refresh();
                            }
                        })
                        .map(|_| Check::Idle)
                    }
                    None => Ok(Check::Latest),
                });
                *CHECK.lock().unwrap() = r.unwrap_or_else(Check::Failed);
            });
        }),
    );
    let (title, note, tail) = match (&now, staged) {
        (Check::Busy(0), _) => (t("확인하는 중…", "Checking…").to_string(), None, Tail::Value(String::new())),
        (Check::Busy(n), _) => (t("내려받는 중…", "Downloading…").to_string(), None, Tail::Value(format!("{n}%"))),
        (_, Some(v)) => (
            if kit::i18n::korean() { format!("새 버전 {v}을(를) 설치할 준비가 되었습니다") } else { format!("Version {v} is ready to install") },
            Some(t("잠깐 Dock이 사라졌다가 새 버전으로 다시 나타납니다.", "The Dock disappears briefly and comes back updated.")),
            Tail::Button(
                t("지금 업데이트", "Update Now").into(),
                action(|ui, _| {
                    Command::new(install::exe()).arg("--finish-update").spawn().log("업데이트");
                    ui.close();
                }),
            ),
        ),
        (Check::Latest, _) => (t("최신 버전입니다", "You’re up to date").to_string(), None, check),
        (Check::Failed(_), _) => (
            t("업데이트를 확인하지 못했습니다", "Couldn’t check for updates").to_string(),
            Some(t("인터넷 연결을 확인하고 다시 시도해 주세요.", "Check your internet connection and try again.")),
            check,
        ),
        (Check::Idle, _) => (format!("macos-theme-for-windows {}", install::VERSION), None, check),
    };
    if let Check::Failed(e) = &now {
        kit::log(&format!("업데이트 확인 실패: {e}"));
    }
    let mut r = row(&title, tail);
    if let Some(n) = note {
        r = r.note(n);
    }
    p.group(vec![r])?;
    p.group(vec![
        row(t("자동 업데이트", "Automatic Updates"), flip(c.auto_update, |c, v| c.auto_update = v)).note(t(
            "하루에 한 번 확인해 미리 받아 두고, 다음에 로그인할 때 설치합니다.",
            "Checks once a day, downloads in the background and installs at your next login.",
        )),
    ])
}

fn about(p: &mut Page) -> Result<()> {
    let (x, w, th) = (p.x, p.w, p.ui.theme);
    p.ui.paint(x + (w - 88.0) / 2.0, p.y + 14.0, 88.0, 88.0, |c| icons::tile(c, 1.0, 1.0, 86.0))?;
    p.ui.text("macos-theme-for-windows", style(20.0, Weight::Bold, th.text()), x, p.y + 118.0, w, Align::Center, false)?;
    let v = format!("{} {} · MLKC-STUDIO", t("버전", "Version"), install::VERSION);
    p.ui.text(&v, style(13.0, Weight::Regular, th.text2()), x, p.y + 148.0, w, Align::Center, false)?;
    p.y += 188.0;
    p.group(vec![
        row(t("소스 코드와 문제 제보", "Source Code and Issues"), Tail::Button("GitHub".into(), action(|_, _| crate::apps::launch(update::REPO, "")))),
        row(
            t("오픈 소스 라이선스", "Open Source Licenses"),
            Tail::Button(t("보기", "View").into(), action(|_, _| crate::apps::launch("notepad.exe", &format!("\"{}\"", kit::paths::exe_dir().join("THIRD-PARTY.md").display())))),
        ),
    ])?;
    p.note(t(
        "MLKC-STUDIO가 만든 비공식 테마입니다. Apple Inc. 또는 Microsoft와 관련이 없으며, 두 회사의 글꼴·아이콘·배경화면을 포함하지 않습니다.",
        "An unofficial theme by MLKC-STUDIO. Not affiliated with Apple Inc. or Microsoft, and it contains none of their fonts, icons or wallpapers.",
    ))
}
