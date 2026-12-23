//! 레지스트리 읽기·쓰기 최소 도우미.
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::core::*;

pub fn user_dword(path: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, path, name, RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut n)) }.is_ok().then_some(v)
}
pub fn string(root: HKEY, path: &str, name: &str) -> Option<String> {
    let (path, name) = (HSTRING::from(path), HSTRING::from(name));
    let mut n = 0u32;
    unsafe {
        RegGetValueW(root, &path, &name, RRF_RT_REG_SZ, None, None, Some(&mut n)).ok().ok()?;
        let mut b = vec![0u16; n as usize / 2 + 1];
        n = (b.len() * 2) as u32;
        RegGetValueW(root, &path, &name, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut n)).ok().ok()?;
        b.truncate((n as usize / 2).saturating_sub(1));
        Some(String::from_utf16_lossy(&b))
    }
}
pub fn set_string(root: HKEY, path: &str, name: &str, value: &str) -> Result<()> {
    let wide: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let bytes = unsafe { std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2) };
    unsafe { RegSetKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name), REG_SZ.0, Some(bytes.as_ptr().cast()), bytes.len() as u32).ok() }
}
pub fn set_dword(root: HKEY, path: &str, name: &str, value: u32) -> Result<()> {
    unsafe { RegSetKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name), REG_DWORD.0, Some((&raw const value).cast()), 4).ok() }
}
pub fn delete_value(root: HKEY, path: &str, name: &str) {
    let _ = unsafe { RegDeleteKeyValueW(root, &HSTRING::from(path), &HSTRING::from(name)) };
}
pub fn delete_tree(root: HKEY, path: &str) {
    let _ = unsafe { RegDeleteTreeW(root, &HSTRING::from(path)) };
}
/// `path` 아래 문자열 값의 이름을 모두 읽는다.
pub fn value_names(root: HKEY, path: &str) -> Vec<String> {
    let mut key = HKEY::default();
    let mut out = vec![];
    unsafe {
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut key) != ERROR_SUCCESS {
            return out;
        }
        loop {
            let mut b = [0u16; 512];
            let mut n = b.len() as u32;
            if RegEnumValueW(key, out.len() as u32, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&b[..n as usize]));
        }
        let _ = RegCloseKey(key);
    }
    out
}
/// `path` 바로 아래 하위 키 이름.
pub fn subkeys(root: HKEY, path: &str) -> Vec<String> {
    let mut key = HKEY::default();
    let mut out = vec![];
    unsafe {
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut key) != ERROR_SUCCESS {
            return out;
        }
        loop {
            let mut b = [0u16; 256];
            let mut n = b.len() as u32;
            if RegEnumKeyExW(key, out.len() as u32, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) != ERROR_SUCCESS {
                break;
            }
            out.push(String::from_utf16_lossy(&b[..n as usize]));
        }
        let _ = RegCloseKey(key);
    }
    out
}
