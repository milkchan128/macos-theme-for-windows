//! D3D11 → Direct2D → Windows.UI.Composition 연결.
//! 내용은 표면에 한 번만 그리고, 움직임은 전부 DWM 합성기가 처리한다.
use std::cell::OnceCell;
use std::rc::Rc;
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::System::DispatcherQueueController;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::System::WinRT::Composition::*;
use windows::Win32::System::WinRT::*;
use windows::core::*;
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rgba(pub f32, pub f32, pub f32, pub f32);
impl Rgba {
    pub const fn hex(v: u32) -> Self {
        Self::hexa(v, 1.0)
    }
    pub const fn hexa(v: u32, a: f32) -> Self {
        Self(((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, a)
    }
    pub fn alpha(self, a: f32) -> Self {
        Self(self.0, self.1, self.2, a)
    }
    pub fn mix(self, o: Self, t: f32) -> Self {
        let l = |a: f32, b: f32| a + (b - a) * t;
        Self(l(self.0, o.0), l(self.1, o.1), l(self.2, o.2), l(self.3, o.3))
    }
    pub fn d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F { r: self.0, g: self.1, b: self.2, a: self.3 }
    }
    pub fn ui(self) -> windows::UI::Color {
        let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        windows::UI::Color { A: b(self.3), R: b(self.0), G: b(self.1), B: b(self.2) }
    }
    pub fn css(self) -> String {
        let c = self.ui();
        format!("#{:02x}{:02x}{:02x}", c.R, c.G, c.B)
    }
}

pub fn rect(x: f32, y: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: x, top: y, right: x + w, bottom: y + h }
}

pub struct Gfx {
    pub compositor: Compositor,
    pub dwrite: IDWriteFactory5,
    pub d2d: ID2D1Factory1,
    /// GPU 없이 CPU로 그리는 PC
    pub software: bool,
    graphics: CompositionGraphicsDevice,
    _queue: DispatcherQueueController,
}

thread_local!(static GFX: OnceCell<Rc<Gfx>> = const { OnceCell::new() });

/// UI 스레드마다 하나. 첫 호출에서 장치를 만들고, 만들 수 없으면 화면을 띄울 방법이 없으므로 종료한다.
pub fn gfx() -> Rc<Gfx> {
    GFX.with(|g| {
        g.get_or_init(|| match Gfx::new() {
            Ok(v) => Rc::new(v),
            Err(e) => {
                crate::log(&format!("그래픽 장치 생성 실패: {e}"));
                std::process::exit(3);
            }
        })
        .clone()
    })
}

impl Gfx {
    fn new() -> Result<Self> {
        unsafe {
            let queue = CreateDispatcherQueueController(DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_STA,
            })?;
            let mut d3d: Option<ID3D11Device> = None;
            for driver in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
                let r = D3D11CreateDevice(
                    None,
                    driver,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT
                        | D3D11_CREATE_DEVICE_SINGLETHREADED
                        | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut d3d),
                    None,
                    None,
                );
                if r.is_ok() && d3d.is_some() {
                    break;
                }
            }
            let d3d = d3d.ok_or_else(|| Error::from(E_FAIL))?;
            let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dxgi = d3d.cast::<IDXGIDevice>()?;
            // Microsoft 기본 렌더 드라이버
            let software = dxgi.GetAdapter().and_then(|a| a.GetDesc()).is_ok_and(|d| d.VendorId == 0x1414 && d.DeviceId == 0x8C);
            let device = d2d.CreateDevice(&dxgi)?;
            let dwrite: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let compositor = Compositor::new()?;
            let graphics = compositor.cast::<ICompositorInterop>()?.CreateGraphicsDevice(&device)?;
            Ok(Self { compositor, dwrite, d2d, software, graphics, _queue: queue })
        }
    }

    /// `w`×`h` DIP 크기의 표면을 `scale` 배율로 그려 브러시로 돌려준다. 그리기 좌표는 DIP이다.
    pub fn paint(&self, w: f32, h: f32, scale: f32, draw: impl FnOnce(&Canvas) -> Result<()>) -> Result<CompositionSurfaceBrush> {
        let (pw, ph) = ((w * scale).ceil().max(1.0), (h * scale).ceil().max(1.0));
        let surface = self.graphics.CreateDrawingSurface(
            windows::Foundation::Size { Width: pw, Height: ph },
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            DirectXAlphaMode::Premultiplied,
        )?;
        let interop: ICompositionDrawingSurfaceInterop = surface.cast()?;
        unsafe {
            let mut at = POINT::default();
            let dc: ID2D1DeviceContext = interop.BeginDraw(None, &mut at)?;
            dc.SetDpi(96.0, 96.0);
            let base = Matrix3x2 { m11: scale, m12: 0.0, m21: 0.0, m22: scale, m31: at.x as f32, m32: at.y as f32 };
            dc.SetTransform(&base);
            dc.Clear(Some(&D2D1_COLOR_F::default()));
            // 투명 표면에서는 ClearType이 깨지므로 회색조로 고정한다.
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let result = draw(&Canvas { dc: &dc, d2d: &self.d2d, base, scale });
            interop.EndDraw()?;
            result?;
        }
        let brush = self.compositor.CreateSurfaceBrushWithSurface(&surface)?;
        brush.SetStretch(CompositionStretch::Fill)?;
        Ok(brush)
    }

    pub fn container(&self) -> Result<ContainerVisual> {
        self.compositor.CreateContainerVisual()
    }
    pub fn sprite(&self, w: f32, h: f32) -> Result<SpriteVisual> {
        let s = self.compositor.CreateSpriteVisual()?;
        s.SetSize(Vector2 { x: w, y: h })?;
        Ok(s)
    }
    /// 단색 둥근 사각형. 크기를 바꿀 때는 `clip_round`를 다시 부른다.
    pub fn round_rect(&self, w: f32, h: f32, radius: f32, color: Rgba) -> Result<SpriteVisual> {
        let s = self.sprite(w, h)?;
        s.SetBrush(&self.compositor.CreateColorBrushWithColor(color.ui())?)?;
        if radius > 0.0 {
            s.SetClip(&self.clip_round(w, h, radius)?)?;
        }
        Ok(s)
    }
    pub fn clip_round(&self, w: f32, h: f32, radius: f32) -> Result<CompositionGeometricClip> {
        let g = self.compositor.CreateRoundedRectangleGeometry()?;
        g.SetSize(Vector2 { x: w, y: h })?;
        g.SetCornerRadius(Vector2 { x: radius, y: radius })?;
        self.compositor.CreateGeometricClipWithGeometry(&g)
    }
}

/// 표면 하나를 그리는 동안의 Direct2D 도우미.
pub struct Canvas<'a> {
    pub dc: &'a ID2D1DeviceContext,
    pub d2d: &'a ID2D1Factory1,
    base: Matrix3x2,
    pub scale: f32,
}

impl<'a> Canvas<'a> {
    /// 화면 밖 그리기용. 아이콘 파일을 만들 때 쓴다.
    pub fn new(dc: &'a ID2D1DeviceContext, d2d: &'a ID2D1Factory1) -> Self {
        Self { dc, d2d, base: Matrix3x2::identity(), scale: 1.0 }
    }
    pub fn brush(&self, c: Rgba) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.dc.CreateSolidColorBrush(&c.d2d(), None) }
    }
    pub fn gradient(&self, from: (f32, f32), to: (f32, f32), stops: &[(f32, Rgba)]) -> Result<ID2D1LinearGradientBrush> {
        let stops: Vec<_> = stops.iter().map(|(p, c)| D2D1_GRADIENT_STOP { position: *p, color: c.d2d() }).collect();
        unsafe {
            let target: &ID2D1RenderTarget = self.dc;
            let set = target.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            self.dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { x: from.0, y: from.1 },
                    endPoint: Vector2 { x: to.0, y: to.1 },
                },
                None,
                &set,
            )
        }
    }
    pub fn fill_round(&self, r: D2D_RECT_F, radius: f32, c: Rgba) -> Result<()> {
        let b = self.brush(c)?;
        unsafe { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius }, &b) };
        Ok(())
    }
    /// macOS 아이콘 판의 연속 곡률 사각형(초타원).
    pub fn squircle(&self, r: D2D_RECT_F) -> Result<ID2D1PathGeometry1> {
        let (cx, cy) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
        let (rx, ry) = ((r.right - r.left) / 2.0, (r.bottom - r.top) / 2.0);
        let points: Vec<Vector2> = (0..128)
            .map(|i| {
                let (s, c) = (i as f32 / 128.0 * std::f32::consts::TAU).sin_cos();
                let p = |v: f32| v.signum() * v.abs().powf(2.0 / 5.0);
                Vector2 { x: cx + rx * p(c), y: cy + ry * p(s) }
            })
            .collect();
        unsafe {
            let g = self.d2d.CreatePathGeometry()?;
            let sink = g.Open()?;
            sink.BeginFigure(points[0], D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLines(&points[1..]);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            Ok(g)
        }
    }
    /// `geometry` 안쪽만 보이도록 자른 채 그린다.
    pub fn clipped(&self, geometry: &ID2D1Geometry, draw: impl FnOnce() -> Result<()>) -> Result<()> {
        unsafe {
            let mut params = D2D1_LAYER_PARAMETERS1 {
                contentBounds: rect(-1e6, -1e6, 2e6, 2e6),
                geometricMask: std::mem::ManuallyDrop::new(Some(geometry.clone())),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.dc.PushLayer(&params, None);
            let r = draw();
            self.dc.PopLayer();
            std::mem::ManuallyDrop::drop(&mut params.geometricMask);
            r
        }
    }
    /// 프리멀티플라이드 BGRA 픽셀을 비트맵으로 올린다.
    pub fn bitmap(&self, px: &[u8], w: u32, h: u32) -> Result<ID2D1Bitmap1> {
        assert_eq!(px.len(), (w * h * 4) as usize);
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            ..Default::default()
        };
        unsafe { self.dc.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr().cast()), w * 4, &props) }
    }
    pub fn draw_bitmap(&self, b: &ID2D1Bitmap1, to: D2D_RECT_F) {
        unsafe { self.dc.DrawBitmap(b, Some(&to), 1.0, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None) }
    }
    /// `view`×`view` 좌표계의 SVG를 `at`에 `size` 크기로 그린다.
    pub fn svg(&self, source: &str, view: f32, at: (f32, f32), size: f32) -> Result<()> {
        unsafe {
            let dc: ID2D1DeviceContext5 = self.dc.cast()?;
            let stream = windows::Win32::UI::Shell::SHCreateMemStream(Some(source.as_bytes())).ok_or_else(|| Error::from(E_OUTOFMEMORY))?;
            let doc = dc.CreateSvgDocument(&stream, D2D_SIZE_F { width: view, height: view })?;
            let k = size / view;
            let m = Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: at.0, m32: at.1 };
            self.dc.SetTransform(&(m * self.base));
            dc.DrawSvgDocument(&doc);
            self.dc.SetTransform(&self.base);
        }
        Ok(())
    }
}
