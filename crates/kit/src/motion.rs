//! 모든 화면이 같은 곡선을 쓰도록 애니메이션을 한곳에 모은다.
use crate::gfx::gfx;
use std::cell::Cell;
use windows::Foundation::TimeSpan;
use windows::UI::Composition::*;
use windows::Win32::System::Power::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

thread_local!(static REDUCED: Cell<bool> = const { Cell::new(false) });

/// "애니메이션 효과" 끄기나 배터리 절약 모드를 읽는다. 설정이 바뀌었다는 메시지를 받을 때만 부른다.
pub fn refresh(user_reduce: bool) {
    let mut on = BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), Default::default());
    }
    REDUCED.set(user_reduce || !on.as_bool() || saving());
}
/// 배터리 절약 모드인지
pub fn saving() -> bool {
    let mut power = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.SystemStatusFlag == 1
}
pub fn reduced() -> bool {
    REDUCED.get()
}

fn span(ms: u64) -> TimeSpan {
    TimeSpan { duration: ms as i64 * 10_000 }
}
/// 빠르게 출발해 부드럽게 멈추는 기본 곡선.
fn ease() -> Result<CubicBezierEasingFunction> {
    gfx().compositor.CreateCubicBezierEasingFunction(Vector2 { x: 0.32, y: 0.72 }, Vector2 { x: 0.0, y: 1.0 })
}

#[derive(Clone, Copy)]
pub enum Spring {
    /// 튕김 없이 따라붙는다. 배율·위치 추적용.
    Snappy,
    /// 살짝 튕긴다. 눌림, 등장용.
    Bouncy,
}

fn spring3(prop: &HSTRING, visual: &impl Interface, to: Vector3, kind: Spring) -> Result<()> {
    let visual = &visual.cast::<Visual>()?;
    let a = gfx().compositor.CreateSpringVector3Animation()?;
    let (damping, period) = match kind {
        Spring::Snappy => (0.95, 45),
        Spring::Bouncy => (0.62, 55),
    };
    a.SetDampingRatio(damping)?;
    a.SetPeriod(span(period))?;
    a.SetFinalValue(&windows::Foundation::IReference::from(to))?;
    visual.StartAnimation(prop, &a)
}
pub fn offset(visual: &impl Interface, x: f32, y: f32, kind: Spring) -> Result<()> {
    let visual = &visual.cast::<Visual>()?;
    let to = Vector3 { x, y, z: 0.0 };
    if reduced() {
        visual.StopAnimation(h!("Offset"))?;
        return visual.SetOffset(to);
    }
    spring3(h!("Offset"), visual, to, kind)
}
pub fn scale(visual: &impl Interface, s: f32, kind: Spring) -> Result<()> {
    let visual = &visual.cast::<Visual>()?;
    let to = Vector3 { x: s, y: s, z: 1.0 };
    if reduced() {
        visual.StopAnimation(h!("Scale"))?;
        return visual.SetScale(to);
    }
    spring3(h!("Scale"), visual, to, kind)
}
pub fn fade(visual: &impl Interface, to: f32, ms: u64) -> Result<()> {
    let visual = &visual.cast::<Visual>()?;
    if reduced() || ms == 0 {
        visual.StopAnimation(h!("Opacity"))?;
        return visual.SetOpacity(to);
    }
    let a = gfx().compositor.CreateScalarKeyFrameAnimation()?;
    a.InsertKeyFrameWithEasingFunction(1.0, to, &ease()?)?;
    a.SetDuration(span(ms))?;
    visual.StartAnimation(h!("Opacity"), &a)
}
/// 크기를 곡선에 맞춰 바꾼다. 진행 막대와 슬라이더 채움에 쓴다.
pub fn size(visual: &impl Interface, w: f32, h: f32, ms: u64) -> Result<()> {
    let visual = &visual.cast::<Visual>()?;
    let to = Vector2 { x: w, y: h };
    if reduced() {
        visual.StopAnimation(h!("Size"))?;
        return visual.SetSize(to);
    }
    let a = gfx().compositor.CreateVector2KeyFrameAnimation()?;
    a.InsertKeyFrameWithEasingFunction(1.0, to, &ease()?)?;
    a.SetDuration(span(ms))?;
    visual.StartAnimation(h!("Size"), &a)
}
/// 작게 떠오르며 나타나는 등장 효과.
pub fn appear(visual: &impl Interface, from_scale: f32) -> Result<()> {
    let visual = &visual.cast::<Visual>()?;
    if reduced() {
        visual.SetScale(Vector3 { x: 1.0, y: 1.0, z: 1.0 })?;
        return visual.SetOpacity(1.0);
    }
    visual.SetOpacity(0.0)?;
    visual.SetScale(Vector3 { x: from_scale, y: from_scale, z: 1.0 })?;
    fade(visual, 1.0, 160)?;
    scale(visual, 1.0, Spring::Snappy)
}
/// Dock 아이콘이 실행될 때 튀는 동작.
pub fn bounce(visual: &impl Interface, base_y: f32, height: f32, times: i32) -> Result<()> {
    let visual = &visual.cast::<Visual>()?;
    if reduced() {
        return Ok(());
    }
    let c = &gfx().compositor;
    let a = c.CreateScalarKeyFrameAnimation()?;
    let up = c.CreateCubicBezierEasingFunction(Vector2 { x: 0.2, y: 0.6 }, Vector2 { x: 0.4, y: 1.0 })?;
    let down = c.CreateCubicBezierEasingFunction(Vector2 { x: 0.6, y: 0.0 }, Vector2 { x: 0.8, y: 0.4 })?;
    a.InsertKeyFrame(0.0, base_y)?;
    a.InsertKeyFrameWithEasingFunction(0.5, base_y - height, &up)?;
    a.InsertKeyFrameWithEasingFunction(1.0, base_y, &down)?;
    a.SetDuration(span(620))?;
    a.SetIterationCount(times)?;
    visual.StartAnimation(h!("Offset.Y"), &a)
}
