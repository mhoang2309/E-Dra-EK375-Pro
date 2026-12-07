//! Audio capture and frame streaming of the music screen (08).
//!
//! The original captures the default render device with WASAPI loopback ("Default Loopback
//! Device", `0x576E00`). cpal's WASAPI host does the same when an input stream is built on an
//! output device. A worker thread runs the analysis at the original period (15 ms, `Sleep(0xF)`
//! at `0x464978`) and queues the frame as a live `0x20` request (`DeviceCmd::PerKey`, coalesced
//! and sent back to back by the device service, dry-run by default). The thread only works
//! while the screen keeps calling [`update`], or while the window is hidden in the tray with
//! this screen on show; otherwise 300 ms without a call closes the capture stream.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use ek375::music::{Engine, Settings, FRAME_MS};
use ek375::perkey::{Action, Kind, Request, KEY_COUNT};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Every analysed frame is queued (`0x435870` runs once per 15 ms tick); the device service
/// keeps only the newest one while a frame is on the wire (~50 ms), so the keyboard gets
/// frames back to back (~20 fps) instead of one every 150 ms.
const SEND_PERIOD: Duration = Duration::from_millis(FRAME_MS);
const STALE: Duration = Duration::from_millis(300);

struct Shared {
    settings: Settings,
    seen: Instant,
    /// Latest frame as per-key colours (`PHYSICAL_KEYS` order), black = unlit.
    keys: Option<Vec<[u8; 3]>>,
    status: &'static str,
}

static SHARED: OnceLock<Arc<Mutex<Shared>>> = OnceLock::new();

/// Called every UI frame while screen 08 is visible and a profile is active. Returns the live
/// frame (`None` until the first one is computed).
pub fn update(ctx: &eframe::egui::Context, settings: Settings) -> Option<Vec<[u8; 3]>> {
    let shared = SHARED
        .get_or_init(|| {
            let sh = Arc::new(Mutex::new(Shared { settings, seen: Instant::now(), keys: None, status: "starting" }));
            let worker = sh.clone();
            let ctx = ctx.clone();
            std::thread::Builder::new().name("music-audio".into()).spawn(move || run(worker, ctx)).ok();
            sh
        })
        .clone();
    ctx.request_repaint_after(Duration::from_millis(30));
    let mut g = shared.lock().unwrap_or_else(|e| e.into_inner());
    g.settings = settings;
    g.seen = Instant::now();
    g.keys.clone()
}

/// Short status text of the capture ("capturing", "no audio device", ...).
pub fn status() -> &'static str {
    SHARED.get().map_or("idle", |s| s.lock().unwrap_or_else(|e| e.into_inner()).status)
}

struct Capture {
    _stream: cpal::Stream,
    samples: Arc<Mutex<Vec<f32>>>,
}

fn open() -> Result<Capture, &'static str> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("no audio device")?;
    let config = device.default_output_config().map_err(|_| "no audio format")?;
    let channels = config.channels() as usize;
    let samples: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = samples.clone();
    let push = move |frames: &mut dyn Iterator<Item = f32>| {
        let mut buf = sink.lock().unwrap_or_else(|e| e.into_inner());
        let mut ch = 0;
        let (mut l, mut r) = (0.0, 0.0);
        for v in frames {
            match ch {
                0 => l = v,
                1 => r = v,
                _ => {}
            }
            ch += 1;
            if ch == channels {
                buf.push(l);
                buf.push(if channels > 1 { r } else { l });
                ch = 0;
            }
        }
        let len = buf.len();
        if len > 48_000 {
            buf.drain(..len - 48_000);
        }
    };
    let err = |e| eprintln!("[music] audio stream error: {e}");
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => {
            let push = push;
            device.build_input_stream(config.into(), move |d: &[f32], _: &_| push(&mut d.iter().copied()), err, None)
        }
        cpal::SampleFormat::I16 => {
            let push = push;
            device.build_input_stream(
                config.into(),
                move |d: &[i16], _: &_| push(&mut d.iter().map(|&v| v as f32 / 32768.0)),
                err,
                None,
            )
        }
        _ => return Err("unsupported audio format"),
    }
    .map_err(|_| "loopback unavailable")?;
    stream.play().map_err(|_| "loopback unavailable")?;
    Ok(Capture { _stream: stream, samples })
}

fn run(shared: Arc<Mutex<Shared>>, ctx: eframe::egui::Context) {
    let mut capture: Option<Capture> = None;
    let mut engine = Engine::default();
    let mut last_sent: Option<(Instant, Vec<[u8; 3]>)> = None;
    let mut retry = Instant::now();
    loop {
        std::thread::sleep(Duration::from_millis(FRAME_MS));
        let (settings, visible) = {
            let g = shared.lock().unwrap_or_else(|e| e.into_inner());
            (g.settings, g.seen.elapsed() < STALE || crate::tray::kept_alive(g.seen, STALE))
        };
        if !visible {
            // Screen left: stop capturing and streaming until it is shown again.
            if capture.take().is_some() {
                eprintln!("[music] capture stopped");
            }
            last_sent = None;
            let mut g = shared.lock().unwrap_or_else(|e| e.into_inner());
            g.status = "idle";
            g.keys = None;
            continue;
        }
        if capture.is_none() && retry.elapsed() > Duration::from_secs(2) {
            match open() {
                Ok(c) => {
                    eprintln!("[music] system audio (loopback) capture started");
                    capture = Some(c);
                }
                Err(e) => {
                    shared.lock().unwrap_or_else(|e| e.into_inner()).status = e;
                    retry = Instant::now();
                }
            }
        }
        let samples = capture.as_ref().map(|c| std::mem::take(&mut *c.samples.lock().unwrap_or_else(|e| e.into_inner())));
        let Some(samples) = samples else { continue };
        let (_, keys) = engine.tick(&samples, &settings);
        let rgb: Vec<[u8; 3]> = keys.iter().map(|c| c.unwrap_or([0, 0, 0])).collect();
        {
            let mut g = shared.lock().unwrap_or_else(|e| e.into_inner());
            g.status = "capturing";
            g.keys = Some(rgb.clone());
        }
        // Stream like 0x435870: only frames with a lit key, plus one dark frame when it ends.
        let changed = last_sent.as_ref().map_or(true, |(_, p)| *p != rgb);
        let due = last_sent.as_ref().map_or(true, |(t, _)| t.elapsed() >= SEND_PERIOD);
        let dark = rgb.iter().all(|c| *c == [0, 0, 0]);
        let prev_dark = last_sent.as_ref().map_or(true, |(_, p)| p.iter().all(|c| *c == [0, 0, 0]));
        if changed && due && !(dark && prev_dark) {
            let mut colors = [None; KEY_COUNT];
            for (slot, c) in colors.iter_mut().zip(keys.iter()) {
                *slot = *c;
            }
            super::device_hook_perkey::submit(&Request { kind: Kind::PerKey, action: Action::Live, colors });
            last_sent = Some((Instant::now(), rgb));
        } else if dark && prev_dark && last_sent.is_none() {
            last_sent = Some((Instant::now(), rgb));
        }
        ctx.request_repaint();
    }
}
