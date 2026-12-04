//! Live keyboard link: a background thread that connects to the cable keyboard and, while the
//! Light Effect screen is visible, polls the `0xF5` per-key colour readback and mirrors it on the
//! keyboard widget. The only HID traffic is the existing read sequence (`0xF5` request, status
//! and payload reads, `0x02` end-of-read report); nothing else is ever written.
use crate::widgets::key_colors::KeyboardWidget;
use eframe::egui;
use ek375::device::Device;
use ek375::hid::HidTransport;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Reconnect poll period while no keyboard is open.
const RECONNECT: Duration = Duration::from_secs(2);
/// Variant argument of `0xF5` (per-key RGB, 4 bytes per key).
const VARIANT: u8 = 9;

/// State shared between the UI and the device thread.
pub struct Live {
    /// True while the Light Effect screen is on screen (UI sets it every frame).
    pub active: AtomicBool,
    pub connected: AtomicBool,
    /// Target poll rate in Hz (a read takes ~60 ms, so ~16 Hz is the ceiling).
    pub hz: AtomicU32,
    /// Successful reads so far.
    pub reads: AtomicU32,
}

impl Live {
    /// Start the device thread. `hz` is the requested polling rate (clamped to 1..=16).
    pub fn spawn(ctx: egui::Context, hz: u32) -> Arc<Live> {
        let live = Arc::new(Live {
            active: AtomicBool::new(false),
            connected: AtomicBool::new(false),
            hz: AtomicU32::new(hz.clamp(1, 16)),
            reads: AtomicU32::new(0),
        });
        let l = live.clone();
        std::thread::Builder::new().name("ek375-live".into()).spawn(move || run(l, ctx)).expect("spawn device thread");
        live
    }
}

fn run(live: Arc<Live>, ctx: egui::Context) {
    let mut dev: Option<Device<HidTransport>> = None;
    let mut last_try: Option<Instant> = None;
    let (mut reads, mut window) = (0u32, Instant::now());
    loop {
        if dev.is_none() {
            if last_try.map_or(false, |t| t.elapsed() < RECONNECT) {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            last_try = Some(Instant::now());
            match HidTransport::open() {
                Ok(t) if t.has_feature() => {
                    eprintln!("live: connected to cable keyboard");
                    dev = Some(Device::new(t));
                    live.connected.store(true, Ordering::Relaxed);
                    ctx.request_repaint();
                }
                _ => continue,
            }
        }
        if !live.active.load(Ordering::Relaxed) {
            reads = 0;
            window = Instant::now();
            std::thread::sleep(Duration::from_millis(50));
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
            std::thread::sleep(rest);
        }
    }
}
