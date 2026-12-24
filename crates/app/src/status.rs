//! 배터리, 네트워크, 소리, 입력 언어 상태. 모두 변경 알림을 받을 때만 다시 읽는다.
use kit::LogErr;
use kit::windows::Win32::Foundation::*;
use kit::windows::Win32::Media::Audio::Endpoints::*;
use kit::windows::Win32::Media::Audio::*;
use kit::windows::Win32::NetworkManagement::IpHelper::*;
use kit::windows::Win32::Networking::WinSock::NL_NETWORK_CONNECTIVITY_HINT;
use kit::windows::Win32::System::Com::*;
use kit::windows::Win32::System::Power::*;
use kit::windows::Win32::UI::Input::Ime::*;
use kit::windows::Win32::UI::Input::KeyboardAndMouse::*;
use kit::windows::Win32::UI::Input::*;
use kit::windows::Win32::UI::WindowsAndMessaging::*;
use kit::windows::core::*;
use std::cell::RefCell;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Net {
    #[default]
    Off,
    Wifi,
    Wired,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Status {
    /// (퍼센트, 충전 중)
    pub battery: Option<(u8, bool)>,
    pub net: Net,
    /// 음소거면 0
    pub volume: Option<u8>,
    pub input: String,
}

/// 알림을 받아 셸 창으로 전달한다. 오디오 콜백은 다른 스레드에서 오므로 메시지로만 넘긴다.
#[implement(IAudioEndpointVolumeCallback, IMMNotificationClient)]
struct Watch {
    hub: isize,
}
impl Watch {
    fn ping(&self, device: bool) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.hub as _)), crate::shell::WM_STATUS, WPARAM(device as usize), LPARAM(0));
        }
    }
}
impl IAudioEndpointVolumeCallback_Impl for Watch_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        self.ping(false);
        Ok(())
    }
}
impl IMMNotificationClient_Impl for Watch_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eMultimedia {
            self.ping(true);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

pub struct Monitoring {
    devices: Option<IMMDeviceEnumerator>,
    endpoint: RefCell<Option<IAudioEndpointVolume>>,
    hub: HWND,
}

unsafe extern "system" fn net_changed(ctx: *const core::ffi::c_void, _: NL_NETWORK_CONNECTIVITY_HINT) {
    unsafe {
        let _ = PostMessageW(Some(HWND(ctx as _)), crate::shell::WM_STATUS, WPARAM(0), LPARAM(0));
    }
}

impl Monitoring {
    pub fn start(hub: HWND) -> Self {
        unsafe {
            let devices: Option<IMMDeviceEnumerator> = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).log("오디오 장치");
            if let Some(d) = &devices {
                let client: IMMNotificationClient = Watch { hub: hub.0 as isize }.into();
                let _ = d.RegisterEndpointNotificationCallback(&client);
                // 프로세스가 끝날 때까지 살아 있어야 한다.
                std::mem::forget(client);
            }
            let mut h = HANDLE::default();
            let _ = NotifyNetworkConnectivityHintChange(Some(net_changed), Some(hub.0), 0, &mut h);
            let m = Self { devices, endpoint: RefCell::new(None), hub };
            m.bind_audio();
            m
        }
    }
    pub fn bind_audio(&self) {
        let new = self.devices.as_ref().and_then(|d| unsafe {
            let dev = d.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
            let v: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;
            let cb: IAudioEndpointVolumeCallback = Watch { hub: self.hub.0 as isize }.into();
            v.RegisterControlChangeNotify(&cb).ok()?;
            Some(v)
        });
        self.endpoint.replace(new);
    }
    pub fn read(&self) -> Status {
        Status { battery: battery(), net: network(), volume: self.volume(), input: input_mode() }
    }
    fn volume(&self) -> Option<u8> {
        let e = self.endpoint.borrow();
        let e = e.as_ref()?;
        unsafe {
            if e.GetMute().ok()?.as_bool() {
                return Some(0);
            }
            Some((e.GetMasterVolumeLevelScalar().ok()? * 100.0).round() as u8)
        }
    }
    /// 메뉴 막대의 소리 아이콘 위에서 휠을 굴릴 때.
    pub fn nudge_volume(&self, up: bool) {
        if let Some(e) = &*self.endpoint.borrow() {
            unsafe {
                let v = e.GetMasterVolumeLevelScalar().unwrap_or(0.5) + if up { 0.04 } else { -0.04 };
                let _ = e.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null());
            }
        }
    }
    pub fn set_volume(&self, v: f32) {
        if let Some(e) = &*self.endpoint.borrow() {
            unsafe {
                let _ = e.SetMasterVolumeLevelScalar(v.clamp(0.0, 1.0), std::ptr::null());
                let _ = e.SetMute(v <= 0.0, std::ptr::null());
            }
        }
    }
    pub fn toggle_mute(&self) {
        if let Some(e) = &*self.endpoint.borrow() {
            unsafe {
                if let Ok(m) = e.GetMute() {
                    let _ = e.SetMute(!m.as_bool(), std::ptr::null());
                }
            }
        }
    }
}

fn battery() -> Option<(u8, bool)> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    // 128: 배터리 없음, 255: 알 수 없음
    (s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100).then_some((s.BatteryLifePercent, s.ACLineStatus == 1))
}

fn network() -> Net {
    unsafe {
        let mut index = 0;
        // 경로 표만 조회하며 실제로 패킷을 보내지는 않는다.
        if GetBestInterface(u32::from_ne_bytes([8, 8, 8, 8]), &mut index) != 0 {
            return Net::Off;
        }
        let mut row = MIB_IF_ROW2 { InterfaceIndex: index, ..Default::default() };
        if GetIfEntry2(&mut row).0 != 0 {
            return Net::Off;
        }
        if row.Type == 71 { Net::Wifi } else { Net::Wired }
    }
}

/// 한/영 키를 눌렀을 때만 입력 상태를 다시 읽도록 키보드 원시 입력을 받거나 그만 받는다.
/// 받는 동안에는 이 프로세스의 창이 앞에 있을 때 winkey의 훅이 불리지 않으므로 둘을 함께 쓰지 않는다.
pub fn listen(hub: HWND, on: bool) {
    let (flags, target) = if on { (RIDEV_INPUTSINK, hub) } else { (RIDEV_REMOVE, HWND::default()) };
    let _ = unsafe { RegisterRawInputDevices(&[RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: flags, hwndTarget: target }], size_of::<RAWINPUTDEVICE>() as u32) };
}
/// 누르면 한/영 표시가 달라질 수 있는 키
pub fn is_mode_key(vk: VIRTUAL_KEY) -> bool {
    matches!(vk, VK_HANGUL | VK_LWIN | VK_RWIN | VK_CAPITAL)
}
pub fn is_hangul_key(lp: LPARAM) -> bool {
    unsafe {
        let mut raw = RAWINPUT::default();
        let mut n = size_of::<RAWINPUT>() as u32;
        let got = GetRawInputData(HRAWINPUT(lp.0 as _), RID_INPUT, Some((&raw mut raw).cast()), &mut n, size_of::<RAWINPUTHEADER>() as u32);
        got != u32::MAX && raw.header.dwType == RIM_TYPEKEYBOARD.0 && is_mode_key(VIRTUAL_KEY(raw.data.keyboard.VKey))
    }
}

fn input_mode() -> String {
    unsafe {
        let fg = GetForegroundWindow();
        let lang = GetKeyboardLayout(GetWindowThreadProcessId(fg, None)).0 as usize & 0x3FF;
        let ime = ImmGetDefaultIMEWnd(fg);
        let query = |cmd: usize| {
            let mut r = 0usize;
            SendMessageTimeoutW(ime, WM_IME_CONTROL, WPARAM(cmd), LPARAM(0), SMTO_ABORTIFHUNG, 60, Some(&mut r));
            r
        };
        // 0x01 IMC_GETCONVERSIONMODE, 0x05 IMC_GETOPENSTATUS
        let native = !ime.is_invalid() && query(0x05) != 0 && query(0x01) & 1 != 0;
        match (lang, native) {
            (0x12, true) => "한",
            (0x11, true) => "あ",
            (0x04, true) => "中",
            _ => "A",
        }
        .into()
    }
}
