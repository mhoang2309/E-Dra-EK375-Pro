//! Hook for screen 04 (Light Effect): routes requests to the device service (`crate::live`).
//! Everything stays under the service's dry-run rule (`EK375_DRY_RUN`, default on).
//!
//! The original enqueues one task per control change: task 5 (`0x13`, [`Request::Effect`]) for
//! effect / colour / random / brightness / speed / direction, task 7 (`0x17` system settings,
//! [`Request::Sleep`]) for the sleep time radios.
//!
//! Debounce: slider drags change the effect every frame. [`Request::Effect`] is therefore
//! coalesced: at most one `0x13` per [`MIN_INTERVAL`], always the latest value (the last value of
//! a drag is flushed by [`tick`] once the interval has passed).
use ek375::lighting::{EffectConfig, SleepTime};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Minimum time between two queued `0x13` commands.
pub const MIN_INTERVAL: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// Send `config.reports()` (begin, `0x13`, record, `0x02`, `0xF0`).
    Effect(EffectConfig),
    /// Set `sleep_light` (byte 6 of the shared `0x17` record) and send that record.
    Sleep(SleepTime),
}

#[derive(Default)]
struct Debounce {
    pending: Option<EffectConfig>,
    last_sent: Option<Instant>,
}

static DEBOUNCE: Mutex<Debounce> = Mutex::new(Debounce { pending: None, last_sent: None });

pub fn submit(req: &Request) {
    match req {
        Request::Effect(cfg) => {
            DEBOUNCE.lock().unwrap().pending = Some(*cfg);
            flush(Instant::now(), None);
        }
        Request::Sleep(sleep) => {
            crate::live::send_settings(|s| s.sleep_light = sleep.sleep_light());
        }
    }
}

/// Call once per frame from the screen: sends a pending effect once the interval is over and asks
/// for a repaint so the trailing value is not stuck waiting for input.
pub fn tick(ctx: &eframe::egui::Context) {
    flush(Instant::now(), Some(ctx));
}

fn flush(now: Instant, ctx: Option<&eframe::egui::Context>) {
    let mut d = DEBOUNCE.lock().unwrap();
    let Some(cfg) = d.pending else { return };
    let wait = d.last_sent.map_or(Duration::ZERO, |t| MIN_INTERVAL.saturating_sub(now.duration_since(t)));
    if wait.is_zero() {
        d.pending = None;
        d.last_sent = Some(now);
        drop(d);
        if crate::live::send(crate::live::DeviceCmd::SetEffect(cfg)).is_none() {
            eprintln!("[lighting] {cfg:?} (no device service: UI only)");
        }
    } else if let Some(ctx) = ctx {
        ctx.request_repaint_after(wait);
    }
}
