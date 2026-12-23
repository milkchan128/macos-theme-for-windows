//! 파일 탐색기의 XAML 화면을 바꾼다. Windows가 개발 도구용으로 공개한 XAML 진단 API만 쓰고,
//! 바꾼 속성을 모두 기억해 두었다가 되돌린다.
#![allow(non_snake_case)]
use crate::{guard, module, rules};
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Ole::{IObjectWithSite, IObjectWithSite_Impl};
use windows::Win32::System::Threading::*;
use windows::core::*;

pub type Handle = u64;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Relation {
    pub parent: Handle,
    pub child: Handle,
    pub index: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Source {
    file: PCWSTR,
    line: u32,
    column: u32,
    position: u32,
    hash: PCWSTR,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Element {
    pub handle: Handle,
    source: Source,
    pub kind: PCWSTR,
    pub name: PCWSTR,
    pub children: u32,
}

#[interface("AA7A8931-80E4-4FEC-8F3B-553F87B4966E")]
pub unsafe trait ITreeCallback: IUnknown {
    unsafe fn OnVisualTreeChange(&self, relation: Relation, element: Element, mutation: i32) -> HRESULT;
}
#[interface("BAD9EB88-AE77-4397-B948-5FA2DB0A19EA")]
pub unsafe trait ITreeCallback2: ITreeCallback {
    unsafe fn OnElementStateChanged(&self, element: Handle, state: i32, context: PCWSTR) -> HRESULT;
}
#[interface("A593B11A-D17F-48BB-8F66-83910731C8A5")]
pub unsafe trait ITree: IUnknown {
    unsafe fn AdviseVisualTreeChange(&self, callback: *mut c_void) -> HRESULT;
    unsafe fn UnadviseVisualTreeChange(&self, callback: *mut c_void) -> HRESULT;
    unsafe fn GetEnums(&self, count: *mut u32, enums: *mut *mut c_void) -> HRESULT;
    unsafe fn CreateInstance(&self, kind: *const u16, value: *const u16, out: *mut Handle) -> HRESULT;
    unsafe fn GetPropertyValuesChain(&self, h: Handle, sources: *mut u32, s: *mut *mut c_void, count: *mut u32, v: *mut *mut c_void) -> HRESULT;
    unsafe fn SetProperty(&self, h: Handle, value: Handle, index: u32) -> HRESULT;
    unsafe fn ClearProperty(&self, h: Handle, index: u32) -> HRESULT;
    unsafe fn GetCollectionCount(&self, h: Handle, n: *mut u32) -> HRESULT;
    unsafe fn GetCollectionElements(&self, h: Handle, start: u32, n: *mut u32, v: *mut *mut c_void) -> HRESULT;
    unsafe fn AddChild(&self, parent: Handle, child: Handle, index: u32) -> HRESULT;
    unsafe fn RemoveChild(&self, parent: Handle, index: u32) -> HRESULT;
    unsafe fn ClearChildren(&self, parent: Handle) -> HRESULT;
}
#[interface("130F5136-EC43-4F61-89C7-9801A36D2E95")]
pub unsafe trait ITree2: ITree {
    unsafe fn GetPropertyIndex(&self, h: Handle, name: PCWSTR, index: *mut u32) -> HRESULT;
    unsafe fn GetProperty(&self, h: Handle, index: u32, value: *mut Handle) -> HRESULT;
    unsafe fn ReplaceResource(&self, dictionary: Handle, key: Handle, value: Handle) -> HRESULT;
    unsafe fn RenderTargetBitmap(&self, h: Handle, options: i32, w: u32, hh: u32, out: *mut *mut c_void) -> HRESULT;
}

#[interface("18C9E2B6-3F43-4116-9F2B-FF935D7770D2")]
pub unsafe trait IDiagnostics: IUnknown {
    unsafe fn GetDispatcher(&self, out: *mut *mut c_void) -> HRESULT;
    unsafe fn GetUiLayer(&self, out: *mut *mut c_void) -> HRESULT;
    unsafe fn GetApplication(&self, out: *mut *mut c_void) -> HRESULT;
    unsafe fn GetIInspectableFromHandle(&self, h: Handle, out: *mut *mut c_void) -> HRESULT;
    unsafe fn GetHandleFromIInspectable(&self, object: *mut c_void, out: *mut Handle) -> HRESULT;
}

const CLASS: GUID = GUID::from_u128(0x6d61634f_5468_656d_4578_706c6f726572);
static STARTED: AtomicBool = AtomicBool::new(false);
/// 되돌릴 때 쓰는 진단 서비스(ITree2). 탐색기가 끝날 때까지 놓지 않는다.
static TREE: AtomicIsize = AtomicIsize::new(0);

/// 우리가 바꾼 속성
#[derive(Clone)]
struct Change {
    index: u32,
    /// 원래 값. 핸들만 적어 두면 XAML이 값을 없앨 수 있으므로 객체를 붙잡아 둔다.
    old: Option<Kept>,
    /// 바꿀 때 어두운 모드였는지. 테마가 바뀐 뒤에는 원래 색이 맞지 않는다.
    dark: bool,
}
#[derive(Clone)]
struct Kept(IUnknown);
// 요소와 같은 스레드에서만 꺼내 쓴다.
unsafe impl Send for Kept {}

#[derive(Clone)]
struct Node {
    handle: Handle,
    parent: Handle,
    kind: String,
    name: String,
    /// 요소가 있는 창의 스레드. 요소는 그 스레드에서만 만진다.
    thread: u32,
    changed: Vec<Change>,
}
static NODES: Mutex<Vec<Node>> = Mutex::new(vec![]);
/// 지금 꾸미고 있는 창의 스레드. 여기 없는 스레드의 요소는 적어 두기만 한다.
static ON: Mutex<Vec<u32>> = Mutex::new(vec![]);

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn read(p: PCWSTR) -> String {
    if p.is_null() { String::new() } else { unsafe { p.to_string() }.unwrap_or_default() }
}

/// 탐색기 창의 스레드에서 부른다. 창마다 불려도 한 번만 시작한다.
pub fn start() {
    if let Ok(mut on) = ON.lock() {
        on.push(unsafe { GetCurrentThreadId() });
    }
    if STARTED.swap(true, Ordering::SeqCst) {
        // 껐다가 다시 켰거나 두 번째 창이 열렸다.
        return reapply();
    }
    unsafe {
        // 화면 스레드에서 바로 부르면 서로 기다리다 멈출 수 있다.
        let _ = CreateThread(None, 0, Some(connect), None, Default::default(), None);
    }
}
type Initialize = unsafe extern "system" fn(PCWSTR, u32, PCWSTR, PCWSTR, GUID, PCWSTR) -> HRESULT;
unsafe extern "system" fn connect(_: *mut c_void) -> u32 {
    guard((), || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        // 탐색기가 이미 쓰고 있는 WinUI 안에서 찾는다. 새로 싣지 않고, 창보다 늦게 실리므로 조금 기다린다.
        let mut found = None;
        for _ in 0..40 {
            found = GetModuleHandleW(w!("Microsoft.Internal.FrameworkUdk.dll")).ok();
            if found.is_some() {
                break;
            }
            Sleep(250);
        }
        let Some(f) = found.and_then(|m| GetProcAddress(m, s!("InitializeXamlDiagnosticsEx"))) else {
            rules::note(&format!("XAML 진단 없음: {found:?}"));
            STARTED.store(false, Ordering::SeqCst);
            return;
        };
        let f: Initialize = std::mem::transmute(f);
        let mut path = [0u16; 1024];
        GetModuleFileNameW(Some(module(GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT)), &mut path);
        // 화면이 만들어진 뒤에야 연결할 수 있다. 연결 이름의 번호는 프로세스 안에서 만든 화면 순서다.
        for _ in 0..40 {
            for i in 1..=50 {
                let name = wide(&format!("WinUIVisualDiagConnection{i}"));
                let r = f(PCWSTR(name.as_ptr()), GetCurrentProcessId(), w!(""), PCWSTR(path.as_ptr()), CLASS, w!(""));
                if r != ERROR_NOT_FOUND.to_hresult() {
                    rules::note(&format!("XAML 연결 {i}: {r:?}"));
                    return;
                }
            }
            Sleep(500);
        }
        rules::note("XAML 연결 실패");
        STARTED.store(false, Ordering::SeqCst);
    });
    0
}

#[implement(IClassFactory)]
struct Factory;
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, _: Ref<IUnknown>, iid: *const GUID, out: *mut *mut c_void) -> Result<()> {
        let u: IUnknown = Site.into();
        unsafe { u.query(iid, out).ok() }
    }
    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(class: *const GUID, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
    unsafe {
        if class.is_null() || *class != CLASS {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let u: IUnknown = Factory.into();
        u.query(iid, out)
    }
}

#[implement(IObjectWithSite)]
struct Site;
impl IObjectWithSite_Impl for Site_Impl {
    fn SetSite(&self, site: Ref<IUnknown>) -> Result<()> {
        guard((), || {
            let Some(tree) = site.as_ref().and_then(|s| s.cast::<ITree2>().ok()) else { return };
            TREE.store(tree.into_raw() as isize, Ordering::SeqCst);
            // 여기서 바로 구독하면 화면 스레드를 기다리다 멈추는 경우가 있어 따로 부른다.
            let _ = unsafe { CreateThread(None, 0, Some(subscribe), None, Default::default(), None) };
        });
        Ok(())
    }
    fn GetSite(&self, _: *const GUID, _: *mut *mut c_void) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}
unsafe extern "system" fn subscribe(_: *mut c_void) -> u32 {
    guard((), || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let cb: ITreeCallback2 = Watcher.into();
        if let Some(t) = tree() {
            let r = t.AdviseVisualTreeChange(cb.as_raw());
            rules::note(&format!("화면 구독: {r:?}"));
        }
        // 진단 서비스가 참조를 늘리지 않는 경우에 대비해 끝까지 살려 둔다.
        std::mem::forget(cb);
    });
    0
}
fn tree() -> Option<ITree2> {
    let p = TREE.load(Ordering::SeqCst) as *mut c_void;
    unsafe { ITree2::from_raw_borrowed(&p) }.cloned()
}

#[implement(ITreeCallback2, ITreeCallback)]
struct Watcher;
impl ITreeCallback_Impl for Watcher_Impl {
    unsafe fn OnVisualTreeChange(&self, r: Relation, e: Element, mutation: i32) -> HRESULT {
        guard((), || {
            if mutation == 0 {
                added(r, e);
            } else if let Ok(mut n) = NODES.lock() {
                n.retain(|n| n.handle != e.handle);
            }
        });
        S_OK
    }
}
impl ITreeCallback2_Impl for Watcher_Impl {
    unsafe fn OnElementStateChanged(&self, _: Handle, _: i32, _: PCWSTR) -> HRESULT {
        S_OK
    }
}

fn added(r: Relation, e: Element) {
    let node = Node { handle: e.handle, parent: r.parent, kind: read(e.kind), name: read(e.name), thread: unsafe { GetCurrentThreadId() }, changed: vec![] };
    let chain: Vec<(String, String)> = {
        let Ok(mut all) = NODES.lock() else { return };
        let mut fresh = node.clone();
        if let Some(i) = all.iter().position(|n| n.handle == node.handle) {
            fresh.changed = all.remove(i).changed;
        }
        all.push(fresh);
        let mut v = vec![];
        let mut at = Some(node.handle);
        while let Some(n) = at.and_then(|h| all.iter().rfind(|n| n.handle == h)) {
            v.push((n.kind.clone(), n.name.clone()));
            at = (n.parent != 0 && v.len() < 40).then_some(n.parent);
        }
        v
    };
    rules::dump(&chain);
    if !ON.lock().is_ok_and(|on| on.contains(&unsafe { GetCurrentThreadId() })) {
        return;
    }
    // 규칙은 화면 스레드에서 바로 적용한다. 잠금을 쥔 채로 부르지 않는다.
    let mut changed = vec![];
    for (name, kind, value) in rules::matching(&chain) {
        match set(node.handle, name, kind, value) {
            Ok(v) => changed.push(v),
            Err(x) => rules::note(&format!("{}#{} {name}={value}: {x}", node.kind, node.name)),
        }
    }
    if !changed.is_empty()
        && let Ok(mut all) = NODES.lock()
        && let Some(n) = all.iter_mut().rfind(|n| n.handle == node.handle) {
            // 다시 적용할 때는 처음에 적어 둔 원래 값을 지킨다.
            for c in changed {
                if !n.changed.iter().any(|o| o.index == c.index) {
                    n.changed.push(c);
                }
            }
        }
}
fn set(h: Handle, name: &str, kind: &str, value: &str) -> Result<Change> {
    let t = tree().ok_or_else(Error::empty)?;
    let (mut i, mut v, mut h0, mut old) = (0, 0, 0, None);
    unsafe {
        t.GetPropertyIndex(h, PCWSTR(wide(name).as_ptr()), &mut i).ok()?;
        let (k, s) = (BSTR::from(kind), BSTR::from(value));
        if t.GetProperty(h, i, &mut h0).is_ok() && h0 != 0 {
            let mut p = std::ptr::null_mut();
            if t.cast::<IDiagnostics>()?.GetIInspectableFromHandle(h0, &mut p).is_ok() && !p.is_null() {
                old = Some(Kept(IUnknown::from_raw(p)));
            }
        }
        t.CreateInstance(k.as_ptr(), s.as_ptr(), &mut v).ok()?;
        t.SetProperty(h, v, i).ok()?;
    }
    Ok(Change { index: i, old, dark: rules::DARK.load(Ordering::Relaxed) })
}
/// 이 스레드의 창을 더 꾸미지 않는다. 창이 닫힐 때도 부른다.
pub fn forget() {
    if let Ok(mut on) = ON.lock() {
        on.retain(|t| *t != unsafe { GetCurrentThreadId() });
    }
}
/// 이 창의 바꾼 속성을 모두 원래 값으로 돌린다. 탐색기 창의 스레드에서 부른다.
pub fn restore() {
    forget();
    let Some(t) = tree() else { return };
    let Ok(d) = t.cast::<IDiagnostics>() else { return };
    let dark = rules::DARK.load(Ordering::Relaxed);
    let me = unsafe { GetCurrentThreadId() };
    let all: Vec<(Handle, bool, Vec<Change>)> = NODES.lock().map(|mut n| n.iter_mut().filter(|n| n.thread == me).map(|n| (n.handle, n.name == "TabContainerGrid", std::mem::take(&mut n.changed))).collect()).unwrap_or_default();
    for (h, tabs, c) in all.into_iter().flat_map(|(h, tabs, c)| c.into_iter().map(move |c| (h, tabs, c))) {
        unsafe {
            let (mut now, mut old) = (0, 0);
            let _ = t.ClearProperty(h, c.index);
            // 요소에 직접 적혀 있던 값은 지우기만 하면 사라지므로 다시 넣는다. 스타일에서 온 값은 지우면 돌아온다.
            let gone = t.GetProperty(h, c.index, &mut now).is_err() || now == 0;
            let Some(k) = c.old.filter(|_| gone) else { continue };
            let found = if c.dark == dark {
                d.GetHandleFromIInspectable(k.0.as_raw(), &mut old)
            } else if tabs {
                continue;
            } else {
                // 그사이 테마가 바뀌었다. 창을 새로 열 때까지는 지금 테마에 맞는 색을 남겨 둔다.
                let (b, v) = (BSTR::from(rules::BRUSH), BSTR::from(rules::bar(dark)));
                t.CreateInstance(b.as_ptr(), v.as_ptr(), &mut old)
            };
            if found.is_ok() {
                let _ = t.SetProperty(h, old, c.index);
            }
        }
    }
}
/// 색이 바뀌었거나 다시 켰을 때 지금 있는 요소에 규칙을 다시 적용한다.
pub fn reapply() {
    let me = unsafe { GetCurrentThreadId() };
    let all: Vec<Node> = NODES.lock().map(|n| n.iter().filter(|n| n.thread == me).cloned().collect()).unwrap_or_default();
    for n in all {
        let e = (wide(&n.kind), wide(&n.name));
        let none = Source { file: PCWSTR::null(), line: 0, column: 0, position: 0, hash: PCWSTR::null() };
        added(Relation { parent: n.parent, child: n.handle, index: 0 }, Element { handle: n.handle, source: none, kind: PCWSTR(e.0.as_ptr()), name: PCWSTR(e.1.as_ptr()), children: 0 });
    }
}
