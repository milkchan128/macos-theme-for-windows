//! 탐색기가 꺼내는 시스템 아이콘을 아이콘팩의 그림으로 바꾼다.
//! 탐색기의 아이콘은 모두 windows.storage.dll이 부르는 PrivateExtractIconsW 한 곳을 지난다. 시스템 파일은 그대로 두고 그 호출만 메모리에서 바꾼다.
use crate::sub::*;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::RwLock;
use std::sync::atomic::{AtomicPtr, AtomicU32, AtomicUsize, Ordering::*};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::IImageList;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

type Extract = unsafe extern "system" fn(PCWSTR, i32, i32, i32, *mut HICON, *mut u32, u32, u32) -> u32;
const ID: usize = 0x4D54_4943;

/// `<팩>\<모듈 이름>\<번호>.ico`
#[derive(Default)]
struct Pack {
    dir: PathBuf,
    ids: HashMap<String, HashSet<u32>>,
    /// 바로 전에 쓰던 팩에만 있는 번호. 원래 그림으로 되돌려야 한다.
    before: Vec<(String, u32)>,
}
static PACK: RwLock<Option<Pack>> = RwLock::new(None);
static REAL: AtomicUsize = AtomicUsize::new(0);
static SLOT: AtomicPtr<usize> = AtomicPtr::new(std::ptr::null_mut());
static BEFORE: AtomicUsize = AtomicUsize::new(0);
/// 지금 `extract` 안에 있는 스레드 수. 0이 되기 전에는 DLL을 내리지 않는다.
static INSIDE: AtomicU32 = AtomicU32::new(0);
/// 이 프로세스에서 붙어 있는 창 수. 0이 되면 호출을 되돌린다.
static WINDOWS: AtomicU32 = AtomicU32::new(0);

impl Pack {
    fn open(dir: PathBuf) -> Option<Self> {
        let mut ids = HashMap::new();
        for m in std::fs::read_dir(&dir).ok()?.flatten().filter(|e| e.path().is_dir()) {
            let set: HashSet<u32> = std::fs::read_dir(m.path())
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|f| f.file_name().to_str()?.strip_suffix(".ico")?.parse().ok())
                .collect();
            ids.insert(m.file_name().to_string_lossy().to_lowercase(), set);
        }
        (!ids.is_empty()).then_some(Self { dir, ids, before: vec![] })
    }
    fn all(&self) -> impl Iterator<Item = (&str, u32)> {
        self.ids.iter().flat_map(|(m, ids)| ids.iter().map(move |i| (m.as_str(), *i)))
    }
    fn after(mut self, old: &Pack) -> Self {
        let had = |m: &str, i: u32| self.ids.get(m).is_some_and(|s| s.contains(&i));
        let gone = old.all().chain(old.before.iter().map(|(m, i)| (m.as_str(), *i))).filter(|(m, i)| !had(m, *i));
        self.before = gone.map(|(m, i)| (m.to_string(), i)).collect();
        self
    }
    fn find(&self, module: &str, index: i32, nth: impl FnOnce(usize) -> Option<u32>) -> Option<PathBuf> {
        let name = module.rsplit(['\\', '/']).next()?.to_lowercase();
        let name = name.strip_suffix(".mun").unwrap_or(&name);
        let ids = self.ids.get(name)?;
        let id = if index < 0 { index.unsigned_abs() } else { nth(index as usize)? };
        ids.contains(&id).then(|| self.dir.join(name).join(format!("{id}.ico")))
    }
}

/// 번호 대신 몇 번째 아이콘인지로 부를 때 그 아이콘의 번호를 찾는다.
fn nth(file: PCWSTR, n: usize) -> Option<u32> {
    static SEEN: RwLock<Option<HashMap<String, Vec<u32>>>> = RwLock::new(None);
    unsafe extern "system" fn each(_: HMODULE, _: PCWSTR, name: PCWSTR, out: isize) -> BOOL {
        // 이름이 문자열이면 자리만 채운다.
        let id = if (name.0 as usize) < 0x10000 { name.0 as usize as u32 } else { u32::MAX };
        unsafe { (*(out as *mut Vec<u32>)).push(id) };
        true.into()
    }
    let key = unsafe { file.to_string().ok()? }.to_lowercase();
    if let Some(v) = SEEN.read().ok()?.as_ref().and_then(|m| m.get(&key)) {
        return v.get(n).copied();
    }
    let mut ids: Vec<u32> = vec![];
    unsafe {
        let m = LoadLibraryExW(file, None, LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE).ok()?;
        let _ = EnumResourceNamesW(Some(m), PCWSTR(14 as _), Some(each), &raw mut ids as isize);
        let _ = FreeLibrary(m);
    }
    let id = ids.get(n).copied();
    SEEN.write().ok()?.get_or_insert_default().insert(key, ids);
    id
}

unsafe extern "system" fn extract(file: PCWSTR, index: i32, cx: i32, cy: i32, icons: *mut HICON, ids: *mut u32, n: u32, flags: u32) -> u32 {
    INSIDE.fetch_add(1, AcqRel);
    let real: Extract = unsafe { std::mem::transmute(REAL.load(Acquire)) };
    let ours = crate::guard(None, || {
        if icons.is_null() || n == 0 || file.is_null() {
            return None;
        }
        let name = unsafe { file.to_string().ok()? };
        let found = PACK.read().ok()?.as_ref()?.find(&name, index, |i| nth(file, i));
        found.map(|p| HSTRING::from(p.as_os_str()))
    });
    let mut r = ours.map_or(0, |p| unsafe { real(PCWSTR(p.as_ptr()), 0, cx, cy, icons, ids, n, flags) });
    if r == 0 || r == u32::MAX {
        r = unsafe { real(file, index, cx, cy, icons, ids, n, flags) };
    }
    INSIDE.fetch_sub(1, AcqRel);
    r
}

/// 불러온 모듈의 늦은 가져오기 표에서 `name`의 주소가 적힌 칸을 찾는다.
unsafe fn slot(module: HMODULE, name: &str) -> Option<*mut usize> {
    unsafe {
        let base = module.0 as *const u8;
        let u32_at = |o: usize| base.add(o).cast::<u32>().read_unaligned() as usize;
        let pe = u32_at(0x3C);
        // PE32+ 선택 머리글의 14번째 디렉터리
        let mut d = u32_at(pe + 24 + 112 + 13 * 8);
        if d == 0 {
            return None;
        }
        while u32_at(d + 4) != 0 {
            let (iat, names) = (u32_at(d + 12), u32_at(d + 16));
            let mut i = 0;
            loop {
                let v = base.add(names + i * 8).cast::<u64>().read_unaligned();
                if v == 0 {
                    break;
                }
                if v >> 63 == 0 && std::ffi::CStr::from_ptr(base.add(v as usize + 2).cast()).to_bytes() == name.as_bytes() {
                    return Some(base.add(iat + i * 8) as *mut usize);
                }
                i += 1;
            }
            d += 32;
        }
        None
    }
}
unsafe fn write(slot: *mut usize, value: usize) -> bool {
    unsafe {
        let mut old = PAGE_PROTECTION_FLAGS::default();
        if VirtualProtect(slot.cast(), 8, PAGE_READWRITE, &mut old).is_err() {
            return false;
        }
        AtomicUsize::from_ptr(slot).store(value, Release);
        let _ = VirtualProtect(slot.cast(), 8, old, &mut old);
        true
    }
}
unsafe fn patch() -> Option<()> {
    unsafe {
        let real = GetProcAddress(GetModuleHandleW(w!("user32.dll")).ok()?, s!("PrivateExtractIconsW"))?;
        let at = slot(GetModuleHandleW(w!("windows.storage.dll")).ok()?, "PrivateExtractIconsW")?;
        REAL.store(real as usize, Release);
        BEFORE.store(*at, Release);
        SLOT.store(at, Release);
        write(at, extract as *const () as usize).then_some(())
    }
}
unsafe fn unpatch() {
    unsafe {
        let at = SLOT.swap(std::ptr::null_mut(), AcqRel);
        if !at.is_null() && *at == extract as *const () as usize {
            write(at, BEFORE.load(Acquire));
        }
    }
}

/// 큰 아이콘과 폴더 미리 보기가 저장된 파일을 지운다. Windows가 스스로 다시 만들고, 탐색기가 쓰는 중에도 지울 수 있다.
fn clear() {
    let Some(d) = std::env::var_os("LOCALAPPDATA") else { return };
    for e in std::fs::read_dir(PathBuf::from(d).join(r"Microsoft\Windows\Explorer")).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if (n.starts_with("iconcache_") || n.starts_with("thumbcache_")) && n.ends_with(".db") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}
type Proc = unsafe extern "system" fn() -> isize;
type Index = unsafe extern "system" fn(PCWSTR, i32, u32) -> i32;
type Images = unsafe extern "system" fn(i32, *const GUID, *mut *mut core::ffi::c_void) -> HRESULT;
type Notify = unsafe extern "system" fn(i32, u32, *const core::ffi::c_void, *const core::ffi::c_void);
/// 셸을 쓰지 않는 앱에도 들어가는 DLL이라 shell32를 직접 연결하지 않는다.
struct Shell {
    index: Index,
    images: Images,
    notify: Notify,
    /// 팩에 있는 (모듈 경로, 번호)
    list: Vec<(HSTRING, i32)>,
}
impl Shell {
    fn load() -> Option<Self> {
        let pack = PACK.read().ok()?;
        unsafe {
            let m = GetModuleHandleW(w!("shell32.dll")).ok()?;
            let mut b = [0u16; 260];
            let n = windows::Win32::System::SystemInformation::GetSystemDirectoryW(Some(&mut b)) as usize;
            let system = String::from_utf16_lossy(&b[..n.min(b.len())]);
            let pack = pack.as_ref()?;
            let list = pack.all().chain(pack.before.iter().map(|(m, i)| (m.as_str(), *i)));
            let list = list.map(|(m, i)| (HSTRING::from(format!(r"{system}\{m}")), -(i as i32)));
            Some(Self {
                index: std::mem::transmute::<Proc, Index>(GetProcAddress(m, s!("Shell_GetCachedImageIndexW"))?),
                images: std::mem::transmute::<Proc, Images>(GetProcAddress(m, s!("SHGetImageList"))?),
                notify: std::mem::transmute::<Proc, Notify>(GetProcAddress(m, s!("SHChangeNotify"))?),
                list: list.collect(),
            })
        }
    }
    /// 탐색기가 쓰는 네 크기(작은, 큰, 아주 큰, 점보)의 목록마다 부른다.
    fn each(&self, f: impl Fn(&IImageList, i32, PCWSTR, i32)) {
        for size in [1, 0, 2, 4] {
            let mut p = std::ptr::null_mut();
            unsafe {
                if (self.images)(size, &IImageList::IID, &mut p).is_err() || p.is_null() {
                    continue;
                }
                let all = IImageList::from_raw(p);
                for (file, id) in &self.list {
                    let file = PCWSTR(file.as_ptr());
                    let i = (self.index)(file, *id, 0);
                    if i >= 0 {
                        f(&all, i, file, *id);
                    }
                }
            }
        }
    }
    /// 모두 꺼내 저장 파일에 남긴다.
    fn warm(&self) {
        self.each(|all, i, _, _| unsafe {
            if let Ok(h) = all.GetIcon(i, 0) {
                let _ = DestroyIcon(h);
            }
        });
    }
    /// 이미 떠 있던 프로세스는 지워진 옛 저장 파일을 계속 쥐고 있어, 비우기만 하면 옛 그림을 다시 읽는다. 그래서 목록의 그림을 바로 갈아 끼운다.
    fn swap(&self) {
        self.each(|all, i, file, id| unsafe {
            let (mut cx, mut cy) = (0, 0);
            let mut h = HICON::default();
            if all.GetIconSize(&mut cx, &mut cy).is_ok() && extract(file, id, cx, cy, &mut h, std::ptr::null_mut(), 1, 0) == 1 && !h.is_invalid() {
                let _ = all.ReplaceIcon(i, h);
                let _ = DestroyIcon(h);
            }
        });
    }
    /// 목록의 그림이 바뀌어도 이미 떠 있는 창은 스스로 다시 그리지 않는다.
    fn show(&self) {
        unsafe {
            (self.notify)(0x0800_0000, 0x1000, std::ptr::null(), std::ptr::null());
            let _ = EnumWindows(Some(redraw), LPARAM(GetCurrentProcessId() as isize));
        }
    }
}
unsafe extern "system" fn redraw(h: HWND, me: LPARAM) -> BOOL {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == me.0 as u32 {
            let _ = RedrawWindow(Some(h), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
            let _ = EnumChildWindows(Some(h), Some(refresh), LPARAM(0));
        }
    }
    true.into()
}
/// 폴더 보기는 꺼내 둔 그림을 따로 들고 있어 F5와 같은 명령으로 다시 읽게 한다.
unsafe extern "system" fn refresh(h: HWND, _: LPARAM) -> BOOL {
    const REFRESH: usize = 41504;
    let mut b = [0u16; 32];
    unsafe {
        let n = GetClassNameW(h, &mut b) as usize;
        if String::from_utf16_lossy(&b[..n]) == "SHELLDLL_DefView" {
            let _ = PostMessageW(Some(h), WM_COMMAND, WPARAM(REFRESH), LPARAM(0));
        }
    }
    true.into()
}
fn with_shell(f: impl FnOnce(&Shell)) {
    crate::guard((), || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if let Some(s) = Shell::load() {
            f(&s);
        }
        CoUninitialize();
    });
}

/// 우리 프로세스에서 부른다. 저장 파일을 비우고 팩의 그림으로 채워, 새로 뜨는 탐색기와 파일 대화 상자가 처음부터 팩의 그림을 쓰게 한다.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn icons_store(dir: PCWSTR) -> bool {
    crate::guard(false, || unsafe {
        let Some(pack) = Pack::open(PathBuf::from(dir.to_string().unwrap_or_default())) else { return false };
        let loaded = LoadLibraryW(w!("shell32.dll")).is_ok() && LoadLibraryW(w!("windows.storage.dll")).is_ok();
        if !loaded || patch().is_none() {
            return false;
        }
        if let Ok(mut p) = PACK.write() {
            *p = Some(pack);
        }
        clear();
        with_shell(|s| s.warm());
        true
    })
}
/// 새 팩을 다 붙인 뒤 탐색기 프로세스마다 부른다.
unsafe extern "system" fn renew(_: *mut core::ffi::c_void) -> u32 {
    with_shell(|s| {
        s.swap();
        s.show();
    });
    unsafe { FreeLibraryAndExitThread(crate::module(GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT), 0) }
}

/// 아이콘을 쓰는 탐색기 창에 붙는다. `lp`는 팩 폴더가 적힌 전역 아톰이다.
/// 폴더 창은 바탕 화면과 다른 프로세스에서 뜨기도 하므로 창마다 붙고, 호출은 프로세스에서 한 번만 바꾼다.
pub fn attach(owner: HWND, lp: LPARAM) -> bool {
    unsafe {
        let mut b = [0u16; 512];
        let n = windows::Win32::System::DataExchange::GlobalGetAtomNameW(lp.0 as u16, &mut b) as usize;
        let Some(pack) = Pack::open(PathBuf::from(String::from_utf16_lossy(&b[..n]))) else { return false };
        let Ok(mut p) = PACK.write() else { return false };
        *p = Some(match &*p {
            Some(old) if old.dir != pack.dir => pack.after(old),
            _ => pack,
        });
        drop(p);
        let mut data = 0;
        if GetWindowSubclass(owner, window_proc, ID, &mut data) {
            return true;
        }
        if SLOT.load(Acquire).is_null() && patch().is_none() {
            return false;
        }
        if !SetWindowSubclass(owner, window_proc, ID, 0) {
            return false;
        }
        WINDOWS.fetch_add(1, AcqRel);
        crate::module(0);
        true
    }
}
/// 떼라는 메시지로 떨어지면 `told`가 true. 이때만 저장된 그림을 원래대로 돌린다.
unsafe fn detach(h: HWND, told: bool) {
    unsafe {
        RemoveWindowSubclass(h, window_proc, ID);
        let last = WINDOWS.fetch_sub(1, AcqRel) == 1;
        if last {
            unpatch();
        }
        let desktop = FindWindowW(w!("Progman"), None).is_ok_and(|d| d == h);
        let what = if told && last { 1 + desktop as usize } else { 0 };
        let _ = CreateThread(None, 0, Some(leave), Some(what as *const _), Default::default(), None);
    }
}
unsafe extern "system" fn window_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        if msg == crate::message() {
            crate::guard((), || match wp.0 {
                crate::DETACH | crate::ICONS_OFF => detach(h, true),
                crate::ICONS_NEW => {
                    crate::module(0);
                    let _ = CreateThread(None, 0, Some(renew), None, Default::default(), None);
                }
                _ => {}
            });
        } else if msg == WM_NCDESTROY {
            crate::guard((), || detach(h, false));
        }
        DefSubclassProc(h, msg, wp, lp)
    }
}
/// `what`: 0 그냥 나간다, 1 이 프로세스의 그림을 되돌린다, 2 저장 파일도 비운다
unsafe extern "system" fn leave(what: *mut core::ffi::c_void) -> u32 {
    unsafe {
        let what = what as usize;
        // 모든 탐색기 프로세스가 떨어진 뒤에 저장 파일을 비우고, 그 뒤에 각자 다시 꺼낸다.
        Sleep(400);
        if what == 2 {
            clear();
        }
        Sleep(300);
        if what > 0 {
            with_shell(|s| {
                // 그사이 다시 붙었으면 그대로 둔다.
                if WINDOWS.load(Acquire) > 0 {
                    return;
                }
                if let Ok(mut p) = PACK.write() {
                    *p = None;
                }
                s.swap();
                s.show();
            });
        }
        loop {
            Sleep(2000);
            if INSIDE.load(Acquire) == 0 {
                break;
            }
        }
        FreeLibraryAndExitThread(crate::module(GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT), 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pack() -> Pack {
        Pack { dir: r"C:\p".into(), ids: [("imageres.dll".to_string(), HashSet::from([3, 184]))].into(), before: vec![] }
    }
    #[test]
    fn 경로와_번호로_그림을_찾는다() {
        let p = pack();
        let want = Some(PathBuf::from(r"C:\p\imageres.dll\3.ico"));
        assert_eq!(p.find(r"C:\Windows\System32\ImageRes.dll", -3, |_| None), want);
        assert_eq!(p.find(r"C:\Windows\SystemResources\imageres.dll.mun", -3, |_| None), want);
        assert_eq!(p.find("imageres.dll", 1, |i| [2, 3].get(i).copied()), want);
        assert_eq!(p.find("imageres.dll", -4, |_| None), None);
        assert_eq!(p.find(r"C:\app\my.dll", -3, |_| None), None);
    }
    #[test]
    fn 팩을_바꾸면_새_팩에_없는_번호를_기억한다() {
        let next = Pack { ids: [("imageres.dll".to_string(), HashSet::from([3]))].into(), ..Default::default() };
        let next = next.after(&pack());
        assert_eq!(next.before, [("imageres.dll".to_string(), 184)]);
        // 다시 그 번호가 있는 팩으로 바꾸면 되돌릴 것이 없다.
        assert!(pack().after(&next).before.is_empty());
    }
    #[test]
    fn 바꿀_자리를_찾는다() {
        unsafe {
            let m = LoadLibraryW(w!("windows.storage.dll")).unwrap();
            assert!(slot(m, "PrivateExtractIconsW").is_some());
            assert!(slot(m, "없는함수").is_none());
        }
    }
    #[test]
    fn 몇_번째_아이콘인지로_번호를_찾는다() {
        let f = w!(r"C:\Windows\System32\imageres.dll");
        // 이름이 문자열인 아이콘이 앞에 오고, 번호를 쓰는 아이콘은 2번부터다.
        assert_eq!((0..20).filter_map(|i| nth(f, i)).find(|id| *id != u32::MAX), Some(2));
        assert_eq!(nth(f, 100_000), None);
    }
}
