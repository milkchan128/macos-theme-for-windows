//! 창 서브클래싱. 구형 comctl32(5.82)를 쓰는 프로그램에는 일부 함수가 이름으로 공개되어 있지 않아 번호로 찾는다.
#![allow(non_snake_case, clippy::missing_transmute_annotations)]
use std::sync::OnceLock;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::*;
use windows::core::*;

type Proc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM, usize, usize) -> LRESULT;
struct Table {
    set: unsafe extern "system" fn(HWND, Proc, usize, usize) -> BOOL,
    get: unsafe extern "system" fn(HWND, Proc, usize, *mut usize) -> BOOL,
    remove: unsafe extern "system" fn(HWND, Proc, usize) -> BOOL,
    next: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
}
fn table() -> Option<&'static Table> {
    static T: OnceLock<Option<Table>> = OnceLock::new();
    T.get_or_init(|| unsafe {
        let m = LoadLibraryW(w!("comctl32.dll")).ok()?;
        let f = |n: usize| GetProcAddress(m, PCSTR(n as *const u8));
        Some(Table { set: std::mem::transmute(f(410)?), get: std::mem::transmute(f(411)?), remove: std::mem::transmute(f(412)?), next: std::mem::transmute(f(413)?) })
    })
    .as_ref()
}
pub unsafe fn SetWindowSubclass(h: HWND, p: Proc, id: usize, data: usize) -> bool {
    table().is_some_and(|t| unsafe { (t.set)(h, p, id, data) }.as_bool())
}
pub unsafe fn GetWindowSubclass(h: HWND, p: Proc, id: usize, data: &mut usize) -> bool {
    table().is_some_and(|t| unsafe { (t.get)(h, p, id, data) }.as_bool())
}
pub unsafe fn RemoveWindowSubclass(h: HWND, p: Proc, id: usize) {
    if let Some(t) = table() {
        let _ = unsafe { (t.remove)(h, p, id) };
    }
}
/// 서브클래싱에 성공한 창에서만 불리므로 표가 항상 있다.
pub unsafe fn DefSubclassProc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    table().map_or(LRESULT(0), |t| unsafe { (t.next)(h, msg, wp, lp) })
}
