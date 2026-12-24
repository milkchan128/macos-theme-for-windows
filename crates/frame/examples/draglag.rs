//! 마우스로 창을 좌우로 끌면서, 화면에 나간 프레임마다 신호등과 앱 본문의 간격이 그대로인지 센다(s23).
//! `cargo build --release -p frame --example draglag`로 만든다. 화면에서는 두 줄만 읽고 아무것도 저장하지 않는다.
//! 사용법: draglag <잡을 x> <잡을 y> <신호등 y> <본문 y> <신호등 색> <본문 색> <끄는 폭> <초>
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

static STOP: AtomicBool = AtomicBool::new(false);

/// `color`가 `n`픽셀 이어지는 첫 자리
fn find(row: &[u32], color: u32, n: usize) -> Option<i32> {
    row.windows(n).position(|q| q.iter().all(|x| x & 0xFFFFFF == color)).map(|v| v as i32)
}
/// 멈출 때까지 새 프레임마다 (신호등, 본문)의 x좌표를 모은다.
fn capture(ys: [i32; 2], colors: [u32; 2]) -> Result<Vec<(i32, i32)>> {
    let mut found = vec![];
    unsafe {
        let mut d3d = None;
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None)?;
        let d3d = d3d.ok_or(E_FAIL)?;
        let ctx = d3d.GetImmediateContext()?;
        let out: IDXGIOutput1 = d3d.cast::<IDXGIDevice>()?.GetAdapter()?.EnumOutputs(0)?.cast()?;
        let screen = out.GetDesc()?.DesktopCoordinates;
        let width = (screen.right - screen.left) as u32;
        let dup = out.DuplicateOutput(&d3d)?;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: 2,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut rows = None;
        d3d.CreateTexture2D(&desc, None, Some(&mut rows))?;
        let rows = rows.ok_or(E_FAIL)?;
        while !STOP.load(Relaxed) {
            let (mut info, mut frame) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            if dup.AcquireNextFrame(20, &mut info, &mut frame).is_err() {
                continue;
            }
            if let Some(frame) = frame.filter(|_| info.LastPresentTime != 0) {
                let image: ID3D11Texture2D = frame.cast()?;
                for (n, y) in ys.into_iter().enumerate() {
                    let y = (y - screen.top) as u32;
                    let line = D3D11_BOX { left: 0, top: y, front: 0, right: width, bottom: y + 1, back: 1 };
                    ctx.CopySubresourceRegion(&rows, 0, 0, n as u32, 0, &image, 0, Some(&line));
                }
                let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                ctx.Map(&rows, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
                let row = |n: usize| std::slice::from_raw_parts((map.pData as *const u8).add(n * map.RowPitch as usize) as *const u32, width as usize);
                if let (Some(a), Some(b)) = (find(row(0), colors[0], 4), find(row(1), colors[1], 8)) {
                    found.push((a, b));
                }
                ctx.Unmap(&rows, 0);
            }
            dup.ReleaseFrame()?;
        }
    }
    Ok(found)
}
fn mouse(flags: MOUSE_EVENT_FLAGS) {
    unsafe { mouse_event(flags, 0, 0, 0, 0) }
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 8 {
        return Err("usage: draglag x y light_y body_y light_color body_color span seconds".into());
    }
    let n = |i: usize| args[i].parse::<i32>();
    let c = |i: usize| u32::from_str_radix(&args[i], 16);
    let (x, y, ys, colors, span, secs) = (n(0)?, n(1)?, [n(2)?, n(3)?], [c(4)?, c(5)?], n(6)?, n(7)? as u64);
    let pause = |ms| std::thread::sleep(Duration::from_millis(ms));
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = SetCursorPos(x, y);
    }
    pause(100);
    mouse(MOUSEEVENTF_LEFTDOWN);
    pause(60);
    let frames = std::thread::spawn(move || capture(ys, colors));
    pause(150);
    let (start, mut at, mut step) = (Instant::now(), 0, 6);
    while start.elapsed() < Duration::from_secs(secs) {
        at += step;
        if at > span || at < 0 {
            step = -step;
            at += step;
        }
        let _ = unsafe { SetCursorPos(x + at, y) };
        mouse(MOUSEEVENTF_MOVE);
        let t = Instant::now();
        while t.elapsed() < Duration::from_micros(2500) {
            std::thread::yield_now();
        }
    }
    mouse(MOUSEEVENTF_LEFTUP);
    STOP.store(true, Relaxed);
    let frames = frames.join().map_err(|_| "capture thread")??;
    let mut gaps: Vec<i32> = frames.iter().map(|f| f.0 - f.1).collect();
    gaps.sort();
    // 결과는 PowerShell 5.1의 기본 인코딩에서도 읽히게 영문으로 쓴다.
    let Some(&usual) = gaps.get(gaps.len() / 2) else { return Err("marker not found".into()) };
    let moving = frames.windows(2).filter(|w| w[0].1 != w[1].1).count();
    let off = gaps.iter().filter(|g| **g != usual).count();
    let most = gaps.iter().map(|g| (g - usual).abs()).max().unwrap_or(0);
    println!("frames {} (moving {moving}), off {off} = {:.1}%, max {most}px", gaps.len(), off as f32 * 100.0 / gaps.len() as f32);
    // 어긋난 프레임은 앞 프레임과 함께 적어, 신호등과 본문 중 어느 쪽을 잘못 찾았는지 가려낼 수 있게 한다.
    for w in frames.windows(2).filter(|w| w[1].0 - w[1].1 != usual).take(12) {
        println!("  light {} -> {}, body {} -> {}", w[0].0, w[1].0, w[0].1, w[1].1);
    }
    Ok(())
}
