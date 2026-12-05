//! Hook of the LCD screen (05): queues the `0x72` boot-animation upload on the device service and
//! exposes its progress (chunks sent / total) for the progress bar on the upload button.
//! The service sends it to the keyboard (`live::LCD_UPLOAD_REAL_SEND`; `EK375_DRY_RUN=1` holds it back).
use ek375::lcd::Upload;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

static DONE: AtomicU32 = AtomicU32::new(0);
static TOTAL: AtomicU32 = AtomicU32::new(0);
/// 0 idle, 1 queued/running, 2 finished ok, 3 failed.
static BASE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static STATE: AtomicU32 = AtomicU32::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Idle,
    /// Chunks done / total (total 0 while queued).
    Running(u32, u32),
    Done(bool),
}

/// Queue an upload. `Err` = nothing queued (no frames, or no device service).
pub fn submit(up: Upload) -> Result<(), &'static str> {
    up.stream().map_err(|_| "no frames")?;
    DONE.store(0, Ordering::Relaxed);
    TOTAL.store(0, Ordering::Relaxed);
    STATE.store(1, Ordering::Relaxed);
    let base = crate::live::status().and_then(|s| s.last).map_or(0, |e| e.id);
    BASE.store(if base < u64::MAX / 2 { base } else { 0 }, Ordering::Relaxed);
    if crate::live::send(crate::live::DeviceCmd::LcdUpload(Arc::new(up))).is_none() {
        STATE.store(0, Ordering::Relaxed);
        return Err("no device service");
    }
    Ok(())
}

/// Called from the device thread after every chunk.
pub fn set_progress(done: usize, total: usize) {
    DONE.store(done as u32, Ordering::Relaxed);
    TOTAL.store(total as u32, Ordering::Relaxed);
}

/// Called from the device thread when the command ends.
pub fn finish(ok: bool) {
    STATE.store(if ok { 2 } else { 3 }, Ordering::Relaxed);
}

/// A command that never reached the thread (keyboard not connected) is reported by the service as
/// a failed event without running; map that to `Done(false)`.
pub fn progress() -> Progress {
    match STATE.load(Ordering::Relaxed) {
        1 => {
            if let Some(ev) = crate::live::status().and_then(|s| s.last) {
                let fresh = ev.id > BASE.load(Ordering::Relaxed) && ev.id < u64::MAX / 2;
                if fresh && ev.cmd.contains("0x72") && ev.result.is_err() {
                    STATE.store(3, Ordering::Relaxed);
                    return Progress::Done(false);
                }
            }
            Progress::Running(DONE.load(Ordering::Relaxed), TOTAL.load(Ordering::Relaxed))
        }
        2 => Progress::Done(true),
        3 => Progress::Done(false),
        _ => Progress::Idle,
    }
}

/// Acknowledge a finished upload (hides the result).
pub fn clear() {
    if matches!(STATE.load(Ordering::Relaxed), 2 | 3) {
        STATE.store(0, Ordering::Relaxed);
    }
}
