//! Logging `hid.dll` proxy (32-bit) for tracing the vendor app.
//!
//! Drop `hid.dll` (this crate) plus a copy of `SysWOW64\hid.dll` renamed to
//! `hidorig.dll` next to a *copy* of `DeviceDriver.exe`. Untouched exports are
//! forwarded to `hidorig.dll` (see `build.rs`); `HidD_SetFeature`,
//! `HidD_GetFeature`, `HidD_SetOutputReport` and `HidD_GetInputReport` are
//! logged. On load, the exe's KERNEL32 IAT entries for `CreateFileA/W`,
//! `DeviceIoControl`, `WriteFile` and `ReadFile` are patched so feature GETs
//! (IOCTL 0xB0192), output reports and reads are logged too.
//!
//! Log: `%TEMP%\ek375_hidlog.txt`, one line per call:
//! `<ms since load> <tid> <op> <path> ok=<r> len=<n> <hex>`.
#![allow(non_snake_case, clippy::missing_safety_doc)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::io::Write;
use std::sync::{Mutex, OnceLock};

type H = *mut c_void;
type Bool = i32;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryW(name: *const u16) -> H;
    fn GetProcAddress(m: H, name: *const u8) -> *const c_void;
    fn GetModuleHandleW(name: *const u16) -> H;
    fn VirtualProtect(addr: *mut c_void, size: usize, new: u32, old: *mut u32) -> Bool;
    fn GetCurrentThreadId() -> u32;
    fn GetLastError() -> u32;
    fn SetLastError(e: u32);
    fn QueryPerformanceCounter(v: *mut i64) -> Bool;
    fn QueryPerformanceFrequency(v: *mut i64) -> Bool;
    fn CreateFileA(n: *const u8, a: u32, s: u32, sec: *const c_void, d: u32, f: u32, t: H) -> H;
    fn CreateFileW(n: *const u16, a: u32, s: u32, sec: *const c_void, d: u32, f: u32, t: H) -> H;
    fn DeviceIoControl(h: H, code: u32, inb: *const u8, inl: u32, outb: *mut u8, outl: u32, ret: *mut u32, ov: *mut c_void) -> Bool;
    fn WriteFile(h: H, b: *const u8, n: u32, w: *mut u32, ov: *mut c_void) -> Bool;
    fn ReadFile(h: H, b: *mut u8, n: u32, r: *mut u32, ov: *mut c_void) -> Bool;
    fn GetOverlappedResult(h: H, ov: *mut c_void, n: *mut u32, wait: Bool) -> Bool;
}

struct State {
    file: std::fs::File,
    paths: HashMap<usize, String>,
    t0: i64,
    freq: i64,
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();

fn state() -> &'static Mutex<State> {
    STATE.get_or_init(|| {
        let path = std::env::temp_dir().join("ek375_hidlog.txt");
        let file = std::fs::OpenOptions::new().create(true).append(true).open(path).expect("log");
        let (mut t0, mut freq) = (0i64, 1i64);
        unsafe {
            QueryPerformanceCounter(&mut t0);
            QueryPerformanceFrequency(&mut freq);
        }
        Mutex::new(State { file, paths: HashMap::new(), t0, freq })
    })
}

fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 3);
    for x in b {
        s.push_str(&format!("{x:02X} "));
    }
    s.trim_end().to_string()
}

fn log(op: &str, h: H, ok: i64, data: &[u8]) {
    let err = unsafe { GetLastError() };
    if let Ok(mut st) = state().lock() {
        let mut now = 0i64;
        unsafe { QueryPerformanceCounter(&mut now) };
        let ms = (now - st.t0) as f64 * 1000.0 / st.freq as f64;
        let path = st.paths.get(&(h as usize)).cloned().unwrap_or_else(|| format!("h{:X}", h as usize));
        let tid = unsafe { GetCurrentThreadId() };
        let line = format!("{ms:10.3} {tid:5} {op} {path} ok={ok} len={} {}\n", data.len(), hex(data));
        let _ = st.file.write_all(line.as_bytes());
        let _ = st.file.flush();
    }
    unsafe { SetLastError(err) };
}

fn note(text: &str) {
    if let Ok(mut st) = state().lock() {
        let _ = st.file.write_all(format!("# {text}\n").as_bytes());
        let _ = st.file.flush();
    }
}

fn short_path(p: &str) -> String {
    // keep `vid_..&pid_..&mi_..&col..` part and the instance tail
    let l = p.to_ascii_lowercase();
    match l.find("vid_") {
        Some(i) => p[i..].to_string(),
        None => p.to_string(),
    }
}

// --- real hid.dll ---------------------------------------------------------

static ORIG: OnceLock<usize> = OnceLock::new();

unsafe fn orig(name: &str) -> *const c_void {
    let m = *ORIG.get_or_init(|| {
        let w: Vec<u16> = "hidorig.dll".encode_utf16().chain([0]).collect();
        LoadLibraryW(w.as_ptr()) as usize
    });
    let n: Vec<u8> = name.bytes().chain([0]).collect();
    GetProcAddress(m as H, n.as_ptr())
}

type SetGetFn = unsafe extern "system" fn(H, *mut u8, u32) -> u8;

mod names {
    include!(concat!(env!("OUT_DIR"), "/names.rs"));
}

/// Real addresses of the forwarded exports, indexed like `names::FORWARD`.
#[no_mangle]
static mut FWD_TABLE: [usize; 64] = [0; 64];

std::arch::global_asm!(include_str!(concat!(env!("OUT_DIR"), "/stubs.s")), tbl = sym FWD_TABLE);

unsafe fn fill_forward_table() {
    for (i, name) in names::FORWARD.iter().enumerate() {
        FWD_TABLE[i] = orig(name) as usize;
    }
}

#[export_name = "HidD_SetFeature"]
pub unsafe extern "system" fn proxy_HidD_SetFeature(h: H, b: *mut u8, n: u32) -> u8 {
    let f: SetGetFn = std::mem::transmute(orig("HidD_SetFeature"));
    let data = std::slice::from_raw_parts(b, n as usize).to_vec();
    let r = f(h, b, n);
    log("SET_FEATURE", h, r as i64, &data);
    r
}

#[export_name = "HidD_GetFeature"]
pub unsafe extern "system" fn proxy_HidD_GetFeature(h: H, b: *mut u8, n: u32) -> u8 {
    let f: SetGetFn = std::mem::transmute(orig("HidD_GetFeature"));
    let r = f(h, b, n);
    log("GET_FEATURE", h, r as i64, std::slice::from_raw_parts(b, n as usize));
    r
}

#[export_name = "HidD_SetOutputReport"]
pub unsafe extern "system" fn proxy_HidD_SetOutputReport(h: H, b: *mut u8, n: u32) -> u8 {
    let f: SetGetFn = std::mem::transmute(orig("HidD_SetOutputReport"));
    let data = std::slice::from_raw_parts(b, n as usize).to_vec();
    let r = f(h, b, n);
    log("SET_OUTPUT", h, r as i64, &data);
    r
}

#[export_name = "HidD_GetInputReport"]
pub unsafe extern "system" fn proxy_HidD_GetInputReport(h: H, b: *mut u8, n: u32) -> u8 {
    let f: SetGetFn = std::mem::transmute(orig("HidD_GetInputReport"));
    let r = f(h, b, n);
    log("GET_INPUT", h, r as i64, std::slice::from_raw_parts(b, n as usize));
    r
}

// --- kernel32 hooks (exe IAT) ---------------------------------------------

unsafe fn remember(h: H, path: String) {
    if h as isize != -1 && !h.is_null() {
        if let Ok(mut st) = state().lock() {
            st.paths.insert(h as usize, short_path(&path));
        }
        log("OPEN", h, 1, &[]);
    }
}

unsafe extern "system" fn hook_CreateFileA(n: *const u8, a: u32, s: u32, sec: *const c_void, d: u32, f: u32, t: H) -> H {
    let h = CreateFileA(n, a, s, sec, d, f, t);
    if !n.is_null() {
        let p = std::ffi::CStr::from_ptr(n as *const i8).to_string_lossy().into_owned();
        if p.to_ascii_lowercase().contains("hid#") || p.starts_with("\\\\?\\") {
            remember(h, p);
        }
    }
    h
}

unsafe extern "system" fn hook_CreateFileW(n: *const u16, a: u32, s: u32, sec: *const c_void, d: u32, f: u32, t: H) -> H {
    let h = CreateFileW(n, a, s, sec, d, f, t);
    if !n.is_null() {
        let mut len = 0;
        while *n.add(len) != 0 {
            len += 1;
        }
        let p = String::from_utf16_lossy(std::slice::from_raw_parts(n, len));
        if p.to_ascii_lowercase().contains("hid#") {
            remember(h, p);
        }
    }
    h
}

unsafe extern "system" fn hook_DeviceIoControl(
    h: H, code: u32, inb: *const u8, inl: u32, outb: *mut u8, outl: u32, ret: *mut u32, ov: *mut c_void,
) -> Bool {
    let input = if inb.is_null() { Vec::new() } else { std::slice::from_raw_parts(inb, inl as usize).to_vec() };
    let r = DeviceIoControl(h, code, inb, inl, outb, outl, ret, ov);
    let err = GetLastError();
    let mut n = if r != 0 && !ret.is_null() { *ret } else { 0 };
    let mut done = r != 0;
    if r == 0 && err == 997 && !ov.is_null() && code == 0xB0192 {
        // wait here so the returned feature data can be logged; the app's own
        // GetOverlappedResult then returns immediately.
        done = GetOverlappedResult(h, ov, &mut n, 1) != 0;
    }
    let name = format!("IOCTL_{code:X}");
    if !input.is_empty() {
        log(&format!("{name}_IN"), h, r as i64, &input);
    }
    if done && !outb.is_null() {
        log(&format!("{name}_OUT"), h, r as i64, std::slice::from_raw_parts(outb, (n.max(if code == 0xB0192 { outl } else { 0 })).min(outl) as usize));
    } else if input.is_empty() {
        log(&format!("{name}"), h, r as i64, &[]);
    }
    SetLastError(err);
    r
}

unsafe extern "system" fn hook_WriteFile(h: H, b: *const u8, n: u32, w: *mut u32, ov: *mut c_void) -> Bool {
    let data = std::slice::from_raw_parts(b, n as usize).to_vec();
    let r = WriteFile(h, b, n, w, ov);
    let err = GetLastError();
    log("WRITE", h, if r != 0 { 1 } else { -(err as i64) }, &data);
    SetLastError(err);
    r
}

unsafe extern "system" fn hook_ReadFile(h: H, b: *mut u8, n: u32, rd: *mut u32, ov: *mut c_void) -> Bool {
    let r = ReadFile(h, b, n, rd, ov);
    let err = GetLastError();
    if r != 0 {
        let got = if rd.is_null() { n } else { *rd };
        log("READ", h, 1, std::slice::from_raw_parts(b, got.min(n) as usize));
    }
    SetLastError(err);
    r
}

unsafe fn patch_iat() {
    let base = GetModuleHandleW(std::ptr::null()) as usize;
    let rd32 = |off: usize| *((base + off) as *const u32) as usize;
    let pe = rd32(0x3C);
    let imp_rva = rd32(pe + 0x18 + 0x60 + 8); // PE32 data directory 1
    if imp_rva == 0 {
        return;
    }
    let mut desc = base + imp_rva;
    let mut patched = Vec::new();
    loop {
        let oft = *(desc as *const u32) as usize;
        let name = *((desc + 12) as *const u32) as usize;
        let ft = *((desc + 16) as *const u32) as usize;
        if name == 0 {
            break;
        }
        let dll = std::ffi::CStr::from_ptr((base + name) as *const i8).to_string_lossy().to_ascii_lowercase();
        if dll == "kernel32.dll" && oft != 0 {
            let mut i = 0;
            loop {
                let thunk = *((base + oft + i * 4) as *const u32) as usize;
                if thunk == 0 {
                    break;
                }
                if thunk & 0x8000_0000 == 0 {
                    let fname = std::ffi::CStr::from_ptr((base + thunk + 2) as *const i8).to_string_lossy().into_owned();
                    let hook: Option<usize> = match fname.as_str() {
                        "CreateFileA" => Some(hook_CreateFileA as *const () as usize),
                        "CreateFileW" => Some(hook_CreateFileW as *const () as usize),
                        "DeviceIoControl" => Some(hook_DeviceIoControl as *const () as usize),
                        "WriteFile" => Some(hook_WriteFile as *const () as usize),
                        "ReadFile" => Some(hook_ReadFile as *const () as usize),
                        _ => None,
                    };
                    if let Some(hk) = hook {
                        let slot = (base + ft + i * 4) as *mut usize;
                        let mut old = 0u32;
                        VirtualProtect(slot as *mut c_void, 4, 0x04, &mut old);
                        *slot = hk;
                        VirtualProtect(slot as *mut c_void, 4, old, &mut old);
                        patched.push(fname);
                    }
                }
                i += 1;
            }
        }
        desc += 20;
    }
    note(&format!("proxy loaded; patched exe IAT: {}", patched.join(",")));
}

#[no_mangle]
pub unsafe extern "system" fn DllMain(_m: H, reason: u32, _r: *mut c_void) -> Bool {
    if reason == 1 {
        fill_forward_table();
        patch_iat();
    }
    1
}
