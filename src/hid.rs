//! Real HID transport.
//!
//! The EK375 Pro exposes its channels on *separate* HID interfaces
//! (measured on hardware, see SPEC.md section 7):
//!
//! | Channel | Interface | Usage page | Reports |
//! |---|---|---|---|
//! | feature / command | `MI_03` | `0xFF13` | in 65, out 65, feature 65 |
//! | output payload | `MI_02` | `0xFF68` | in 65, out 4097, feature 0 |
//! | input events | `MI_01` | `0xFFFF` | in 4 |
//!
//! A 2.4G wireless receiver with the *same* VID/PID may be plugged in too; the
//! two are told apart by product string ([`Target`]).
//!
//! On Windows this module talks to the HID class driver directly (SetupAPI/CfgMgr
//! path list filtered by VID/PID, `CreateFileW`, `HidD_*`). `hidapi` is not used
//! there because `hid_init`/enumeration queries *every* HID device on the machine
//! and blocks forever when an unrelated device is wedged. Other platforms use `hidapi`.

use std::time::Duration;

use crate::transport::{Transport, TransportError};

pub const VID: u16 = 0x05AC;
pub const PID: u16 = 0x024F;

pub const FEATURE_PAGE: u16 = 0xFF13;
pub const FEATURE_INTERFACE: i32 = 3;
pub const OUTPUT_PAGE: u16 = 0xFF68;
pub const OUTPUT_INTERFACE: i32 = 2;
pub const INPUT_PAGE: u16 = 0xFFFF;
pub const INPUT_INTERFACE: i32 = 1;

/// `Sleep` the original (`0x456E40`, `[this+0x850]`) puts before every SetFeature and between
/// the SetFeature and its verify GET. Measured with the hid.dll proxy (tools/hidproxy):
/// ~11 ms between SET and GET while the app runs (~36 ms during start-up).
const FEATURE_DELAY: Duration = Duration::from_millis(10);
const INPUT_TIMEOUT_MS: i32 = 1000;

/// A matching HID interface found during enumeration.
#[derive(Debug, Clone)]
pub struct InterfaceInfo {
    pub usage_page: u16,
    pub usage: u16,
    pub interface_number: i32,
    pub path: String,
    pub product: String,
    /// `(input, output, feature)` report byte lengths (including report id), if known.
    pub report_lengths: Option<(u16, u16, u16)>,
}

/// Which physical device carrying VID/PID 05AC:024F to talk to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Target {
    /// The keyboard on its USB cable (product string "Gaming Keyboard").
    #[default]
    Cable,
    /// The 2.4G wireless receiver (product string "2.4G Wireless Receiver").
    Receiver,
}

impl Target {
    pub fn matches(self, product: &str) -> bool {
        let receiver = product.to_ascii_lowercase().contains("receiver");
        (self == Target::Receiver) == receiver
    }
}

/// Hard deadline for one blocking HID call. A stalled call cannot be cancelled,
/// so on expiry the watchdog reports and aborts the process.
const CALL_DEADLINE: Duration = Duration::from_millis(1500);

fn with_deadline<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let label = label.to_string();
    std::thread::spawn(move || {
        if rx.recv_timeout(CALL_DEADLINE).is_err() {
            eprintln!("error: HID call '{label}' stalled > {CALL_DEADLINE:?}; aborting");
            // abort(): exit() runs atexit handlers and can deadlock behind the stalled call.
            std::process::abort();
        }
    });
    let out = f();
    let _ = tx.send(());
    out
}

fn io<E: std::fmt::Display>(error: E) -> TransportError {
    TransportError::Io(error.to_string())
}

fn trace_on() -> bool {
    std::env::var_os("EK375_TRACE").is_some()
}

// ---------------------------------------------------------------------------
// Windows backend
// ---------------------------------------------------------------------------
#[cfg(windows)]
mod backend {
    use super::*;
    use std::ffi::c_void;

    type Handle = *mut c_void;
    const INVALID_HANDLE: isize = -1;

    #[repr(C)]
    struct Guid {
        d1: u32,
        d2: u16,
        d3: u16,
        d4: [u8; 8],
    }

    #[repr(C)]
    #[derive(Default)]
    struct Caps {
        usage: u16,
        usage_page: u16,
        input_len: u16,
        output_len: u16,
        feature_len: u16,
        reserved: [u16; 17],
        counts: [u16; 10],
    }

    #[link(name = "cfgmgr32")]
    extern "system" {
        fn CM_Get_Device_Interface_List_SizeW(
            len: *mut u32,
            guid: *const Guid,
            device_id: *const u16,
            flags: u32,
        ) -> u32;
        fn CM_Get_Device_Interface_ListW(
            guid: *const Guid,
            device_id: *const u16,
            buffer: *mut u16,
            len: u32,
            flags: u32,
        ) -> u32;
    }

    #[link(name = "hid")]
    extern "system" {
        fn HidD_GetHidGuid(guid: *mut Guid);
        fn HidD_SetFeature(h: Handle, buf: *const u8, len: u32) -> u8;
        fn HidD_GetFeature(h: Handle, buf: *mut u8, len: u32) -> u8;
        fn HidD_GetProductString(h: Handle, buf: *mut u16, bytes: u32) -> u8;
        fn HidD_GetPreparsedData(h: Handle, data: *mut *mut c_void) -> u8;
        fn HidD_FreePreparsedData(data: *mut c_void) -> u8;
        fn HidP_GetCaps(data: *mut c_void, caps: *mut Caps) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            sec: *const c_void,
            disposition: u32,
            flags: u32,
            template: Handle,
        ) -> Handle;
        fn CloseHandle(h: Handle) -> i32;
        fn WriteFile(h: Handle, buf: *const u8, len: u32, written: *mut u32, ov: *mut c_void)
            -> i32;
        fn ReadFile(h: Handle, buf: *mut u8, len: u32, read: *mut u32, ov: *mut c_void) -> i32;
        fn GetLastError() -> u32;
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn open_raw(path: &str, access: u32) -> Option<Handle> {
        let p = wide(path);
        // SAFETY: valid NUL-terminated wide string.
        let h = unsafe { CreateFileW(p.as_ptr(), access, 3, std::ptr::null(), 3, 0, std::ptr::null_mut()) };
        if h as isize == INVALID_HANDLE || h.is_null() {
            None
        } else {
            Some(h)
        }
    }

    /// Interface paths of all present HID devices whose path contains our VID/PID.
    /// Only path strings are read here; no device is opened.
    fn candidate_paths() -> Vec<String> {
        let mut guid = Guid { d1: 0, d2: 0, d3: 0, d4: [0; 8] };
        // SAFETY: guid is a valid out-parameter.
        unsafe { HidD_GetHidGuid(&mut guid) };
        let mut len = 0u32;
        // SAFETY: valid pointers; null device id lists all HID interfaces.
        if unsafe { CM_Get_Device_Interface_List_SizeW(&mut len, &guid, std::ptr::null(), 0) } != 0 {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize];
        // SAFETY: buf has `len` elements.
        if unsafe { CM_Get_Device_Interface_ListW(&guid, std::ptr::null(), buf.as_mut_ptr(), len, 0) } != 0 {
            return Vec::new();
        }
        let needle = format!("vid_{VID:04x}&pid_{PID:04x}");
        buf.split(|c| *c == 0)
            .filter(|s| !s.is_empty())
            .map(String::from_utf16_lossy)
            .filter(|p| p.to_ascii_lowercase().contains(&needle))
            .collect()
    }

    fn interface_number(path: &str) -> i32 {
        let l = path.to_ascii_lowercase();
        l.find("&mi_")
            .and_then(|i| i64::from_str_radix(l.get(i + 4..i + 6)?, 16).ok())
            .map_or(-1, |v| v as i32)
    }

    pub fn list_interfaces() -> Vec<InterfaceInfo> {
        let mut out = Vec::new();
        for path in candidate_paths() {
            // Access 0: allowed even for exclusively owned system keyboards/mice.
            let Some(h) = open_raw(&path, 0) else { continue };
            let mut name = [0u16; 128];
            let ok = with_deadline("HidD_GetProductString", || unsafe {
                HidD_GetProductString(h, name.as_mut_ptr(), (name.len() * 2) as u32)
            });
            let product = if ok != 0 {
                let n = name.iter().position(|c| *c == 0).unwrap_or(name.len());
                String::from_utf16_lossy(&name[..n])
            } else {
                String::new()
            };
            let mut caps = Caps::default();
            let mut pre: *mut c_void = std::ptr::null_mut();
            let mut have = false;
            // SAFETY: valid handle; preparsed data freed below.
            if unsafe { HidD_GetPreparsedData(h, &mut pre) } != 0 {
                have = unsafe { HidP_GetCaps(pre, &mut caps) } == 0x0011_0000;
                unsafe { HidD_FreePreparsedData(pre) };
            }
            unsafe { CloseHandle(h) };
            out.push(InterfaceInfo {
                usage_page: caps.usage_page,
                usage: caps.usage,
                interface_number: interface_number(&path),
                product,
                report_lengths: have.then_some((caps.input_len, caps.output_len, caps.feature_len)),
                path,
            });
        }
        out
    }

    pub struct Chan(Handle);
    // SAFETY: a Windows file handle may be used from any thread.
    unsafe impl Send for Chan {}

    impl Drop for Chan {
        fn drop(&mut self) {
            unsafe { CloseHandle(self.0) };
        }
    }

    pub fn open_channel(target: Target, page: u16, interface: i32) -> Result<Chan, TransportError> {
        let info = list_interfaces()
            .into_iter()
            .find(|i| {
                i.usage_page == page && i.interface_number == interface && target.matches(&i.product)
            })
            .ok_or_else(|| {
                TransportError::Io(format!(
                    "no HID interface with usage page 0x{page:04X} on MI_{interface:02} ({target:?})"
                ))
            })?;
        let h = with_deadline("CreateFileW", || open_raw(&info.path, 0xC000_0000))
            .ok_or_else(|| io(format!("cannot open {} (error {})", info.path, unsafe { GetLastError() })))?;
        Ok(Chan(h))
    }

    impl Chan {
        pub fn send_feature(&self, report: &[u8]) -> Result<(), TransportError> {
            let ok = with_deadline("HidD_SetFeature", || unsafe {
                HidD_SetFeature(self.0, report.as_ptr(), report.len() as u32)
            });
            if ok == 0 {
                return Err(io(format!("HidD_SetFeature failed ({})", unsafe { GetLastError() })));
            }
            Ok(())
        }

        /// `buf[0]` is the report id (0); returns the number of bytes incl. the id.
        pub fn get_feature(&self, buf: &mut [u8]) -> Result<usize, TransportError> {
            let ok = with_deadline("HidD_GetFeature", || unsafe {
                HidD_GetFeature(self.0, buf.as_mut_ptr(), buf.len() as u32)
            });
            if ok == 0 {
                return Err(io(format!("HidD_GetFeature failed ({})", unsafe { GetLastError() })));
            }
            Ok(buf.len())
        }

        pub fn write(&self, report: &[u8]) -> Result<(), TransportError> {
            let mut written = 0u32;
            let ok = with_deadline("WriteFile", || unsafe {
                WriteFile(self.0, report.as_ptr(), report.len() as u32, &mut written, std::ptr::null_mut())
            });
            if ok == 0 {
                return Err(io(format!("WriteFile failed ({})", unsafe { GetLastError() })));
            }
            Ok(())
        }

        /// Blocking read; the process is aborted by the watchdog after `timeout_ms + deadline`.
        pub fn read_timeout(&self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, TransportError> {
            let _ = timeout_ms;
            let mut read = 0u32;
            let ok = unsafe { ReadFile(self.0, buf.as_mut_ptr(), buf.len() as u32, &mut read, std::ptr::null_mut()) };
            if ok == 0 {
                return Err(io(format!("ReadFile failed ({})", unsafe { GetLastError() })));
            }
            Ok(read as usize)
        }
    }
}

// ---------------------------------------------------------------------------
// hidapi backend (macOS / Linux)
// ---------------------------------------------------------------------------
#[cfg(not(windows))]
mod backend {
    use super::*;
    use hidapi::{HidApi, HidDevice};

    pub fn list_interfaces() -> Vec<InterfaceInfo> {
        let Ok(api) = HidApi::new() else { return Vec::new() };
        api.device_list()
            .filter(|d| d.vendor_id() == VID && d.product_id() == PID)
            .map(|d| InterfaceInfo {
                usage_page: d.usage_page(),
                usage: d.usage(),
                interface_number: d.interface_number(),
                path: d.path().to_string_lossy().into_owned(),
                product: d.product_string().unwrap_or("").to_string(),
                report_lengths: None,
            })
            .collect()
    }

    pub struct Chan(HidDevice);

    pub fn open_channel(target: Target, page: u16, interface: i32) -> Result<Chan, TransportError> {
        let api = HidApi::new().map_err(io)?;
        let info = api
            .device_list()
            .find(|d| {
                d.vendor_id() == VID
                    && d.product_id() == PID
                    && d.usage_page() == page
                    && d.interface_number() == interface
                    && target.matches(d.product_string().unwrap_or(""))
            })
            .ok_or_else(|| {
                TransportError::Io(format!(
                    "no HID interface with usage page 0x{page:04X} on MI_{interface:02}"
                ))
            })?;
        Ok(Chan(with_deadline("open_path", || api.open_path(info.path())).map_err(io)?))
    }

    impl Chan {
        pub fn send_feature(&self, report: &[u8]) -> Result<(), TransportError> {
            with_deadline("send_feature_report", || self.0.send_feature_report(report)).map_err(io)
        }
        pub fn get_feature(&self, buf: &mut [u8]) -> Result<usize, TransportError> {
            with_deadline("get_feature_report", || self.0.get_feature_report(buf)).map_err(io)
        }
        pub fn write(&self, report: &[u8]) -> Result<(), TransportError> {
            self.0.write(report).map(|_| ()).map_err(io)
        }
        pub fn read_timeout(&self, buf: &mut [u8], timeout_ms: i32) -> Result<usize, TransportError> {
            self.0.read_timeout(buf, timeout_ms).map_err(io)
        }
    }
}

use backend::{open_channel, Chan};

/// Enumerate the HID interfaces matching the keyboard's VID/PID (both the cable
/// keyboard and the receiver).
pub fn list_interfaces() -> Vec<InterfaceInfo> {
    backend::list_interfaces()
}

/// Transport talking to the physical keyboard over three HID handles.
///
/// Each channel is opened independently; a missing channel only fails the
/// operations that need it.
pub struct HidTransport {
    feature: Option<Chan>,
    output: Option<Chan>,
    input: Option<Chan>,
}

impl HidTransport {
    /// Open the cable keyboard. Fails only if no channel could be opened.
    pub fn open() -> Result<Self, TransportError> {
        Self::open_target(Target::Cable)
    }

    pub fn open_target(target: Target) -> Result<Self, TransportError> {
        let trace = trace_on();
        if trace {
            eprintln!("open feature");
        }
        let feature = open_channel(target, FEATURE_PAGE, FEATURE_INTERFACE);
        if trace {
            eprintln!("open output");
        }
        let output = open_channel(target, OUTPUT_PAGE, OUTPUT_INTERFACE);
        if trace {
            eprintln!("open input");
        }
        let input = open_channel(target, INPUT_PAGE, INPUT_INTERFACE);
        if trace {
            eprintln!("opened feature={} output={} input={}", feature.is_ok(), output.is_ok(), input.is_ok());
        }
        if let (Err(e), Err(_), Err(_)) = (&feature, &output, &input) {
            return Err(e.clone());
        }
        Ok(Self {
            feature: feature.ok(),
            output: output.ok(),
            input: input.ok(),
        })
    }

    pub fn has_feature(&self) -> bool {
        self.feature.is_some()
    }
    pub fn has_output(&self) -> bool {
        self.output.is_some()
    }
    pub fn has_input(&self) -> bool {
        self.input.is_some()
    }

    fn feature_dev(&self) -> Result<&Chan, TransportError> {
        self.feature
            .as_ref()
            .ok_or_else(|| TransportError::Io("feature channel (0xFF13) not open".into()))
    }
}

impl Transport for HidTransport {
    /// Verified write exactly like the original `0x456E40(.., verify=1)`; see
    /// [`feature_write_with`].
    fn write_feature(&mut self, report: &[u8; 65]) -> Result<(), TransportError> {
        feature_write_with(self.feature_dev()?, report, FEATURE_DELAY)
    }

    fn write_feature_delay(&mut self, report: &[u8; 65], delay_ms: u32) -> Result<(), TransportError> {
        feature_write_with(self.feature_dev()?, report, Duration::from_millis(delay_ms as u64))
    }

    fn write_feature_unverified(&mut self, report: &[u8; 65], before_ms: u32, after_ms: u32) -> Result<(), TransportError> {
        let dev = self.feature_dev()?;
        std::thread::sleep(Duration::from_millis(before_ms as u64));
        dev.send_feature(report)?;
        std::thread::sleep(Duration::from_millis(after_ms as u64));
        if trace_on() {
            eprintln!("feature write {:02X?} (no verify)", &report[..10]);
        }
        Ok(())
    }

    fn write_output(&mut self, report: &[u8; 4097]) -> Result<(), TransportError> {
        let dev = self
            .output
            .as_ref()
            .ok_or_else(|| TransportError::Io("output channel (0xFF68) not open".into()))?;
        dev.write(report)
    }

    fn write_output_acked(&mut self, report: &[u8; 4097], timeout_ms: u32) -> Result<(), TransportError> {
        let dev = self
            .output
            .as_ref()
            .ok_or_else(|| TransportError::Io("output channel (0xFF68) not open".into()))?;
        dev.write(report)?;
        // One input report (65 bytes on this interface) or the timeout, like `0x4588B0`.
        let mut ack = [0u8; 65];
        let n = dev.read_timeout(&mut ack, timeout_ms as i32)?;
        if trace_on() {
            eprintln!("output chunk ack: {}", if n == 0 { "timeout".to_string() } else { format!("{:02X?}", &ack[..n.min(8)]) });
        }
        Ok(())
    }

    fn read_input(&mut self) -> Result<[u8; 4], TransportError> {
        let dev = self
            .input
            .as_ref()
            .ok_or_else(|| TransportError::Io("input channel (0xFFFF) not open".into()))?;
        let mut buf = [0u8; 4];
        let n = dev.read_timeout(&mut buf, INPUT_TIMEOUT_MS)?;
        if n == 0 {
            return Err(TransportError::Timeout);
        }
        Ok(buf)
    }

    /// Send the request as a feature report, then read the response (SPEC 5.11;
    /// IOCTL 0xB0192) exactly like the original `0x4572B0` + `0x42D960`; see
    /// [`feature_read_with`].
    fn feature_read(
        &mut self,
        request: &[u8; 65],
        response: &mut [u8],
    ) -> Result<usize, TransportError> {
        feature_read_with(self.feature_dev()?, request, response)
    }
}

/// Minimal feature-report I/O used by the 0xF5 read sequence (mockable).
trait FeatureIo {
    fn send(&self, report: &[u8]) -> Result<(), TransportError>;
    fn get(&self, buf: &mut [u8]) -> Result<usize, TransportError>;
}

impl FeatureIo for Chan {
    fn send(&self, report: &[u8]) -> Result<(), TransportError> {
        self.send_feature(report)
    }
    fn get(&self, buf: &mut [u8]) -> Result<usize, TransportError> {
        self.get_feature(buf)
    }
}

/// Status byte of a feature GET (`data[3]`, i.e. `buf[4]` with the report id).
fn ack_status(buf: &[u8; 65], n: usize) -> u8 {
    let data = if n > 64 { &buf[1..n] } else { &buf[..n] };
    if data.len() > 3 { data[3] } else { 0 }
}

/// The original's feature write with verify (`0x456E40`, `verify=1`, used by every command):
///
/// 1. `Sleep(d)`, SetFeature(report)
/// 2. `Sleep(d)`, GetFeature (IOCTL 0xB0192); the device echoes the report with `data[3] = 1`
/// 3. if `data[3] == 0xFF`: SetFeature the same report again, `Sleep(d)`, GetFeature again
///
/// Captured from the original (tools/hidproxy), time sync on MI_03, d ≈ 11 ms:
/// `SET 04 18` → `GET 04 18 00 01`, `SET 04 28 ..01` → `GET 04 28 00 01 ..01`,
/// `SET 00 01 5A ..` → `GET` (echo), `SET 04 02` → `GET 04 02 00 01`.
/// Without the GET and the pause the keyboard accepts the SetFeature but ignores it.
///
/// A command report (`data[0] == 0x04`) whose final status is not 1 is an error. Payload
/// chunks are echoed unchanged, so their "status" is just a data byte and is not checked
/// (the original's return value is ignored by its callers).
fn feature_write_with(dev: &dyn FeatureIo, report: &[u8; 65], delay: Duration) -> Result<(), TransportError> {
    std::thread::sleep(delay);
    dev.send(report)?;
    std::thread::sleep(delay);
    let mut buf = [0u8; 65];
    let n = dev.get(&mut buf)?;
    let mut st = ack_status(&buf, n);
    if st == 0xFF {
        dev.send(report)?;
        std::thread::sleep(delay);
        let mut buf = [0u8; 65];
        let n = dev.get(&mut buf)?;
        st = ack_status(&buf, n);
    }
    if trace_on() {
        eprintln!("feature write {:02X?} -> status 0x{st:02X}", &report[..10]);
    }
    if report[1] == 0x04 && st != 1 {
        return Err(TransportError::Io(format!(
            "command 0x{:02X} not acknowledged: status 0x{st:02X}",
            report[2]
        )));
    }
    Ok(())
}

/// `Sleep` value the original passes to `0x456E40` for the end-of-read report
/// (`[this+0x850]`, not recovered from the binary; 5 ms is the constant the 0x20 path uses).
const END_DELAY: Duration = Duration::from_millis(5);

/// The original's 0xF5 read transaction:
///
/// 1. `Sleep(3)`, SetFeature(request), `Sleep(10)` (`0x4572B0`)
/// 2. one status GET, which must have `data[3] == 1` (the echo `04 F5 00 01 ..`), discarded
/// 3. 9 GETs of 64 bytes (`Sleep(3)` before each) = payload
/// 4. end of transaction (`0x42DB25`, via `0x456E40` with verify): `Sleep(d)`,
///    SetFeature(`00 04 02 00 ..`), `Sleep(d)`, GET; if `data[3] == 0xFF` SetFeature the same
///    report once more, `Sleep(d)`, GET again; success needs `data[3] == 1`.
///
/// Nothing else is written. Any unexpected status is an error.
fn feature_read_with(
    dev: &dyn FeatureIo,
    request: &[u8; 65],
    response: &mut [u8],
) -> Result<usize, TransportError> {
    let trace = trace_on();
    let status = |buf: &[u8; 65], n: usize| -> u8 {
        let data = if n > 64 { &buf[1..n] } else { &buf[..n] };
        if data.len() > 3 { data[3] } else { 0 }
    };

    std::thread::sleep(Duration::from_millis(3));
    dev.send(request)?;
    std::thread::sleep(Duration::from_millis(10));

    let mut buf = [0u8; 65];
    let n = dev.get(&mut buf)?;
    if trace {
        eprintln!("status n={n} {:02X?}", &buf[..12]);
    }
    if status(&buf, n) != 1 {
        return Err(TransportError::Io(format!(
            "0xF5 not ready: status byte 0x{:02X}",
            status(&buf, n)
        )));
    }

    let mut total = 0;
    for _ in 0..9 {
        std::thread::sleep(Duration::from_millis(3));
        let mut buf = [0u8; 65];
        let n = dev.get(&mut buf)?;
        if trace {
            eprintln!("chunk n={n} {:02X?}", &buf[..]);
        }
        // The report id byte comes first when id 0 is used.
        let data = if n > 64 { &buf[1..n] } else { &buf[..n] };
        let take = data.len().min(64).min(response.len() - total.min(response.len()));
        response[total..total + take].copy_from_slice(&data[..take]);
        total += take;
    }

    let mut end = [0u8; 65];
    end[1] = 0x04;
    end[2] = 0x02;
    std::thread::sleep(END_DELAY);
    dev.send(&end)?;
    std::thread::sleep(END_DELAY);
    let mut buf = [0u8; 65];
    let n = dev.get(&mut buf)?;
    let mut st = status(&buf, n);
    if st == 0xFF {
        dev.send(&end)?;
        std::thread::sleep(END_DELAY);
        let mut buf = [0u8; 65];
        let n = dev.get(&mut buf)?;
        st = status(&buf, n);
    }
    if trace {
        eprintln!("end status 0x{st:02X}");
    }
    if st != 1 {
        return Err(TransportError::Io(format!(
            "0xF5 end-of-read not acknowledged: status 0x{st:02X}"
        )));
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Scripted device: records every SetFeature and answers GETs from a queue.
    struct Mock {
        sent: RefCell<Vec<Vec<u8>>>,
        gets: RefCell<std::collections::VecDeque<[u8; 65]>>,
    }

    impl FeatureIo for Mock {
        fn send(&self, report: &[u8]) -> Result<(), TransportError> {
            self.sent.borrow_mut().push(report.to_vec());
            Ok(())
        }
        fn get(&self, buf: &mut [u8]) -> Result<usize, TransportError> {
            let next = self.gets.borrow_mut().pop_front().ok_or(TransportError::Timeout)?;
            buf.copy_from_slice(&next);
            Ok(65)
        }
    }

    fn status(flag: u8) -> [u8; 65] {
        let mut b = [0u8; 65];
        b[1] = 0x04;
        b[2] = 0xF5;
        b[4] = flag;
        b
    }

    fn mock(end_flags: &[u8]) -> Mock {
        let mut gets = std::collections::VecDeque::new();
        gets.push_back(status(1));
        for chunk in 0..9u8 {
            let mut b = [0u8; 65];
            b[1..].fill(chunk + 1);
            gets.push_back(b);
        }
        for f in end_flags {
            gets.push_back(status(*f));
        }
        Mock { sent: RefCell::new(Vec::new()), gets: RefCell::new(gets) }
    }

    fn request() -> [u8; 65] {
        let mut r = [0u8; 65];
        r[1] = 0x04;
        r[2] = 0xF5;
        r[9] = 9;
        r
    }

    #[test]
    fn read_sequence_is_request_status_nine_chunks_then_end_report() {
        let m = mock(&[1]);
        let mut out = [0u8; 576];
        assert_eq!(feature_read_with(&m, &request(), &mut out).unwrap(), 576);
        let sent = m.sent.borrow();
        assert_eq!(sent.len(), 2, "only the request and one 0x02 end report are written");
        assert_eq!(sent[0][..3], [0, 0x04, 0xF5]);
        assert_eq!(sent[1][..3], [0, 0x04, 0x02]);
        assert!(sent[1][3..].iter().all(|b| *b == 0));
        assert!(m.gets.borrow().is_empty(), "all queued reads consumed");
        // status echo is skipped; chunk k carries byte value k+1
        assert_eq!(out[0], 1);
        assert_eq!(out[64], 2);
        assert_eq!(out[575], 9);
    }

    #[test]
    fn end_report_is_resent_once_when_device_is_busy() {
        let m = mock(&[0xFF, 1]);
        let mut out = [0u8; 576];
        feature_read_with(&m, &request(), &mut out).unwrap();
        let sent = m.sent.borrow();
        assert_eq!(sent.len(), 3);
        assert_eq!(sent[1], sent[2]);
    }

    #[test]
    fn unacknowledged_end_report_is_an_error() {
        let m = mock(&[0xFF, 0xFF]);
        let mut out = [0u8; 576];
        assert!(feature_read_with(&m, &request(), &mut out).is_err());
        assert_eq!(m.sent.borrow().len(), 3, "no more than one resend");
    }

    fn ack(cmd: u8, flag: u8) -> [u8; 65] {
        let mut b = [0u8; 65];
        b[1] = 0x04;
        b[2] = cmd;
        b[4] = flag;
        b
    }

    fn cmd(c: u8) -> [u8; 65] {
        let mut r = [0u8; 65];
        r[1] = 0x04;
        r[2] = c;
        r
    }

    fn writer(gets: &[[u8; 65]]) -> Mock {
        Mock { sent: RefCell::new(Vec::new()), gets: RefCell::new(gets.iter().copied().collect()) }
    }

    #[test]
    fn every_write_is_followed_by_a_verify_get() {
        // captured: SET 04 18 -> GET 04 18 00 01
        let m = writer(&[ack(0x18, 1)]);
        feature_write_with(&m, &cmd(0x18), Duration::ZERO).unwrap();
        assert_eq!(m.sent.borrow().len(), 1);
        assert!(m.gets.borrow().is_empty(), "exactly one GET after the SET");
    }

    #[test]
    fn busy_status_resends_once() {
        let m = writer(&[ack(0x28, 0xFF), ack(0x28, 1)]);
        feature_write_with(&m, &cmd(0x28), Duration::ZERO).unwrap();
        let sent = m.sent.borrow();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0], sent[1]);
    }

    #[test]
    fn unacknowledged_command_is_an_error() {
        let m = writer(&[ack(0x02, 0)]);
        assert!(feature_write_with(&m, &cmd(0x02), Duration::ZERO).is_err());
    }

    #[test]
    fn payload_chunk_echo_is_not_a_status() {
        // captured: SET 00 01 5A 1A .. -> GET echoes it (data[3] = 0x1A)
        let mut data = [0u8; 65];
        data[2..5].copy_from_slice(&[0x01, 0x5A, 0x1A]);
        let m = writer(&[data]);
        feature_write_with(&m, &data, Duration::ZERO).unwrap();
        assert_eq!(m.sent.borrow().len(), 1);
    }

    #[test]
    fn not_ready_status_stops_before_reading_payload() {
        let mut m = mock(&[]);
        m.gets.get_mut().clear();
        m.gets.get_mut().push_back(status(0xFF));
        let mut out = [0u8; 576];
        assert!(feature_read_with(&m, &request(), &mut out).is_err());
        assert_eq!(m.sent.borrow().len(), 1);
    }
}


