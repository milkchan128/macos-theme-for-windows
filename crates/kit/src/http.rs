//! 업데이트 확인용 HTTPS GET. 서버에는 앱 이름 말고 아무 정보도 보내지 않는다.
use windows::Win32::Networking::WinHttp::*;
use windows::core::*;

struct Handle(*mut core::ffi::c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}
fn check(h: *mut core::ffi::c_void) -> Result<Handle> {
    if h.is_null() { Err(Error::from_thread()) } else { Ok(Handle(h)) }
}

pub const NOT_FOUND: HRESULT = HRESULT(0x8019_0194u32 as i32);

/// 받은 비율(0~1)을 `progress`로 알린다. `limit`보다 큰 응답은 버린다.
pub fn get(url: &str, limit: usize, mut progress: impl FnMut(f32)) -> Result<Vec<u8>> {
    let rest = url.strip_prefix("https://").ok_or_else(Error::empty)?;
    let (host, path) = rest.split_once('/').ok_or_else(Error::empty)?;
    unsafe {
        let s = check(WinHttpOpen(w!("macos-theme-updater"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(s.0, 10_000, 10_000, 15_000, 30_000)?;
        let c = check(WinHttpConnect(s.0, &HSTRING::from(host), 443, 0))?;
        let r = check(WinHttpOpenRequest(c.0, w!("GET"), &HSTRING::from(format!("/{path}")), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSendRequest(r.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut())?;
        let number = |what: u32| {
            let (mut v, mut n, mut i) = (0u32, 4u32, 0u32);
            WinHttpQueryHeaders(r.0, what | WINHTTP_QUERY_FLAG_NUMBER, None, Some((&raw mut v).cast()), &mut n, &mut i).ok().map(|_| v)
        };
        let status = number(WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
        if status != 200 {
            return Err(HRESULT(0x8019_0000u32 as i32 | status as i32).into());
        }
        let total = number(WINHTTP_QUERY_CONTENT_LENGTH).unwrap_or(0) as usize;
        let mut out = Vec::with_capacity(total.min(limit));
        let mut buf = vec![0u8; 65536];
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n)?;
            if n == 0 {
                break;
            }
            out.extend(&buf[..n as usize]);
            if out.len() > limit {
                return Err(Error::empty());
            }
            if total > 0 {
                progress(out.len() as f32 / total as f32);
            }
        }
        // 중간에 끊긴 파일을 완성된 것으로 다루지 않는다.
        if total > 0 && out.len() != total { Err(Error::empty()) } else { Ok(out) }
    }
}
