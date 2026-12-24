//! Liquid Glass 재질: 뒤 배경 흐림 + 색 + 밝은 테두리 + 그림자.
use crate::gfx::{Rgba, gfx, rect};
use crate::LogErr;
use crate::theme::Theme;
use windows::UI::Composition::*;
use std::cell::OnceCell;
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::*;
use windows::Win32::Foundation::{E_BOUNDS, E_NOTIMPL};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::Graphics::Direct2D::*;
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

pub const SHADOW: f32 = 28.0;

pub struct Glass {
    pub root: ContainerVisual,
    /// 유리 위에 올릴 내용. 유리 모양으로 잘린다.
    pub content: ContainerVisual,
    /// 크기를 수식으로 움직일 때는 `root`와 이 도형의 `Size`만 바꾸면 나머지가 따라온다.
    pub clip: CompositionRoundedRectangleGeometry,
}

/// 유리 뒤에 까는 흐린 배경화면 조각(BGRA). Windows가 뒤 배경을 흐려 주지 못하는 PC에서 쓴다.
#[derive(Clone)]
pub struct Still {
    pub px: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

impl Glass {
    pub fn new(theme: &Theme, radius: f32, scale: f32, shadow: bool) -> Result<Self> {
        Self::over(theme, radius, scale, shadow, None)
    }
    pub fn over(theme: &Theme, radius: f32, scale: f32, shadow: bool, still: Option<&Still>) -> Result<Self> {
        let g = gfx();
        let c = &g.compositor;
        let root = g.container()?;
        let body = g.container()?;
        let content = g.container()?;
        let clip = c.CreateRoundedRectangleGeometry()?;
        clip.SetCornerRadius(Vector2 { x: radius, y: radius })?;
        body.SetClip(&c.CreateGeometricClipWithGeometry(&clip)?)?;

        if shadow {
            let s = g.sprite(0.0, 0.0)?;
            s.SetBrush(&shadow_brush(radius, scale, match (theme.clear, theme.dark) { (true, true) => 0.30, (false, true) => 0.50, _ => 0.22 })?)?;
            s.SetOffset(Vector3 { x: -SHADOW, y: -SHADOW + 6.0, z: 0.0 })?;
            s.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
            s.SetSize(Vector2 { x: SHADOW * 2.0, y: SHADOW * 2.0 })?;
            root.Children()?.InsertAtBottom(&s)?;
        }
        body.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
        root.Children()?.InsertAtTop(&body)?;

        let add = |brush: &CompositionBrush| -> Result<()> {
            let s = g.sprite(0.0, 0.0)?;
            s.SetRelativeSizeAdjustment(Vector2 { x: 1.0, y: 1.0 })?;
            s.SetBrush(brush)?;
            body.Children()?.InsertAtTop(&s)?;
            Ok(())
        };
        let mut tint = theme.glass();
        let theme = &Theme { clear: theme.clear || still.is_some(), ..*theme };
        if let Some(s) = still {
            let b = g.paint(s.w as f32, s.h as f32, 1.0, |k| {
                k.draw_bitmap(&k.bitmap(&s.px, s.w, s.h)?, rect(0.0, 0.0, s.w as f32, s.h as f32));
                Ok(())
            })?;
            b.SetStretch(CompositionStretch::Fill)?;
            add(&b.cast()?)?;
        } else if theme.clear {
            add(&backdrop()?)?;
        } else {
            tint.3 = 1.0;
        }
        add(&c.CreateColorBrushWithColor(tint.ui())?.cast()?)?;
        if radius > 0.0 {
            add(&edge_brush(theme, radius, scale)?)?;
        }
        body.Children()?.InsertAtTop(&content)?;
        Ok(Self { root, content, clip })
    }

    pub fn resize(&self, w: f32, h: f32) -> Result<()> {
        let size = Vector2 { x: w, y: h };
        self.clip.SetSize(size)?;
        self.root.SetSize(size)
    }
}

/// 뒤 배경의 색을 진하게 살리는 Direct2D 색 행렬 효과. 흐림은 Windows가 이미 넣어 준다.
/// 가우시안 흐림 효과를 더하면 wuceffects.dll(26100)이 죽으므로 쓰지 않는다.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Vivid;
const SATURATION: f32 = 1.55;

impl IGraphicsEffect_Impl for Vivid_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(HSTRING::new())
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}
impl IGraphicsEffectSource_Impl for Vivid_Impl {}
impl IGraphicsEffectD2D1Interop_Impl for Vivid_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(CLSID_D2D1ColorMatrix)
    }
    fn GetNamedPropertyMapping(&self, _: &PCWSTR, _: *mut u32, _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(3)
    }
    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        match index {
            0 => PropertyValue::CreateSingleArray(&saturate(SATURATION))?,
            1 => PropertyValue::CreateUInt32(Common::D2D1_COLORMATRIX_ALPHA_MODE_PREMULTIPLIED.0 as u32)?,
            2 => PropertyValue::CreateBoolean(true)?,
            _ => return Err(E_BOUNDS.into()),
        }
        .cast()
    }
    fn GetSource(&self, index: u32) -> Result<IGraphicsEffectSource> {
        if index == 0 { CompositionEffectSourceParameter::Create(h!("back"))?.cast() } else { Err(E_BOUNDS.into()) }
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
}
/// 밝기는 그대로 두고 채도만 바꾸는 5×4 행렬. 행은 입력, 열은 출력이다.
fn saturate(s: f32) -> [f32; 20] {
    let mut m = [0.0; 20];
    for (i, l) in [0.2126, 0.7152, 0.0722].into_iter().enumerate() {
        for o in 0..3 {
            m[i * 4 + o] = l * (1.0 - s) + if i == o { s } else { 0.0 };
        }
    }
    m[15] = 1.0;
    m
}
/// 효과를 만들 수 없는 PC에서는 흐린 배경만 쓴다.
fn backdrop() -> Result<CompositionBrush> {
    thread_local!(static FACTORY: OnceCell<Option<CompositionEffectFactory>> = const { OnceCell::new() });
    let c = &gfx().compositor;
    let host = c.CreateHostBackdropBrush()?;
    let make = || -> Result<CompositionEffectFactory> {
        let effect: IGraphicsEffect = Vivid.into();
        c.CreateEffectFactory(&effect)
    };
    let brush = FACTORY.with(|f| f.get_or_init(|| make().log("유리 효과")).as_ref().map(|f| f.CreateBrush()));
    match brush {
        Some(Ok(b)) => {
            b.SetSourceParameter(h!("back"), &host)?;
            b.cast()
        }
        _ => host.cast(),
    }
}

/// 작은 표면 하나를 아홉 조각으로 늘려 써서 창 크기와 상관없이 메모리를 일정하게 유지한다.
fn nine(inset: f32, scale: f32, source: CompositionSurfaceBrush, hollow: bool) -> Result<CompositionBrush> {
    let n = gfx().compositor.CreateNineGridBrush()?;
    n.SetSource(&source)?;
    n.SetInsets(inset * scale)?;
    n.SetInsetScales(1.0 / scale)?;
    n.SetIsCenterHollow(hollow)?;
    n.cast()
}

/// 왼쪽 위와 오른쪽 아래가 밝은 테두리 빛과, 유리를 배경에서 떼어 놓는 옅은 바깥선.
fn edge_brush(theme: &Theme, radius: f32, scale: f32) -> Result<CompositionBrush> {
    let inset = radius + 4.0;
    let s = inset * 2.0 + 4.0;
    let (hi, lo, line) = if theme.dark { (0.62, 0.16, if theme.clear { 0.22 } else { 0.55 }) } else { (1.0, 0.42, 0.12) };
    let src = gfx().paint(s, s, scale, |c| {
        let px = 1.0 / c.scale;
        let ring = |d: f32, w: f32, b: &ID2D1Brush| unsafe {
            let r = D2D1_ROUNDED_RECT { rect: rect(d, d, s - d * 2.0, s - d * 2.0), radiusX: radius - d, radiusY: radius - d };
            c.dc.DrawRoundedRectangle(&r, b, w, None);
        };
        let white = |a| Rgba::hexa(0xFFFFFF, a);
        // 안쪽으로 번지는 빛은 가장자리에서 꺾여 보이는 느낌을 만든다.
        for (d, w, k) in [(4.5, 9.0, 0.05), (3.0, 6.0, 0.07), (1.8, 3.0, 0.12)] {
            let glow = c.gradient((0.0, 0.0), (s, s), &[(0.0, white(hi * k)), (0.42, white(lo * k * 0.6)), (0.58, white(lo * k * 0.6)), (1.0, white(hi * k * 0.9))])?;
            ring(d, w, &glow.cast()?);
        }
        let bright = c.gradient((0.0, 0.0), (s, s), &[(0.0, white(hi)), (0.36, white(lo)), (0.64, white(lo)), (1.0, white(hi * 0.8))])?;
        let edge = 1.1_f32.max(px);
        ring(px + edge / 2.0, edge, &bright.cast()?);
        ring(px * 0.5, px, &c.brush(Rgba::hexa(0x000000, line))?.cast()?);
        Ok(())
    })?;
    nine(inset, scale, src, true)
}

fn shadow_brush(radius: f32, scale: f32, alpha: f32) -> Result<CompositionBrush> {
    let inset = SHADOW + radius + 4.0;
    let s = inset * 2.0 + 4.0;
    // 그림자는 흐리므로 절반 해상도로 충분하다.
    let k = scale * 0.5;
    let src = gfx().paint(s, s, k, |c| {
        // 겹겹이 옅은 둥근 사각형을 쌓아 흐림 효과 없이 가우시안에 가까운 감쇠를 만든다.
        let steps = 28;
        for i in 0..steps {
            let t = i as f32 / steps as f32;
            let d = t * SHADOW;
            let a = alpha * 2.0 * t / steps as f32;
            c.fill_round(rect(d, d, s - d * 2.0, s - d * 2.0), radius + SHADOW - d, Rgba::hexa(0, a))?;
        }
        Ok(())
    })?;
    nine(inset, k, src, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn 채도_행렬은_회색과_밝기를_바꾸지_않는다() {
        let m = saturate(1.8);
        for o in 0..3 {
            assert!((m[o] + m[4 + o] + m[8 + o] - 1.0).abs() < 1e-5);
        }
        assert_eq!((m[15], m[3], m[16]), (1.0, 0.0, 0.0));
        assert!(saturate(1.0).iter().enumerate().all(|(i, v)| (v - if i % 5 == 0 && i < 16 { 1.0 } else { 0.0 }).abs() < 1e-6));
    }
}
