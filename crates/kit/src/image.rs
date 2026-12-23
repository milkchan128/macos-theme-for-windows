//! 그림 파일을 원하는 크기로 줄여 읽는다.
use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::*;

fn factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}
/// 가운데를 기준으로 채워 자른 프리멀티플라이드 BGRA 픽셀.
pub fn cover(path: &std::path::Path, w: u32, h: u32) -> Result<Vec<u8>> {
    let f = factory()?;
    let d = unsafe { f.CreateDecoderFromFilename(&HSTRING::from(path.as_os_str()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)? };
    fit(&f, &d, w, h)
}
pub fn cover_bytes(data: &[u8], w: u32, h: u32) -> Result<Vec<u8>> {
    let f = factory()?;
    unsafe {
        let s = f.CreateStream()?;
        s.InitializeFromMemory(data)?;
        fit(&f, &f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?, w, h)
    }
}
fn fit(f: &IWICImagingFactory, d: &IWICBitmapDecoder, w: u32, h: u32) -> Result<Vec<u8>> {
    unsafe {
        let frame = d.GetFrame(0)?;
        let (mut iw, mut ih) = (0, 0);
        frame.GetSize(&mut iw, &mut ih)?;
        let k = (w as f64 / iw as f64).max(h as f64 / ih as f64);
        let (sw, sh) = (((iw as f64 * k).round() as u32).max(w), ((ih as f64 * k).round() as u32).max(h));
        let s = f.CreateBitmapScaler()?;
        s.Initialize(&frame, sw, sh, WICBitmapInterpolationModeFant)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&s, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut out = vec![0u8; (w * h * 4) as usize];
        let r = WICRect { X: ((sw - w) / 2) as i32, Y: ((sh - h) / 2) as i32, Width: w as i32, Height: h as i32 };
        c.CopyPixels(&r, w * 4, &mut out)?;
        Ok(out)
    }
}
