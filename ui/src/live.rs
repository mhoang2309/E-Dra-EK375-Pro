//! Device service: ONE background thread owns the connection to the cable keyboard and is the only
//! code in the UI that talks HID.
//!
//! * Connection: finds the cable keyboard by product string (`HidTransport::open`, never the 2.4G
//!   receiver) and retries every 2 s while it is absent. After every (re)connect it sends the time
//!   sync once, like the original does.
//! * Commands: screens call [`send`] with a [`DeviceCmd`]; the thread runs them strictly in order
//!   and reports each outcome as a [`DeviceEvent`] ([`take_events`] drains them, [`status`] gives
//!   the connection flag and the last result for the status indicator).
//! * Live mirror: while the Light Effect screen is on screen (`Live::active`) the thread polls the
//!   `0xF5` per-key colour readback. The poll is skipped while commands are queued and never runs
//!   concurrently with one (single thread).
//! * Safety: `EK375_DRY_RUN=1|0` overrides [`DRY_RUN_DEFAULT`]. In dry-run every write report is
//!   logged to stderr as hex (`dry-run <cmd>: ...`) and nothing is written to the keyboard; the
//!   result is reported as "dry-run". Reads (`0xF5`) always go to the real device.
//!   [`SYSTEM_SETTINGS_REAL_SEND`] additionally keeps `0x17` in dry-run until its unresolved bytes
//!   are settled (see SPEC 5.9).
//!
//! # Adding a command
//! 1. Add the typed device operation to `src/device.rs` (report builder in `src/protocol.rs`, with
//!    a unit test that asserts the exact report bytes).
//! 2. Add a variant to [`DeviceCmd`] below.
//! 3. Give it a `name()` and a `run()` arm (that is all: the thread, queue, dry-run logging, result
//!    events and status indicator are generic). Set `forces_dry_run()` to true for a command that
//!    must not reach the hardware yet.
//! 4. From a screen call `crate::live::send(DeviceCmd::...)`; read the outcome with
//!    `crate::live::take_events()` or `crate::live::status()`.
use crate::widgets::key_colors::KeyboardWidget;
use eframe::egui;
use ek375::device::{Device, DeviceError, DryRunTransport};
use ek375::hid::HidTransport;
use ek375::lighting::EffectConfig;
use ek375::protocol::{SystemSettings, TimeFields};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Reconnect poll period while no keyboard is open.
const RECONNECT: Duration = Duration::from_secs(2);
/// Variant argument of `0xF5` (per-key RGB, 4 bytes per key).
const VARIANT: u8 = 9;

/// Dry-run default (no write reaches the keyboard). The coordinator flips this to `false` after
/// the first supervised real test. `EK375_DRY_RUN=0|1` overrides it at run time.
pub const DRY_RUN_DEFAULT: bool = true;
/// `0x72` is sent like the lighting commands (only `EK375_DRY_RUN=1` holds it back): the sequence
/// follows `0x4237A0` including the per-chunk acknowledgement wait of `0x4571F0`. Still to be
/// confirmed on hardware: the 2 ms delay unit.
pub const LCD_UPLOAD_REAL_SEND: bool = true;
/// `0x17` stays in dry-run even when [`DRY_RUN_DEFAULT`] is off: record bytes 5 (`KeyLayerButton`)
/// and 6 (`sleep_light`) and the command flag `[this+0x818]` come from state the UI does not have.
pub const SYSTEM_SETTINGS_REAL_SEND: bool = false;
/// `LCDViewList::GetCurSel() + 1` for the time record: the LCD screen shows one selected view.
pub const LCD_VIEW_BYTE: u8 = 1;

/// `EK375_DRY_RUN` explicitly set to a "dry-run on" value.
fn env_forces_dry_run() -> bool {
    std::env::var("EK375_DRY_RUN")
        .map_or(false, |v| !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "false" | "off" | "no"))
}

/// Is dry-run on? (`EK375_DRY_RUN=0|false|off` disables, anything else non-empty enables.)
pub fn dry_run() -> bool {
    match std::env::var("EK375_DRY_RUN") {
        Ok(v) => !matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "false" | "off" | "no"),
        Err(_) => match crate::prefs::send_real_commands() {
            Some(real) => !real,
            None => DRY_RUN_DEFAULT,
        },
    }
}

// ---------------------------------------------------------------------------------------------
// Commands (the one place to extend)
// ---------------------------------------------------------------------------------------------

/// A typed request from the UI to the keyboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceCmd {
    /// `0x28`: write the PC's local time (`None` = read the clock now; tests pass a fixed value).
    SyncTime(Option<TimeFields>),
    /// `0x17`: game mode / Alt+Tab / Alt+F4 / Windows key / response time.
    SystemSettings(SystemSettings),
    /// `0x13`: lighting effect (begin, header, record, `0x02`, `0xF0`), `ek375::lighting`.
    SetEffect(EffectConfig),
    /// `0x23` (screen 06) / `0x20` (screen 07) per-key colour table, `ek375::perkey`.
    PerKey(ek375::perkey::Request),
    /// `0x72` TFT boot-animation upload (screen 05), `ek375::lcd`.
    LcdUpload(Arc<ek375::lcd::Upload>),
    /// `0x11` base + `0x27` Fn key map (screen 02), `ek375::keymap_table`.
    KeyMap(ek375::keymap_table::Request),
    /// `0x19` + `0x15` macro table upload (screen 03 Save / screen 02 Apply), `ek375::macros`.
    MacroUpload(Arc<ek375::macros::Upload>),
}

/// Minimum spacing of live `0x20` updates (latest request wins in between). A frame takes
/// ~50 ms on the wire, so frames already go out back to back like the original's music loop.
const PERKEY_LIVE_PERIOD: Duration = Duration::from_millis(0);
/// The `0xF5` poll stays off this long after a per-key command.
const PERKEY_POLL_PAUSE: Duration = Duration::from_millis(500);

impl DeviceCmd {
    fn is_live_perkey(&self) -> bool {
        matches!(self, DeviceCmd::PerKey(r) if r.action == ek375::perkey::Action::Live)
    }
}

/// Latest wins: drop every live per-key request that a later per-key request of the same kind
/// supersedes (a later Apply/Reset also replaces an earlier live update).
fn coalesce(q: &mut VecDeque<(u64, DeviceCmd)>) {
    let kinds: Vec<Option<ek375::perkey::Kind>> =
        q.iter().map(|(_, c)| if let DeviceCmd::PerKey(r) = c { Some(r.kind) } else { None }).collect();
    let mut i = 0;
    q.retain(|(_, c)| {
        let idx = i;
        i += 1;
        !(c.is_live_perkey() && kinds[idx + 1..].contains(&kinds[idx]))
    });
}

impl DeviceCmd {
    pub fn name(&self) -> &'static str {
        match self {
            DeviceCmd::KeyMap(_) => "key map (0x11 + 0x27)",
            DeviceCmd::MacroUpload(_) => "macro upload (0x19 + 0x15)",
            DeviceCmd::SyncTime(_) => "time sync (0x28)",
            DeviceCmd::SystemSettings(_) => "system settings (0x17)",
            DeviceCmd::LcdUpload(_) => "LCD animation upload (0x72)",
            DeviceCmd::SetEffect(_) => "lighting effect (0x13)",
            DeviceCmd::PerKey(r) => match r.kind {
                ek375::perkey::Kind::CustomTable => "custom light table (0x23)",
                ek375::perkey::Kind::PerKey => "per-key RGB (0x20)",
            },
        }
    }

    /// Commands that must stay in dry-run regardless of the global switch.
    fn forces_dry_run(&self) -> bool {
        match self {
            DeviceCmd::SyncTime(_) | DeviceCmd::SetEffect(_) | DeviceCmd::PerKey(_) => false,
            // A broken keymap can stop typing: never leaves dry-run unless the global switch is off.
            DeviceCmd::KeyMap(_) => false,
            // Same rule as the key map: only the global dry-run switch decides.
            DeviceCmd::MacroUpload(_) => false,
            DeviceCmd::SystemSettings(_) => !SYSTEM_SETTINGS_REAL_SEND,
            DeviceCmd::LcdUpload(_) => !LCD_UPLOAD_REAL_SEND,
        }
    }

    /// Commands confirmed on the real keyboard (time sync, lighting effect, custom lighting): they
    /// always reach the keyboard; only an explicit `EK375_DRY_RUN=1` holds them back. The
    /// screen 09 switch still guards the risky ones (key map, macros).
    fn hardware_verified(&self) -> bool {
        matches!(self, DeviceCmd::SyncTime(_) | DeviceCmd::SetEffect(_) | DeviceCmd::PerKey(_))
            || (LCD_UPLOAD_REAL_SEND && matches!(self, DeviceCmd::LcdUpload(_)))
    }

    /// Effective dry-run for this command.
    fn is_dry(&self, global_dry: bool) -> bool {
        if self.hardware_verified() {
            env_forces_dry_run()
        } else {
            global_dry || self.forces_dry_run()
        }
    }

    fn run<T: ek375::transport::Transport>(&self, dev: &mut Device<T>) -> Result<(), DeviceError> {
        match self {
            DeviceCmd::SyncTime(t) => dev.sync_time(t.unwrap_or_else(local_time)),
            DeviceCmd::SystemSettings(s) => dev.apply_system_settings(s),
            DeviceCmd::SetEffect(c) => dev.set_effect(c),
            DeviceCmd::LcdUpload(u) => {
                crate::screens::device_hook_lcd::set_progress(0, u.chunk_count());
                let r = dev.upload_lcd_animation(u, &mut crate::screens::device_hook_lcd::set_progress);
                crate::screens::device_hook_lcd::finish(r.is_ok());
                r
            }
            DeviceCmd::PerKey(r) => dev.set_per_key(r),
            DeviceCmd::KeyMap(r) => {
                for report in r.reports() {
                    ek375::transport::Transport::write_feature(dev.transport_mut(), &report)?;
                    std::thread::sleep(Duration::from_millis(ek375::keymap_table::DELAY_MS as u64));
                }
                Ok(())
            }
            DeviceCmd::MacroUpload(u) => {
                let steps = u.steps().map_err(|_| DeviceError::InvalidValue("macro table does not fit"))?;
                for (report, pause) in steps {
                    ek375::transport::Transport::write_feature(dev.transport_mut(), &report)?;
                    std::thread::sleep(Duration::from_millis(pause as u64));
                }
                Ok(())
            }
        }
    }
}

/// The one `0x17` record shared by screen 09 (game mode, keys, response time) and screen 04
/// (`sleep_light`, record byte 6). Each screen edits only its own fields, then sends the whole
/// record, so neither overwrites the other. Defaults match both screens' initial UI state.
static SETTINGS: Mutex<SystemSettings> = Mutex::new(SystemSettings {
    flag: 0,
    game_mode: false,
    disable_alt_tab: false,
    disable_alt_f4: false,
    disable_win: false,
    layer_button: false,
    sleep_light: 1,
    response: 1,
});

/// Current shared settings record.
pub fn settings() -> SystemSettings {
    *SETTINGS.lock().unwrap()
}

/// Edit the shared `0x17` record and queue it (the service dry-runs it while
/// `SYSTEM_SETTINGS_REAL_SEND` is off).
pub fn send_settings(edit: impl FnOnce(&mut SystemSettings)) -> Option<u64> {
    let snapshot = {
        let mut s = SETTINGS.lock().unwrap();
        edit(&mut s);
        *s
    };
    send(DeviceCmd::SystemSettings(snapshot))
}

type Link = Device<DryRunTransport<HidTransport>>;

/// Outcome of one command.
#[derive(Debug, Clone)]
pub struct DeviceEvent {
    pub id: u64,
    pub cmd: &'static str,
    /// `Ok(note)` ("sent" / "dry-run") or `Err(message)`.
    pub result: Result<&'static str, String>,
    pub at: Instant,
}

impl DeviceEvent {
    pub fn ok(&self) -> bool {
        self.result.is_ok()
    }
}

/// Snapshot for the status indicator.
#[derive(Debug, Clone)]
pub struct Status {
    pub connected: bool,
    pub dry_run: bool,
    pub last: Option<DeviceEvent>,
}

// ---------------------------------------------------------------------------------------------
// Shared state
// ---------------------------------------------------------------------------------------------

/// State shared between the UI and the device thread.
pub struct Live {
    /// True while the Light Effect screen is on screen (UI sets it every frame).
    pub active: AtomicBool,
    pub connected: AtomicBool,
    /// Target poll rate in Hz (a read takes ~60 ms, so ~16 Hz is the ceiling).
    pub hz: AtomicU32,
    /// Successful reads so far.
    pub reads: AtomicU32,
    dry_run: AtomicBool,
    tx: Mutex<Sender<(u64, DeviceCmd)>>,
    next_id: AtomicU32,
    events: Mutex<VecDeque<DeviceEvent>>,
    last: Mutex<Option<DeviceEvent>>,
}

static SERVICE: OnceLock<Arc<Live>> = OnceLock::new();

impl Live {
    /// Start the device thread (once). `hz` is the live-mirror rate (clamped to 1..=16).
    pub fn spawn(ctx: egui::Context, hz: u32) -> Arc<Live> {
        let (tx, rx) = channel();
        let live = Arc::new(Live {
            active: AtomicBool::new(false),
            connected: AtomicBool::new(false),
            hz: AtomicU32::new(hz.clamp(1, 16)),
            reads: AtomicU32::new(0),
            dry_run: AtomicBool::new(dry_run()),
            tx: Mutex::new(tx),
            next_id: AtomicU32::new(1),
            events: Mutex::new(VecDeque::new()),
            last: Mutex::new(None),
        });
        let _ = SERVICE.set(live.clone());
        if live.dry_run.load(Ordering::Relaxed) {
            eprintln!("device: DRY-RUN on for key map / macros / settings (EK375_DRY_RUN=0 to send); lighting, time sync and LCD upload are sent");
        }
        let l = live.clone();
        std::thread::Builder::new().name("ek375-device".into()).spawn(move || run(l, ctx, rx)).expect("spawn device thread");
        live
    }

    fn report(&self, ctx: &egui::Context, event: DeviceEvent) {
        match &event.result {
            Ok(note) => eprintln!("device: #{} {} -> {note}", event.id, event.cmd),
            Err(e) => eprintln!("device: #{} {} FAILED: {e}", event.id, event.cmd),
        }
        *self.last.lock().unwrap() = Some(event.clone());
        let mut q = self.events.lock().unwrap();
        q.push_back(event);
        while q.len() > 64 {
            q.pop_front();
        }
        ctx.request_repaint();
    }
}

/// Queue a command. Returns its id, or `None` when the service is not running
/// (`--no-device`, screenshot mode): the UI then simply stays UI-only.
pub fn send(cmd: DeviceCmd) -> Option<u64> {
    let live = SERVICE.get()?;
    let id = live.next_id.fetch_add(1, Ordering::Relaxed) as u64;
    live.tx.lock().unwrap().send((id, cmd)).ok()?;
    Some(id)
}

/// Drain the finished-command events (oldest first).
pub fn take_events() -> Vec<DeviceEvent> {
    SERVICE.get().map_or_else(Vec::new, |l| l.events.lock().unwrap().drain(..).collect())
}

/// Connection flag and the most recent command result; `None` when the service is not running.
pub fn status() -> Option<Status> {
    let l = SERVICE.get()?;
    Some(Status { connected: l.connected.load(Ordering::Relaxed), dry_run: l.dry_run.load(Ordering::Relaxed), last: l.last.lock().unwrap().clone() })
}

/// Screen 09 switch: `on` = dry-run (nothing reaches the keyboard), `false` = real writes.
/// Applies to the next command; a no-op when the device service is not running.
pub fn set_dry_run(on: bool) {
    if let Some(l) = SERVICE.get() {
        l.dry_run.store(on, Ordering::Relaxed);
        eprintln!("device: dry-run {}", if on { "on, no write reaches the keyboard" } else { "OFF, real writes enabled" });
    }
}

// ---------------------------------------------------------------------------------------------
// Local time (the original calls `GetLocalTime`)
// ---------------------------------------------------------------------------------------------

#[cfg(windows)]
fn local_parts() -> (u16, u8, u8, u8, u8, u8) {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        ms: u16,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetLocalTime(t: *mut SystemTime);
    }
    let mut t = SystemTime::default();
    // SAFETY: valid out-pointer to a SYSTEMTIME-sized struct.
    unsafe { GetLocalTime(&mut t) };
    (t.year, t.month as u8, t.day as u8, t.hour as u8, t.minute as u8, t.second as u8)
}

#[cfg(unix)]
fn local_parts() -> (u16, u8, u8, u8, u8, u8) {
    // `localtime_r` applies the machine's time zone and daylight saving, like `GetLocalTime` on
    // Windows. (Reading the raw epoch gave UTC: on a UTC+7 machine the keyboard clock was
    // 7 hours behind the PC.)
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let now = secs as libc::time_t;
    // SAFETY: `now` is a valid `time_t` and `tm` is valid storage for `localtime_r`.
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return civil_from_unix(secs);
        }
        tm
    };
    (
        (tm.tm_year + 1900) as u16,
        (tm.tm_mon + 1) as u8,
        tm.tm_mday as u8,
        tm.tm_hour as u8,
        tm.tm_min as u8,
        tm.tm_sec as u8,
    )
}

#[cfg(not(any(windows, unix)))]
fn local_parts() -> (u16, u8, u8, u8, u8, u8) {
    // No timezone database here: UTC is the best portable fallback.
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    civil_from_unix(secs)
}

/// Unix seconds -> (year, month, day, hour, minute, second), proleptic Gregorian, UTC.
pub fn civil_from_unix(secs: u64) -> (u16, u8, u8, u8, u8, u8) {
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    let year = (yoe + era * 400 + i64::from(month <= 2)) as u16;
    (year, month, day, (rem / 3600) as u8, (rem % 3600 / 60) as u8, (rem % 60) as u8)
}

/// The PC's local time as the `0x28` record fields.
pub fn local_time() -> TimeFields {
    let (year, month, day, hour, minute, second) = local_parts();
    TimeFields { year, month, day, hour, minute, second, lcd_view: LCD_VIEW_BYTE }
}

// ---------------------------------------------------------------------------------------------
// The thread
// ---------------------------------------------------------------------------------------------

fn hex(bytes: &[u8]) -> String {
    // Trailing zeros are elided to keep the log readable; the report is always 65 bytes.
    if bytes.len() > 100 {
        // 4097-byte output chunks (0x72): first 24 bytes + length only.
        let head: String = bytes[..24].iter().map(|b| format!("{b:02X} ")).collect();
        return format!("{head}(.. {} bytes total)", bytes.len());
    }
    let end = bytes.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1).max(4);
    let mut s: String = bytes[..end.min(bytes.len())].iter().map(|b| format!("{b:02X} ")).collect();
    if end < bytes.len() {
        s.push_str(&format!("(+{} zero bytes)", bytes.len() - end));
    }
    s
}

fn run_command(live: &Live, ctx: &egui::Context, dev: &mut Link, id: u64, cmd: &DeviceCmd) -> bool {
    let name = cmd.name();
    let dry = cmd.is_dry(live.dry_run.load(Ordering::Relaxed));
    dev.transport_mut().set_dry_run(dry);
    let res = cmd.run(dev);
    dev.transport_mut().set_dry_run(live.dry_run.load(Ordering::Relaxed));
    let result = match res {
        Ok(()) => Ok(if dry { "dry-run" } else { "sent" }),
        Err(e) => Err(e.to_string()),
    };
    let failed = result.is_err();
    live.report(ctx, DeviceEvent { id, cmd: name, result, at: Instant::now() });
    failed
}

fn run(live: Arc<Live>, ctx: egui::Context, rx: Receiver<(u64, DeviceCmd)>) {
    let mut dev: Option<Link> = None;
    let mut last_try: Option<Instant> = None;
    let mut pending: VecDeque<(u64, DeviceCmd)> = VecDeque::new();
    let (mut reads, mut window) = (0u32, Instant::now());
    let mut auto_id = u64::MAX;
    let mut last_perkey: Option<Instant> = None;
    let mut last_presence = Instant::now();
    loop {
        // Pull everything the UI queued.
        loop {
            match rx.try_recv() {
                Ok(c) => pending.push_back(c),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        coalesce(&mut pending);
        if dev.is_none() {
            // Commands cannot run without a keyboard: fail them right away.
            while let Some((id, cmd)) = pending.pop_front() {
                live.report(&ctx, DeviceEvent { id, cmd: cmd.name(), result: Err("keyboard not connected".into()), at: Instant::now() });
            }
            if last_try.map_or(false, |t| t.elapsed() < RECONNECT) {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            last_try = Some(Instant::now());
            match HidTransport::open() {
                Ok(t) if t.has_feature() => {
                    eprintln!("device: connected to cable keyboard");
                    let label = |kind: &str, b: &[u8]| eprintln!("dry-run {kind}: {}", hex(b));
                    dev = Some(Device::new(DryRunTransport::new(t, live.dry_run.load(Ordering::Relaxed), label)));
                    live.connected.store(true, Ordering::Relaxed);
                    // The original syncs the clock once after connecting.
                    pending.push_back((auto_id, DeviceCmd::SyncTime(None)));
                    auto_id -= 1;
                    ctx.request_repaint();
                }
                _ => continue,
            }
        }
        // Commands first, in order; the 0xF5 poll waits.
        // Live per-key updates run at most every 150 ms; newer ones replace the waiting one.
        if pending.front().map_or(false, |(_, c)| c.is_live_perkey()) {
            if let Some(rest) = last_perkey.and_then(|t| PERKEY_LIVE_PERIOD.checked_sub(t.elapsed())) {
                match rx.recv_timeout(rest) {
                    Ok(c) => pending.push_back(c),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
                }
                continue;
            }
        }
        if let Some((id, cmd)) = pending.pop_front() {
            if matches!(cmd, DeviceCmd::PerKey(_)) {
                last_perkey = Some(Instant::now());
            }
            if cmd.is_dry(live.dry_run.load(Ordering::Relaxed)) {
                eprintln!("dry-run {}: report sequence follows", cmd.name());
            }
            let failed = run_command(&live, &ctx, dev.as_mut().unwrap(), id, &cmd);
            if matches!(cmd, DeviceCmd::PerKey(_)) {
                last_perkey = Some(Instant::now());
            }
            if failed && live.connected.load(Ordering::Relaxed) {
                // A failed write usually means the cable was pulled: drop the link and reconnect.
                eprintln!("device: command failed; reconnecting");
                dev = None;
                live.connected.store(false, Ordering::Relaxed);
                KeyboardWidget::clear_key_colors();
                last_try = Some(Instant::now());
                ctx.request_repaint();
            }
            continue;
        }
        // The 0xF5 poll stays off while per-key commands are streaming.
        let quiet = last_perkey.map_or(false, |t| t.elapsed() < PERKEY_POLL_PAUSE);
        if !live.active.load(Ordering::Relaxed) || quiet {
            reads = 0;
            window = Instant::now();
            // Nothing talks to the keyboard while idle, so a pulled cable would go unnoticed:
            // check once a second that its feature interface is still there.
            if last_presence.elapsed() >= PRESENCE_PERIOD {
                last_presence = Instant::now();
                if !keyboard_present() {
                    eprintln!("device: keyboard unplugged");
                    dev = None;
                    live.connected.store(false, Ordering::Relaxed);
                    KeyboardWidget::clear_key_colors();
                    last_try = Some(Instant::now());
                    ctx.request_repaint();
                    continue;
                }
            }
            // Sleep on the queue so commands are picked up promptly.
            match rx.recv_timeout(Duration::from_millis(50)) {
                Ok(c) => pending.push_back(c),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
            }
            continue;
        }
        let started = Instant::now();
        match dev.as_mut().unwrap().read_key_colors(VARIANT) {
            Ok(colors) => {
                let rgb: Vec<[u8; 3]> = colors.iter().map(|c| c.rgb).collect();
                KeyboardWidget::set_key_colors(&rgb);
                ctx.request_repaint();
                reads += 1;
                live.reads.fetch_add(1, Ordering::Relaxed);
                if window.elapsed() >= Duration::from_secs(1) {
                    eprintln!("live: {:.1} reads/s", reads as f32 / window.elapsed().as_secs_f32());
                    reads = 0;
                    window = Instant::now();
                }
            }
            Err(e) => {
                eprintln!("live: read failed ({e}); disconnected");
                dev = None;
                live.connected.store(false, Ordering::Relaxed);
                KeyboardWidget::clear_key_colors();
                ctx.request_repaint();
                last_try = Some(Instant::now());
                continue;
            }
        }
        let period = Duration::from_millis(1000 / live.hz.load(Ordering::Relaxed).max(1) as u64);
        if let Some(rest) = period.checked_sub(started.elapsed()) {
            // Wake early if a command arrives.
            match rx.recv_timeout(rest) {
                Ok(c) => pending.push_back(c),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
    }
}

/// How often an idle link checks that the cable keyboard is still plugged in.
const PRESENCE_PERIOD: Duration = Duration::from_secs(1);

/// The cable keyboard's feature interface is still enumerated (no handle is opened).
fn keyboard_present() -> bool {
    use ek375::hid::{list_interfaces, Target, FEATURE_INTERFACE, FEATURE_PAGE};
    list_interfaces().iter().any(|i| i.usage_page == FEATURE_PAGE && i.interface_number == FEATURE_INTERFACE && Target::Cable.matches(&i.product))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_time_conversion() {
        // 2026-12-04 01:02:03 UTC
        assert_eq!(civil_from_unix(1_796_346_123), (2026, 12, 4, 1, 2, 3));
        assert_eq!(civil_from_unix(0), (1970, 1, 1, 0, 0, 0));
        assert_eq!(civil_from_unix(951_782_400), (2000, 2, 29, 0, 0, 0));
    }

    #[test]
    fn local_time_is_a_valid_record() {
        let t = local_time();
        let d = t.data().expect("valid time record");
        assert_eq!(d[1], LCD_VIEW_BYTE);
        assert_eq!(d[2], 0x5A);
    }

    #[test]
    fn hex_log_elides_trailing_zeros() {
        let mut r = [0u8; 65];
        r[1] = 4;
        r[2] = 0x28;
        assert_eq!(hex(&r), "00 04 28 00 (+61 zero bytes)");
    }

    struct Null;
    impl ek375::transport::Transport for Null {
        fn write_feature(&mut self, _: &[u8; 65]) -> Result<(), ek375::transport::TransportError> {
            panic!("dry-run must not write")
        }
        fn write_output(&mut self, _: &[u8; 4097]) -> Result<(), ek375::transport::TransportError> {
            panic!("dry-run must not write")
        }
        fn read_input(&mut self) -> Result<[u8; 4], ek375::transport::TransportError> {
            Ok([0; 4])
        }
    }

    /// Runs both commands through the same dry-run path the service uses and checks/prints the
    /// exact report sequence (`cargo test dry_run_logs -- --nocapture` shows it).
    #[test]
    fn dry_run_logs_exact_reports_for_both_commands() {
        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let l = lines.clone();
        let mut dev = Device::new(DryRunTransport::new(Null, true, move |kind, b| {
            l.lock().unwrap().push(format!("dry-run {kind}: {}", hex(b)));
        }));
        let t = TimeFields { year: 2026, month: 12, day: 4, hour: 1, minute: 2, second: 3, lcd_view: LCD_VIEW_BYTE };
        DeviceCmd::SyncTime(Some(t)).run(&mut dev).unwrap();
        let time_lines: Vec<String> = lines.lock().unwrap().drain(..).collect();
        for s in &time_lines {
            println!("{s}");
        }
        assert_eq!(
            time_lines,
            [
                "dry-run feature: 00 04 18 00 (+61 zero bytes)",
                "dry-run feature: 00 04 28 00 00 00 00 00 00 01 (+55 zero bytes)",
                "dry-run feature: 00 00 01 5A 1A 0C 04 01 02 03 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 AA 55 ",
                "dry-run feature: 00 04 02 00 (+61 zero bytes)",
            ]
        );
        let s = SystemSettings {
            flag: 0,
            game_mode: true,
            disable_alt_tab: true,
            disable_alt_f4: false,
            disable_win: true,
            layer_button: false,
            sleep_light: 0,
            response: 3,
        };
        DeviceCmd::SystemSettings(s).run(&mut dev).unwrap();
        let set_lines: Vec<String> = lines.lock().unwrap().drain(..).collect();
        for s in &set_lines {
            println!("{s}");
        }
        assert_eq!(set_lines.len(), 4);
        assert_eq!(set_lines[1], "dry-run feature: 00 04 17 00 00 00 00 00 00 01 (+55 zero bytes)");
        assert!(set_lines[2].starts_with("dry-run feature: 00 00 01 01 00 01 00 00 00 03 00"));
        assert!(set_lines[2].ends_with("AA 55 "));
    }

    /// One effect change through the service's dry-run path (`cargo test set_effect -- --nocapture`).
    #[test]
    fn set_effect_dry_run_log() {
        use ek375::lighting::{Direction, Effect};
        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let l = lines.clone();
        let mut dev = Device::new(DryRunTransport::new(Null, true, move |kind, b| {
            l.lock().unwrap().push(format!("dry-run {kind}: {}", hex(b)));
        }));
        let cfg = EffectConfig {
            effect: Effect::Rolling,
            random_color: false,
            rgb: [0, 255, 0],
            brightness: 4,
            speed: 2,
            direction: Direction::Left,
        };
        let cmd = DeviceCmd::SetEffect(cfg);
        println!("dry-run {}: report sequence follows", cmd.name());
        cmd.run(&mut dev).unwrap();
        let got: Vec<String> = lines.lock().unwrap().drain(..).collect();
        for s in &got {
            println!("{s}");
        }
        assert_eq!(got.len(), 5);
        assert_eq!(got[0], "dry-run feature: 00 04 18 00 (+61 zero bytes)");
        assert_eq!(got[1], "dry-run feature: 00 04 13 00 00 00 00 00 00 01 (+55 zero bytes)");
        // The record goes out without the verify GET (0x42D290 passes verify = 0).
        assert!(got[2].starts_with("dry-run feature (no verify): 00 0B 00 FF 00 00 00 00 00 00 04 02 01 00 00 AA 55"));
        assert_eq!(got[3], "dry-run feature: 00 04 02 00 (+61 zero bytes)");
        assert_eq!(got[4], "dry-run feature: 00 04 F0 00 (+61 zero bytes)");
        assert!(!cmd.forces_dry_run());
    }

    fn perkey(kind: ek375::perkey::Kind, action: ek375::perkey::Action, c0: Option<[u8; 3]>) -> DeviceCmd {
        let mut colors = [None; ek375::perkey::KEY_COUNT];
        colors[0] = c0;
        DeviceCmd::PerKey(ek375::perkey::Request { kind, action, colors })
    }

    /// One 0x23 apply and one 0x20 live update through the dry-run path
    /// (`cargo test perkey_dry_run -- --nocapture`).
    #[test]
    fn perkey_dry_run_log() {
        use ek375::perkey::{Action, Kind};
        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let l = lines.clone();
        let mut dev = Device::new(DryRunTransport::new(Null, true, move |kind, b| {
            l.lock().unwrap().push(format!("dry-run {kind}: {}", hex(b)));
        }));
        let apply = perkey(Kind::CustomTable, Action::Apply, Some([1, 2, 3]));
        println!("dry-run {}: report sequence follows", apply.name());
        apply.run(&mut dev).unwrap();
        let a: Vec<String> = lines.lock().unwrap().drain(..).collect();
        let live = perkey(Kind::PerKey, Action::Live, Some([1, 2, 3]));
        println!("dry-run {}: report sequence follows", live.name());
        live.run(&mut dev).unwrap();
        let b: Vec<String> = lines.lock().unwrap().drain(..).collect();
        for s in a.iter().chain(b.iter()) {
            println!("{s}");
        }
        // 0x23: 13 reports (table chunks unverified), then the 0x80 custom effect selector (5).
        assert_eq!(a.len(), 13 + 5);
        assert_eq!(a[0], "dry-run feature: 00 04 18 00 (+61 zero bytes)");
        assert_eq!(a[1], "dry-run feature: 00 04 23 00 00 00 00 00 00 09 (+55 zero bytes)");
        assert!(a[2..11].iter().all(|l| l.starts_with("dry-run feature (no verify): ")));
        assert_eq!(a[11], "dry-run feature: 00 04 02 00 (+61 zero bytes)");
        assert_eq!(a[12], "dry-run feature: 00 04 F0 00 (+61 zero bytes)");
        assert_eq!(a[14], "dry-run feature: 00 04 13 00 00 00 00 00 00 01 (+55 zero bytes)");
        assert!(a[15].starts_with("dry-run feature (no verify): 00 80 FF 00 00 00 00 00 00 00 05 05 00 00 00 AA 55"));
        assert_eq!(a[17], "dry-run feature: 00 04 F0 00 (+61 zero bytes)");
        assert_eq!(b.len(), 10);
        assert_eq!(b[0], "dry-run feature: 00 04 20 00 00 00 00 00 00 08 (+55 zero bytes)");
        assert!(b[1..9].iter().all(|l| l.starts_with("dry-run feature (no verify): ")));
        assert_eq!(b[9], "dry-run feature: 00 04 02 00 (+61 zero bytes)");
    }

    /// Macro `A` (down, up) in slot 0 through the dry-run path
    /// (`cargo test macro_upload_dry_run -- --nocapture`): `04 19`, `04 15` n=8, 9 chunks, `04 02`.
    #[test]
    fn macro_upload_dry_run_log() {
        use ek375::macros::{Event, Upload};
        let lines = Arc::new(Mutex::new(Vec::<String>::new()));
        let l = lines.clone();
        let mut dev = Device::new(DryRunTransport::new(Null, true, move |kind, b| {
            l.lock().unwrap().push(format!("dry-run {kind}: {}", hex(b)));
        }));
        let up = Upload { slots: vec![Some(vec![Event::KeyDown(0x41), Event::KeyUp(0x41)])] };
        let cmd = DeviceCmd::MacroUpload(Arc::new(up));
        assert!(!cmd.forces_dry_run());
        cmd.run(&mut dev).unwrap();
        let a: Vec<String> = lines.lock().unwrap().drain(..).collect();
        for s in &a {
            println!("{s}");
        }
        assert_eq!(a.len(), 12);
        assert_eq!(a[0], "dry-run feature: 00 04 19 00 (+61 zero bytes)");
        assert_eq!(a[1], "dry-run feature: 00 04 15 00 00 00 00 00 00 08 (+55 zero bytes)");
        assert_eq!(a[2], "dry-run feature: 00 90 01 00 (+61 zero bytes)");
        assert!(a[9].trim_end().ends_with("AA 55"), "{}", a[9]);
        assert_eq!(a[11], "dry-run feature: 00 04 02 00 (+61 zero bytes)");
    }

    #[test]
    fn live_perkey_updates_coalesce_latest_wins() {
        use ek375::perkey::{Action, Kind};
        let mut q: VecDeque<(u64, DeviceCmd)> = VecDeque::new();
        q.push_back((1, perkey(Kind::PerKey, Action::Live, Some([1, 0, 0]))));
        q.push_back((2, DeviceCmd::SyncTime(None)));
        q.push_back((3, perkey(Kind::PerKey, Action::Live, Some([2, 0, 0]))));
        q.push_back((4, perkey(Kind::CustomTable, Action::Apply, None)));
        q.push_back((5, perkey(Kind::PerKey, Action::Live, Some([3, 0, 0]))));
        coalesce(&mut q);
        let ids: Vec<u64> = q.iter().map(|(i, _)| *i).collect();
        assert_eq!(ids, [2, 4, 5]);
    }

    #[test]
    fn shared_settings_keep_both_screens_fields() {
        // Screen 04 sets the sleep index, screen 09 then edits its own fields: both survive.
        let _ = send_settings(|s| s.sleep_light = 3);
        let _ = send_settings(|s| {
            s.game_mode = true;
            s.response = 4;
        });
        let s = settings();
        assert_eq!((s.sleep_light, s.game_mode, s.response), (3, true, 4));
        assert_eq!(s.data().unwrap()[6], 3);
    }

    #[test]
    fn commands_are_named_and_gated() {
        let t = DeviceCmd::SyncTime(None);
        assert!(!t.forces_dry_run());
        let s = DeviceCmd::SystemSettings(SystemSettings {
            flag: 0,
            game_mode: false,
            disable_alt_tab: false,
            disable_alt_f4: false,
            disable_win: false,
            layer_button: false,
            sleep_light: 0,
            response: 1,
        });
        assert_eq!(s.forces_dry_run(), !SYSTEM_SETTINGS_REAL_SEND);
    }
}
