//! 배포 도구.
//! `cargo xtask keygen <개인 키 파일>`: 서명 키 생성. 공개 키는 assets/update-key.pub에 쓴다.
//! `cargo xtask icon`: 로고 도안으로 assets/app.ico를 다시 만든다.
//! `cargo xtask pack [실행 파일] [DLL]`: dist에 설치 파일을 만들고, MTW_SIGN_KEY가 있으면 서명한다.
use kit::windows::Win32::Graphics::Direct2D::*;
use kit::windows::Win32::Graphics::Imaging::*;
use kit::windows::Win32::System::Com::*;
use kit::windows::Win32::UI::Shell::SHCreateMemStream;
use kit::windows::core::Interface;
use kit::{archive, sign};
use std::error::Error;
use std::fs;
use std::path::Path;

const SETUP: &str = "macos-theme-for-windows-setup.exe";

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("keygen") => keygen(args.get(1).ok_or("개인 키를 저장할 경로가 필요합니다")?),
        Some("icon") => icon(),
        Some("pack") => pack(args.get(1).map_or("target/release/macos-theme.exe", String::as_str), args.get(2).map_or("target/dll/macos_theme_frame.dll", String::as_str)),
        _ => Err("사용법: cargo xtask keygen <파일> | icon | pack [실행 파일] [DLL]".into()),
    }
}

fn keygen(path: &str) -> Result<(), Box<dyn Error>> {
    // 이미 배포한 키를 덮어쓰면 기존 사용자가 업데이트를 받을 수 없다.
    if Path::new(path).exists() {
        return Err("이미 키 파일이 있어 덮어쓰지 않습니다".into());
    }
    let (private, public) = sign::generate()?;
    fs::write(path, sign::to_hex(&private))?;
    fs::write("assets/update-key.pub", sign::to_hex(&public))?;
    println!("개인 키: {path}\n공개 키: assets/update-key.pub");
    Ok(())
}

fn icon() -> Result<(), Box<dyn Error>> {
    const SIZES: [u32; 9] = [16, 20, 24, 32, 40, 48, 64, 128, 256];
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let images = SIZES.iter().map(|s| logo_png(*s)).collect::<Result<Vec<_>, _>>()?;
    let mut out = [0u16, 1, SIZES.len() as u16].iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let mut at = (6 + 16 * SIZES.len()) as u32;
    for (s, png) in SIZES.iter().zip(&images) {
        // 256은 한 바이트에 담기지 않아 0으로 적는 것이 ICO 규칙이다.
        out.extend([*s as u8, *s as u8, 0, 0, 1, 0, 32, 0]);
        out.extend((png.len() as u32).to_le_bytes());
        out.extend(at.to_le_bytes());
        at += png.len() as u32;
    }
    out.extend(images.concat());
    fs::write("assets/app.ico", out)?;
    fs::write("assets/logo.png", logo_png(256)?)?;
    println!("assets/app.ico, assets/logo.png");
    Ok(())
}
fn logo_png(size: u32) -> Result<Vec<u8>, Box<dyn Error>> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let bmp = wic.CreateBitmap(size, size, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnDemand)?;
        let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let target = d2d.CreateWicBitmapRenderTarget(&bmp, &Default::default())?;
        let dc: ID2D1DeviceContext = target.cast()?;
        dc.BeginDraw();
        dc.Clear(None);
        let m = (size as f32 * 0.04).round();
        kit::icons::tile(&kit::gfx::Canvas::new(&dc, &d2d), m, m, size as f32 - m * 2.0)?;
        dc.EndDraw(None, None)?;
        let stream = SHCreateMemStream(None).ok_or("스트림")?;
        let enc = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        enc.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or("프레임")?;
        frame.Initialize(None)?;
        frame.WriteSource(&bmp, std::ptr::null())?;
        frame.Commit()?;
        enc.Commit()?;
        let mut len = 0;
        stream.Seek(0, STREAM_SEEK_END, Some(&mut len))?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut out = vec![0u8; len as usize];
        stream.Read(out.as_mut_ptr().cast(), len as u32, None).ok()?;
        Ok(out)
    }
}

fn pack(exe: &str, dll: &str) -> Result<(), Box<dyn Error>> {
    let version = env!("CARGO_PKG_VERSION");
    let mut files: archive::Files = vec![("version".into(), version.into())];
    let mut dirs = vec!["fonts".to_string(), "wallpapers".into()];
    for e in fs::read_dir("assets/icons")? {
        dirs.push(format!("icons/{}", e?.file_name().to_string_lossy()));
    }
    dirs.sort();
    for dir in dirs {
        let mut all: Vec<_> = fs::read_dir(format!("assets/{dir}"))?.collect::<Result<Vec<_>, _>>()?;
        all.sort_by_key(|e| e.file_name());
        for e in all {
            files.push((format!("{dir}/{}", e.file_name().to_string_lossy()), fs::read(e.path())?));
        }
    }
    // 제목 표시줄 DLL은 오류 처리 방식이 달라 `cargo build --profile dll -p frame`으로 따로 만든다.
    files.push(("macos-theme-frame.dll".into(), fs::read(dll)?));
    for f in ["LICENSE", "THIRD-PARTY.md"] {
        files.push((f.into(), fs::read(f)?));
    }
    files.push(("icons/COPYING".into(), fs::read("assets/icons-src/COPYING")?));
    let setup = archive::append(&fs::read(exe)?, &files)?;
    fs::create_dir_all("dist")?;
    fs::write(format!("dist/{SETUP}"), &setup)?;
    let sha = sign::to_hex(&sign::sha256(&setup)?);
    println!("dist/{SETUP}  {:.1} MB  sha256 {sha}", setup.len() as f64 / 1048576.0);
    let Some(key) = std::env::var("MTW_SIGN_KEY").ok().filter(|k| !k.trim().is_empty()) else {
        println!("MTW_SIGN_KEY가 없어 서명하지 않았습니다");
        return Ok(());
    };
    let key = sign::from_hex(&key).ok_or("MTW_SIGN_KEY 형식이 올바르지 않습니다")?;
    let signature = sign::sign(&key, &setup)?;
    if !sign::verify(&sign::update_key(), &setup, &signature) {
        return Err("서명 키가 앱에 들어 있는 공개 키와 짝이 맞지 않습니다".into());
    }
    let latest = serde_json::json!({ "version": version, "sha256": sha, "signature": sign::to_hex(&signature) });
    fs::write("dist/latest.json", serde_json::to_string_pretty(&latest)?)?;
    println!("dist/latest.json 서명 완료");
    Ok(())
}
