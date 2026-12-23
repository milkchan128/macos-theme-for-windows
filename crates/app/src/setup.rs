//! 설치와 제거 화면. 화면은 일반 권한으로 돌고, 권한이 필요한 일만 별도 프로세스에 맡긴다.
use crate::ui::{Page, Tail, Ui, action, row};
use crate::{fonts, install, state, update, watchdog};
use kit::config::Config;
use kit::gfx::{Rgba, rect};
use kit::i18n::t;
use kit::icons;
use kit::paths::{config_dir, install_dir, local_dir};
use kit::text::{Align, Weight, measure, set_font_data, style};
use kit::theme::Theme;
use kit::window::run_loop;
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::System::Com::*;
use kit::windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use kit::{LogErr, archive, image, motion, reg};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Mutex;

const CLASS: &str = "MacThemeSetup";
const W: f32 = 560.0;
const H: f32 = 660.0;
const HERO: f32 = 236.0;
const WM_DONE: u32 = WM_APP + 21;

#[derive(Clone, Copy)]
struct Options {
    fonts: bool,
    wallpaper: bool,
    autostart: bool,
}
thread_local! {
    static OPTIONS: Cell<Options> = const { Cell::new(Options { fonts: true, wallpaper: true, autostart: true }) };
    static PROGRESS: RefCell<Option<Box<dyn Fn(f32, usize)>>> = const { RefCell::new(None) };
    static WIPE: Cell<bool> = const { Cell::new(false) };
}
static RESULT: Mutex<Option<String>> = Mutex::new(None);

/// 설치 묶음이 붙어 있는 실행 파일인지.
pub fn is_setup() -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let read = || -> std::io::Result<Vec<u8>> {
        let mut f = std::fs::File::open(std::env::current_exe()?)?;
        f.seek(SeekFrom::End(-8))?;
        let mut b = vec![];
        f.read_to_end(&mut b)?;
        Ok(b)
    };
    read().is_ok_and(|b| b == archive::MAGIC)
}

/// 지원하지 않는 PC라면 이유를 돌려준다.
fn unsupported() -> Option<&'static str> {
    let build: u32 = reg::string(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber").and_then(|s| s.parse().ok()).unwrap_or(0);
    let arch = reg::string(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment", "PROCESSOR_ARCHITECTURE");
    if build < 26100 {
        Some(t("Windows 11 24H2 이상이 필요합니다.", "Windows 11 version 24H2 or later is required."))
    } else if arch.is_some_and(|a| a != "AMD64") {
        Some(t("x64 PC에서만 사용할 수 있습니다.", "This theme only runs on x64 PCs."))
    } else {
        None
    }
}

/// 설치나 제거 창이 이미 있으면 그 창을 앞으로 가져온다.
fn already_open() -> bool {
    let Ok(w) = (unsafe { FindWindowW(&HSTRING::from(CLASS), None) }) else { return false };
    unsafe {
        let _ = ShowWindow(w, SW_RESTORE);
        let _ = SetForegroundWindow(w);
    }
    true
}
fn window(title: &str) -> Result<Rc<Ui>> {
    motion::refresh(false);
    let ui = Ui::new(CLASS, title, W, H, Theme::load(&Config::default()), false)?;
    let base = ui.theme.window();
    ui.backdrop(0.0, 0.0, W, HERO, |c| {
        let (w, h) = ((W * c.scale) as u32, (HERO * c.scale) as u32);
        let px = image::cover_bytes(include_bytes!("../../../assets/hero.jpg"), w, h)?;
        c.draw_bitmap(&c.bitmap(&px, w, h)?, rect(0.0, 0.0, W, HERO));
        let fade = c.gradient((0.0, HERO - 70.0), (0.0, HERO), &[(0.0, base.alpha(0.0)), (1.0, base)])?;
        unsafe { c.dc.FillRectangle(&rect(0.0, HERO - 70.0, W, 71.0), &fade) };
        Ok(())
    })?;
    ui.backdrop((W - 96.0) / 2.0, HERO - 74.0, 96.0, 96.0, |c| icons::tile(c, 1.0, 1.0, 94.0))?;
    Ok(ui)
}
fn heading(ui: &Ui, title: &str, body: &str) -> Result<f32> {
    let th = ui.theme;
    ui.text(title, style(24.0, Weight::Bold, th.text()), 40.0, HERO + 40.0, W - 80.0, Align::Center, false)?;
    let h = ui.text(body, style(13.5, Weight::Regular, th.text2()), 60.0, HERO + 78.0, W - 120.0, Align::Center, true)?;
    Ok(HERO + 78.0 + h + 24.0)
}
/// 아래쪽 가운데에 단추를 나란히 놓는다. 마지막 단추가 기본 동작이다.
fn buttons(ui: &Ui, list: Vec<(&str, crate::ui::Action)>) -> Result<()> {
    let st = style(14.0, Weight::Medium, Rgba::hex(0));
    let widths: Vec<f32> = list.iter().map(|b| (measure(b.0, st, 300.0, false).0 + 52.0).max(132.0)).collect();
    let mut x = (W - widths.iter().sum::<f32>() - 12.0 * (widths.len() as f32 - 1.0)) / 2.0;
    let last = list.len() - 1;
    for (i, (s, a)) in list.into_iter().enumerate() {
        ui.button(s, x, H - 74.0, widths[i], 38.0, i == last, a)?;
        x += widths[i] + 12.0;
    }
    Ok(())
}
fn close() -> crate::ui::Action {
    action(|ui, _| ui.close())
}

fn progress_page(ui: &Rc<Ui>, title: &str, steps: [&'static str; 5]) -> Result<()> {
    ui.locked.set(true);
    ui.replace_page(true)?;
    let y = heading(ui, title, t("잠시만 기다려 주세요.", "This will only take a moment."))? + 30.0;
    let bar = ui.progress(110.0, y, W - 220.0)?;
    let line = ui.live_text(style(12.5, Weight::Regular, ui.theme.text2()), 60.0, y + 20.0, W - 120.0, Align::Center)?;
    line(steps[0]);
    let now = Cell::new(0);
    PROGRESS.set(Some(Box::new(move |v, i| {
        bar(v);
        if i < steps.len() && now.replace(i) != i {
            line(steps[i]);
        }
    })));
    Ok(())
}
/// 관리자 작업을 끝까지 기다리고, 성공하면 사용자 권한으로 할 일까지 마친 뒤 화면에 알린다.
fn elevated(ui: &Ui, args: Vec<String>, after: impl FnOnce() + Send + 'static) {
    let h = ui.window.hwnd.0 as isize;
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        }
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let r = install::elevate(&args);
        if r.is_ok() {
            after();
        }
        *RESULT.lock().unwrap() = r.err();
        let _ = unsafe { PostMessageW(Some(HWND(h as _)), WM_DONE, WPARAM(0), LPARAM(0)) };
    });
}
fn listen(ui: &Rc<Ui>, done: impl Fn(&Rc<Ui>, Option<String>) -> Result<()> + 'static) {
    ui.on_message.replace(Some(Box::new(move |ui, msg, wp, lp| {
        match msg {
            install::WM_PROGRESS => PROGRESS.with_borrow(|p| p.iter().for_each(|f| f(wp.0 as f32 / 100.0, lp.0 as usize))),
            WM_DONE => {
                ui.locked.set(false);
                let e = RESULT.lock().unwrap().take();
                done(ui, e).log("완료 화면");
            }
            _ => return false,
        }
        true
    })));
}
fn failed(ui: &Rc<Ui>, title: &str, why: &str, retry: crate::ui::Action) -> Result<()> {
    ui.replace_page(true)?;
    heading(ui, title, why)?;
    buttons(ui, vec![(t("닫기", "Close"), close()), (t("다시 시도", "Try Again"), retry)])
}

// ── 설치 ──

pub fn install() -> i32 {
    if already_open() {
        return 0;
    }
    if let Some(files) = install::own_bytes().ok().and_then(|b| archive::read(&b).ok()) {
        set_font_data(files.into_iter().filter(|f| f.0.ends_with(".otf")).map(|f| f.1).collect());
    }
    let Some(ui) = window(t("macos-theme-for-windows 설치", "Install macos-theme-for-windows")).log("설치 창") else { return 1 };
    listen(&ui, installed);
    welcome(&ui).log("설치 화면");
    ui.open();
    run_loop();
    0
}

fn welcome(ui: &Rc<Ui>) -> Result<()> {
    ui.replace_page(false)?;
    if let Some(why) = unsupported() {
        heading(ui, t("이 PC에는 설치할 수 없습니다", "This PC Isn’t Supported"), why)?;
        return buttons(ui, vec![(t("닫기", "Close"), close())]);
    }
    let y = heading(
        ui,
        "macos-theme-for-windows",
        t("Windows를 Golden Gate 스타일로 바꿉니다. 언제든 설치 전 상태로 되돌릴 수 있습니다.", "Give Windows the Golden Gate look. You can restore everything at any time."),
    )?;
    let o = OPTIONS.get();
    let pick = |on: bool, set: fn(&mut Options, bool)| {
        Tail::Toggle(
            on,
            action(move |_, v| {
                let mut o = OPTIONS.get();
                set(&mut o, v > 0.5);
                OPTIONS.set(o);
            }),
        )
    };
    let mut p = Page { ui, x: 48.0, w: W - 96.0, y };
    p.group(vec![
        row(t("시스템 글꼴 바꾸기", "Replace System Font"), pick(o.fonts, |o, v| o.fonts = v)).note(t("다시 시작해야 적용됩니다.", "Requires a restart.")),
        row(t("배경화면 바꾸기", "Change Wallpaper"), pick(o.wallpaper, |o, v| o.wallpaper = v)),
        row(t("로그인할 때 자동으로 시작", "Start at Login"), pick(o.autostart, |o, v| o.autostart = v)),
    ])?;
    ui.text(
        t("비공식 테마이며 Apple Inc.와 관련이 없습니다.", "Unofficial. Not affiliated with Apple Inc."),
        style(11.0, Weight::Regular, ui.theme.text2()),
        40.0,
        H - 28.0,
        W - 80.0,
        Align::Center,
        false,
    )?;
    buttons(ui, vec![(t("취소", "Cancel"), close()), (t("설치", "Install"), action(|ui, _| begin_install(ui)))])
}

fn begin_install(ui: &Rc<Ui>) {
    progress_page(
        ui,
        t("설치하는 중", "Installing"),
        [
            t("관리자 권한을 확인하는 중…", "Waiting for permission…"),
            t("파일을 복사하는 중…", "Copying files…"),
            t("자동 시작을 등록하는 중…", "Setting up startup…"),
            t("글꼴을 준비하는 중…", "Preparing fonts…"),
            t("마무리하는 중…", "Finishing up…"),
        ],
    )
    .log("진행 화면");
    let hwnd = (ui.window.hwnd.0 as isize).to_string();
    let o = OPTIONS.get();
    elevated(ui, vec!["--install-machine".into(), hwnd, install::user_sid(), (o.fonts as u8).to_string()], move || {
        let mut c = Config::load();
        c.autostart = o.autostart;
        c.save().log("설정 저장");
        if o.wallpaper {
            state::set_wallpaper(0, install_dir());
        }
        state::set_flag(state::FIRST_RUN, true);
    });
}

fn installed(ui: &Rc<Ui>, error: Option<String>) -> Result<()> {
    if let Some(e) = error {
        return failed(ui, t("설치하지 못했습니다", "Installation Failed"), &e, action(|ui, _| begin_install(ui)));
    }
    ui.replace_page(true)?;
    let start = action(|ui, _| {
        update::stop_shell();
        install::launch_as_user();
        ui.close();
    });
    if OPTIONS.get().fonts {
        heading(
            ui,
            t("거의 다 되었습니다", "Almost Done"),
            t("다시 시작하면 글꼴까지 모두 적용되고 설정 화면이 열립니다. 저장하지 않은 작업이 있으면 먼저 저장해 주세요.", "Restart to finish applying the fonts. Settings will open afterwards. Save any open work first."),
        )?;
        return buttons(
            ui,
            vec![
                (t("나중에", "Later"), start),
                (
                    t("지금 다시 시작", "Restart Now"),
                    action(|ui, _| {
                        install::restart_windows();
                        ui.close();
                    }),
                ),
            ],
        );
    }
    heading(ui, t("설치를 마쳤습니다", "All Set"), t("Dock 왼쪽 위 로고 메뉴에서 설정을 열 수 있습니다.", "Open Settings any time from the logo menu at the top left."))?;
    buttons(ui, vec![(t("시작하기", "Get Started"), start)])
}

// ── 제거 ──

pub fn uninstall() -> i32 {
    if already_open() {
        return 0;
    }
    // 제거하는 동안 글꼴 파일이 지워지면 화면이 더 그려지지 않으므로 미리 메모리에 올려 둔다.
    let files = std::fs::read_dir(kit::paths::exe_dir().join("fonts")).into_iter().flatten().flatten();
    set_font_data(files.filter(|e| e.path().extension().is_some_and(|x| x == "otf")).filter_map(|e| std::fs::read(e.path()).ok()).collect());
    let Some(ui) = window(t("macos-theme-for-windows 제거", "Remove macos-theme-for-windows")).log("제거 창") else { return 1 };
    let had_fonts = fonts::applied();
    listen(&ui, move |ui, e| removed(ui, e, had_fonts));
    let draw = || -> Result<()> {
        ui.replace_page(false)?;
        heading(
            &ui,
            t("테마를 제거할까요?", "Remove the Theme?"),
            t("작업 표시줄, 배경화면, 글꼴이 설치하기 전으로 돌아갑니다. Dock에 고정한 앱과 설정은 지워집니다.", "Your taskbar, wallpaper and fonts go back to how they were. Dock pins and settings are deleted."),
        )?;
        buttons(&ui, vec![(t("취소", "Cancel"), close()), (t("제거", "Remove"), action(|ui, _| begin_uninstall(ui)))])
    };
    draw().log("제거 화면");
    ui.open();
    run_loop();
    if WIPE.get() {
        // 로그를 쓰면 폴더가 다시 생기므로 가장 마지막에 지운다.
        let _ = std::fs::remove_dir_all(config_dir());
        let _ = std::fs::remove_dir_all(local_dir());
    }
    0
}
fn begin_uninstall(ui: &Rc<Ui>) {
    if let Ok(w) = unsafe { FindWindowW(&HSTRING::from(crate::settings::CLASS), None) } {
        let _ = unsafe { PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
    progress_page(
        ui,
        t("되돌리는 중", "Restoring"),
        [
            t("관리자 권한을 확인하는 중…", "Waiting for permission…"),
            t("글꼴을 되돌리는 중…", "Restoring fonts…"),
            t("자동 시작을 지우는 중…", "Removing startup…"),
            t("파일을 지우는 중…", "Deleting files…"),
            t("마무리하는 중…", "Finishing up…"),
        ],
    )
    .log("진행 화면");
    elevated(ui, vec!["--uninstall-machine".into(), (ui.window.hwnd.0 as isize).to_string()], || {
        update::stop_shell();
        watchdog::stop_idle();
        state::set_wallpaper(usize::MAX, install_dir());
        state::set_appearance(kit::config::Appearance::Auto);
    });
}
fn removed(ui: &Rc<Ui>, error: Option<String>, had_fonts: bool) -> Result<()> {
    if let Some(e) = error {
        return failed(ui, t("제거하지 못했습니다", "Couldn’t Remove the Theme"), &e, action(|ui, _| begin_uninstall(ui)));
    }
    WIPE.set(true);
    ui.replace_page(true)?;
    if had_fonts {
        heading(ui, t("제거했습니다", "Theme Removed"), t("다시 시작하면 글꼴까지 원래대로 돌아옵니다.", "Restart to finish restoring your fonts."))?;
        let restart = action(|ui, _| {
            install::restart_windows();
            ui.close();
        });
        return buttons(ui, vec![(t("나중에", "Later"), close()), (t("지금 다시 시작", "Restart Now"), restart)]);
    }
    heading(ui, t("제거했습니다", "Theme Removed"), t("Windows가 설치 전 상태로 돌아왔습니다.", "Windows is back to how it was."))?;
    buttons(ui, vec![(t("닫기", "Close"), close())])
}
