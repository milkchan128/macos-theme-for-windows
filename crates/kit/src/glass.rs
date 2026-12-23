//! Liquid Glass 재질: 뒤 배경 흐림 + 색 + 밝은 테두리 + 그림자.
use crate::gfx::{Rgba, gfx, rect};
use crate::theme::Theme;
use windows::UI::Composition::*;
use windows::Win32::Graphics::Direct2D::*;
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

impl Glass {
    pub fn new(theme: &Theme, radius: f32, scale: f32, shadow: bool) -> Result<Self> {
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
            s.SetBrush(&shadow_brush(radius, scale, if theme.dark { 0.50 } else { 0.26 })?)?;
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
        if crate::theme::transparency_on() {
            add(&c.CreateHostBackdropBrush()?.cast()?)?;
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

/// 작은 표면 하나를 아홉 조각으로 늘려 써서 창 크기와 상관없이 메모리를 일정하게 유지한다.
fn nine(inset: f32, scale: f32, source: CompositionSurfaceBrush, hollow: bool) -> Result<CompositionBrush> {
    let n = gfx().compositor.CreateNineGridBrush()?;
    n.SetSource(&source)?;
    n.SetInsets(inset * scale)?;
    n.SetInsetScales(1.0 / scale)?;
    n.SetIsCenterHollow(hollow)?;
    n.cast()
}

/// 위쪽은 밝고 아래쪽은 옅은 하이라이트와, 유리를 배경에서 떼어 놓는 어두운 바깥선.
fn edge_brush(theme: &Theme, radius: f32, scale: f32) -> Result<CompositionBrush> {
    let inset = radius + 4.0;
    let s = inset * 2.0 + 4.0;
    let (hi, lo, line) = if theme.dark { (0.42, 0.10, 0.55) } else { (0.95, 0.35, 0.14) };
    let src = gfx().paint(s, s, scale, |c| {
        let px = 1.0 / c.scale;
        let ring = |d: f32, w: f32, b: &ID2D1Brush| unsafe {
            let r = D2D1_ROUNDED_RECT { rect: rect(d, d, s - d * 2.0, s - d * 2.0), radiusX: radius - d, radiusY: radius - d };
            c.dc.DrawRoundedRectangle(&r, b, w, None);
        };
        let white = |a| Rgba::hexa(0xFFFFFF, a);
        // 안쪽으로 번지는 빛은 가장자리에서 꺾여 보이는 느낌을 만든다.
        let glow = c.gradient((0.0, 0.0), (0.0, s), &[(0.0, white(hi * 0.16)), (0.4, white(0.0)), (1.0, white(lo * 0.3))])?;
        ring(2.0, 3.0, &glow.cast()?);
        let bright = c.gradient((0.0, 0.0), (s * 0.7, s), &[(0.0, white(hi)), (0.45, white(lo * 0.5)), (1.0, white(lo + 0.12))])?;
        ring(px * 1.5, px, &bright.cast()?);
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
