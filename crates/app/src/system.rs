//! 제어 센터와 알림 센터가 보여 주는 Windows 상태. 패널이 열려 있는 동안만 별도 스레드에서 읽고 쓴다.
use crate::shell;
use kit::windows::ApplicationModel::AppInfo;
use kit::windows::Devices::Radios::{Radio, RadioKind, RadioState};
use kit::windows::Media::Control::*;
use kit::windows::Networking::Connectivity::NetworkInformation;
use kit::windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use kit::windows::UI::Notifications::Management::*;
use kit::windows::UI::Notifications::*;
use kit::windows::Win32::Devices::Display::*;
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::Graphics::Gdi::*;
use kit::windows::Win32::System::Com::*;
use kit::windows::Win32::System::Variant::VARIANT;
use kit::windows::Win32::System::Wmi::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use kit::{LogErr, image};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// 앨범 그림 한 변(픽셀)
pub const ART: u32 = 128;

#[derive(Clone, PartialEq, Default)]
pub struct Media {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub art: Option<Arc<Vec<u8>>>,
}
#[derive(Clone, PartialEq, Default, Debug)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub aumid: String,
    pub title: String,
    pub body: String,
    /// 유닉스 초
    pub at: i64,
}
#[derive(Clone, PartialEq, Default)]
pub struct Data {
    pub ready: bool,
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    pub network: String,
    pub quiet: Option<bool>,
    pub brightness: Option<f32>,
    pub media: Option<Media>,
    /// None이면 Windows가 알림 접근을 막았다.
    pub notes: Option<Vec<Note>>,
}
#[derive(Clone, PartialEq, Debug)]
pub enum Cmd {
    Wifi(bool),
    Bluetooth(bool),
    Quiet(bool),
    Brightness(f32),
    Previous,
    Toggle,
    Next,
    Dismiss(u32),
    Clear,
}

static DATA: Mutex<Option<Data>> = Mutex::new(None);
pub fn data() -> Data {
    DATA.lock().map(|d| d.clone().unwrap_or_default()).unwrap_or_default()
}

/// 돌려받은 송신기를 버리면 스레드가 끝난다.
pub fn watch(hub: HWND, notes: bool) -> Sender<Cmd> {
    let (tx, rx) = channel();
    #[cfg(debug_assertions)]
    if let Some(d) = crate::preview::data() {
        *DATA.lock().unwrap() = Some(d);
        return tx;
    }
    let hub = hub.0 as isize;
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        run(hub, notes, rx);
        unsafe { CoUninitialize() };
    });
    tx
}

fn run(hub: isize, notes: bool, rx: Receiver<Cmd>) {
    let mut screen = if notes { None } else { Screen::find() };
    let mut art = Default::default();
    let mut last = Data::default();
    loop {
        let mut d = Data { ready: true, ..Default::default() };
        if notes {
            d.notes = read_notes().log("알림 읽기").flatten();
        } else {
            d.wifi = radio(RadioKind::WiFi).and_then(|r| r.State().ok()).map(|s| s == RadioState::On);
            d.bluetooth = radio(RadioKind::Bluetooth).and_then(|r| r.State().ok()).map(|s| s == RadioState::On);
            d.network = NetworkInformation::GetInternetConnectionProfile().and_then(|p| p.ProfileName()).map(|s| s.to_string_lossy()).unwrap_or_default();
            d.quiet = quiet().ok();
            d.brightness = screen.as_ref().map(|s| s.value);
            d.media = media(&mut art).ok();
        }
        if d != last {
            last = d.clone();
            if let Ok(mut s) = DATA.lock() {
                *s = Some(d);
            }
            unsafe {
                let _ = PostMessageW(Some(HWND(hub as _)), shell::WM_PANEL, WPARAM(0), LPARAM(0));
            }
        }
        let first = match rx.recv_timeout(Duration::from_millis(1000)) {
            Ok(c) => c,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // 슬라이더를 끌면 밝기 명령이 몰려오므로 마지막 것만 남긴다.
        let mut cmds = vec![first];
        for c in rx.try_iter() {
            if let (Some(Cmd::Brightness(a)), Cmd::Brightness(b)) = (cmds.last_mut(), &c) {
                *a = *b;
            } else {
                cmds.push(c);
            }
        }
        for c in cmds {
            let what = format!("{c:?}");
            apply(c, &mut screen).log(&what);
        }
    }
}

fn apply(c: Cmd, screen: &mut Option<Screen>) -> Result<()> {
    let session = || GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?.GetCurrentSession();
    let radio_on = |k, on| -> Result<()> {
        let r = radio(k).ok_or_else(Error::empty)?;
        r.SetStateAsync(if on { RadioState::On } else { RadioState::Off })?.join().map(|_| ())
    };
    match c {
        Cmd::Wifi(on) => radio_on(RadioKind::WiFi, on),
        Cmd::Bluetooth(on) => radio_on(RadioKind::Bluetooth, on),
        Cmd::Quiet(on) => set_quiet(on),
        Cmd::Brightness(v) => screen.as_mut().map_or(Ok(()), |s| s.set(v)),
        Cmd::Previous => session()?.TrySkipPreviousAsync()?.join().map(|_| ()),
        Cmd::Toggle => session()?.TryTogglePlayPauseAsync()?.join().map(|_| ()),
        Cmd::Next => session()?.TrySkipNextAsync()?.join().map(|_| ()),
        Cmd::Dismiss(id) => UserNotificationListener::Current()?.RemoveNotification(id),
        Cmd::Clear => UserNotificationListener::Current()?.ClearNotifications(),
    }
}

fn radio(kind: RadioKind) -> Option<Radio> {
    let all = Radio::GetRadiosAsync().ok()?.join().ok()?;
    all.into_iter().find(|r| r.Kind() == Ok(kind))
}

fn picture(from: &IRandomAccessStreamReference, side: u32) -> Result<Vec<u8>> {
    let f = from.OpenReadAsync()?.join()?;
    let n = f.Size()?.min(16 << 20) as u32;
    let r = DataReader::CreateDataReader(&f)?;
    r.LoadAsync(n)?.join()?;
    let mut b = vec![0u8; r.UnconsumedBufferLength()? as usize];
    r.ReadBytes(&mut b)?;
    image::cover_bytes(&b, side, side)
}
/// 스토어 앱이 들고 있는 원본 로고. 프리멀티플라이드 BGRA.
pub fn logo(aumid: &str, side: u32) -> Result<Vec<u8>> {
    let size = kit::windows::Foundation::Size { Width: side as f32, Height: side as f32 };
    picture(&AppInfo::GetFromAppUserModelId(&HSTRING::from(aumid))?.DisplayInfo()?.GetLogo(size)?.cast()?, side)
}

fn media(cache: &mut (String, Option<Arc<Vec<u8>>>)) -> Result<Media> {
    let s = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?.GetCurrentSession()?;
    let p = s.TryGetMediaPropertiesAsync()?.join()?;
    let (title, artist) = (p.Title()?.to_string_lossy(), p.Artist()?.to_string_lossy());
    if title.is_empty() {
        return Err(Error::empty());
    }
    let key = format!("{title}\n{artist}");
    // 곡 정보보다 그림이 늦게 오는 앱이 있어, 그림을 얻기 전까지는 다시 시도한다.
    if cache.0 != key || cache.1.is_none() {
        let art = || -> Result<Vec<u8>> {
            picture(&p.Thumbnail()?, ART)
        };
        *cache = (key, art().ok().map(Arc::new));
    }
    let playing = s.GetPlaybackInfo()?.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    Ok(Media { title, artist, playing, art: cache.1.clone() })
}

// ── 알림 ──

fn read_notes() -> Result<Option<Vec<Note>>> {
    let l = UserNotificationListener::Current()?;
    if l.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed && l.RequestAccessAsync()?.join()? != UserNotificationListenerAccessStatus::Allowed {
        return Ok(None);
    }
    let mut v: Vec<Note> = l.GetNotificationsAsync(NotificationKinds::Toast)?.join()?.into_iter().filter_map(|n| note(&n).ok()).collect();
    v.sort_by_key(|n| std::cmp::Reverse(n.at));
    Ok(Some(v))
}
fn note(n: &UserNotification) -> Result<Note> {
    let info: Result<AppInfo> = n.AppInfo();
    let texts: Vec<String> = n
        .Notification()?
        .Visual()?
        .GetBinding(&KnownNotificationBindings::ToastGeneric()?)?
        .GetTextElements()?
        .into_iter()
        .filter_map(|t| t.Text().ok())
        .map(|t| t.to_string_lossy())
        .collect();
    Ok(Note {
        id: n.Id()?,
        app: info.as_ref().ok().and_then(|i| i.DisplayInfo().ok()?.DisplayName().ok()).map(|s| s.to_string_lossy()).unwrap_or_default(),
        aumid: info.ok().and_then(|i| i.AppUserModelId().ok()).map(|s| s.to_string_lossy()).unwrap_or_default(),
        title: texts.first().cloned().unwrap_or_default(),
        body: texts.get(1..).unwrap_or_default().join("\n"),
        // 1601년부터 100ns 단위로 센 값이다.
        at: n.CreationTime()?.universal_time / 10_000_000 - 11_644_473_600,
    })
}

// ── 방해금지 모드 ──
// 공개 API가 없어 Windows 설정 화면이 쓰는 COM 개체를 부른다. 실패하면 단추를 숨긴다.

#[interface("6bff4732-81ec-4ffb-ae67-b6c1bc29631f")]
unsafe trait IQuietHoursSettings: IUnknown {
    unsafe fn selected(&self, id: *mut PWSTR) -> HRESULT;
    unsafe fn select(&self, id: PCWSTR) -> HRESULT;
}
fn quiet_settings() -> Result<IQuietHoursSettings> {
    unsafe { CoCreateInstance(&GUID::from_u128(0xf53321fa_34f8_4b7f_b9a3_361877cb94cf), None, CLSCTX_LOCAL_SERVER | CLSCTX_INPROC_SERVER) }
}
fn quiet() -> Result<bool> {
    let mut p = PWSTR::null();
    unsafe {
        quiet_settings()?.selected(&mut p).ok()?;
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0.cast()));
        Ok(!s.ends_with(".Unrestricted"))
    }
}
fn set_quiet(on: bool) -> Result<()> {
    let id = if on { w!("Microsoft.QuietHoursProfile.PriorityOnly") } else { w!("Microsoft.QuietHoursProfile.Unrestricted") };
    unsafe { quiet_settings()?.select(id).ok() }
}

// ── 화면 밝기 ──

enum Link {
    /// 노트북 내장 화면
    Wmi(IWbemServices, String),
    /// DDC/CI를 지원하는 외장 모니터
    Ddc(Vec<PHYSICAL_MONITOR>, (u32, u32)),
}
struct Screen {
    link: Link,
    value: f32,
}
impl Screen {
    fn find() -> Option<Self> {
        Self::wmi().ok().or_else(Self::ddc)
    }
    fn wmi() -> Result<Self> {
        unsafe {
            let l: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let s = l.ConnectServer(&BSTR::from(r"ROOT\WMI"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None)?;
            CoSetProxyBlanket(&s, 10, 0, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
            let first = |class: &str| -> Result<IWbemClassObject> {
                let q = BSTR::from(format!("SELECT * FROM {class} WHERE Active = TRUE"));
                let e = s.ExecQuery(&BSTR::from("WQL"), &q, WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
                CoSetProxyBlanket(&e, 10, 0, None, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
                let (mut o, mut n) = ([None], 0);
                e.Next(2000, &mut o, &mut n).ok()?;
                o[0].take().ok_or_else(Error::empty)
            };
            let get = |o: &IWbemClassObject, name: PCWSTR| -> Result<VARIANT> {
                let mut v = VARIANT::default();
                o.Get(name, 0, &mut v, None, None)?;
                Ok(v)
            };
            let now = u32::try_from(&get(&first("WmiMonitorBrightness")?, w!("CurrentBrightness"))?)?;
            let path = String::from_utf16_lossy(&BSTR::try_from(&get(&first("WmiMonitorBrightnessMethods")?, w!("__PATH"))?)?);
            Ok(Self { link: Link::Wmi(s, path), value: now as f32 / 100.0 })
        }
    }
    fn ddc() -> Option<Self> {
        unsafe {
            let m = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            let mut n = 0;
            GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n).ok()?;
            let mut v = vec![PHYSICAL_MONITOR::default(); n as usize];
            GetPhysicalMonitorsFromHMONITOR(m, &mut v).ok()?;
            let (mut lo, mut now, mut hi) = (0, 0, 0);
            let h = v.first()?.hPhysicalMonitor;
            if GetMonitorBrightness(h, &mut lo, &mut now, &mut hi) == 0 || hi <= lo {
                let _ = DestroyPhysicalMonitors(&v);
                return None;
            }
            Some(Self { link: Link::Ddc(v, (lo, hi)), value: (now - lo) as f32 / (hi - lo) as f32 })
        }
    }
    fn set(&mut self, v: f32) -> Result<()> {
        self.value = v.clamp(0.0, 1.0);
        unsafe {
            match &self.link {
                Link::Wmi(s, path) => {
                    let method = BSTR::from("WmiSetBrightness");
                    let (mut class, mut sig) = (None, None);
                    s.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut class), None)?;
                    class.ok_or_else(Error::empty)?.GetMethod(&method, 0, &mut sig, std::ptr::null_mut())?;
                    let args = sig.ok_or_else(Error::empty)?.SpawnInstance(0)?;
                    args.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
                    args.Put(w!("Brightness"), 0, &VARIANT::from((self.value * 100.0).round() as i32), 0)?;
                    s.ExecMethod(&BSTR::from(path.as_str()), &method, Default::default(), None, &args, None, None)
                }
                Link::Ddc(m, (lo, hi)) => {
                    // 완전히 끄면 화면이 안 보이는 모니터가 있어 5%는 남긴다.
                    let raw = lo + ((hi - lo) as f32 * self.value.max(0.05)).round() as u32;
                    if SetMonitorBrightness(m[0].hPhysicalMonitor, raw) == 0 { Err(Error::from_thread()) } else { Ok(()) }
                }
            }
        }
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        if let Link::Ddc(m, _) = &self.link {
            let _ = unsafe { DestroyPhysicalMonitors(m) };
        }
    }
}
