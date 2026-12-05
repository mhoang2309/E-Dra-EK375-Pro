//! Command line tool for the EK375 Pro. Read-only except `sync-time` (one `0x28` time sync).

use ek375::hid::{list_interfaces, HidTransport, Target};
use ek375::Device;
use std::sync::OnceLock;
use std::time::Duration;

static TARGET: OnceLock<Target> = OnceLock::new();

fn target() -> Target {
    TARGET.get().copied().unwrap_or_default()
}

fn usage() -> ! {
    eprintln!("usage: ek375-cli [--device cable|receiver] <list | read-colors <3|9> | watch-colors [--interval-ms N] [--seconds S] | sync-time [HH:MM]>");
    std::process::exit(2);
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(i) = args.iter().position(|a| a == "--device") {
        let t = match args.get(i + 1).map(String::as_str) {
            Some("cable") => Target::Cable,
            Some("receiver") => Target::Receiver,
            _ => usage(),
        };
        let _ = TARGET.set(t);
        args.drain(i..=i + 1);
    }
    let code = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["list"] => list(),
        ["read-colors", v] => match v.parse::<u8>() {
            Ok(variant @ (3 | 9)) => read_colors(variant),
            _ => usage(),
        },
        ["watch-colors", rest @ ..] => watch_colors(rest),
        ["sync-time"] => sync_time(None),
        ["sync-time", hm] => match hm.split_once(':').and_then(|(h, m)| Some((h.parse::<u8>().ok()?, m.parse::<u8>().ok()?))) {
            Some((h, m)) if h < 24 && m < 60 => sync_time(Some((h, m))),
            _ => usage(),
        },
        ["set-effect", idx, rgb, dir] => match (idx.parse::<usize>(), u32::from_str_radix(rgb, 16), dir.parse::<u8>()) {
            (Ok(i), Ok(c), Ok(d)) if i < ek375::lighting::EFFECTS.len() && d < 4 => set_effect(i, c, d),
            _ => usage(),
        },
        ["paint", kind, keys, rgb] => match (u32::from_str_radix(rgb, 16), keys.split(',').map(|k| k.parse::<usize>()).collect::<Result<Vec<_>, _>>()) {
            (Ok(c), Ok(ks)) if matches!(*kind, "table" | "live") && ks.iter().all(|&k| k < ek375::perkey::KEY_COUNT) => paint(kind == &"table", &ks, c),
            _ => usage(),
        },
        ["perkey-bench", n] => match n.parse::<usize>() {
            Ok(n) if n > 0 => perkey_bench(n),
            _ => usage(),
        },
        _ => usage(),
    };
    std::process::exit(code);
}

/// `paint <table|live> <k1,k2,..> <RRGGBB>`: colour these keys (`PHYSICAL_KEYS` indices), the
/// rest unlit, with the `0x23` table + custom selector (`table`) or one `0x20` frame (`live`).
fn paint(table: bool, keys: &[usize], rgb: u32) -> i32 {
    use ek375::perkey::{Action, Kind, Request, KEY_COUNT};
    let transport = match HidTransport::open_target(target()) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let mut device = Device::new(transport);
    let mut colors = [None; KEY_COUNT];
    for &k in keys {
        colors[k] = Some([(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8]);
    }
    let kind = if table { Kind::CustomTable } else { Kind::PerKey };
    let action = if table { Action::Apply } else { Action::Live };
    match device.set_per_key(&Request { kind, action, colors }) {
        Ok(()) => {
            println!("sent");
            0
        }
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

/// `perkey-bench N`: N real `0x20` frames (a lit column sweeping the keys) as fast as the
/// keyboard accepts them; prints the time per frame.
fn perkey_bench(n: usize) -> i32 {
    use ek375::perkey::{Action, Kind, Request, KEY_COUNT};
    let transport = match HidTransport::open_target(target()) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let mut device = Device::new(transport);
    let start = std::time::Instant::now();
    let mut worst = Duration::ZERO;
    for i in 0..n {
        let t0 = std::time::Instant::now();
        let mut colors = [None; KEY_COUNT];
        colors[i % KEY_COUNT] = Some([0, 255, 0]);
        if let Err(e) = device.set_per_key(&Request { kind: Kind::PerKey, action: Action::Live, colors }) {
            eprintln!("frame {i}: error: {e}");
            return 1;
        }
        worst = worst.max(t0.elapsed());
        if i % 10 == 9 {
            let lit: Vec<usize> = device
                .read_key_colors(9)
                .map(|c| c.iter().enumerate().filter(|(_, k)| k.rgb != [0; 3]).map(|(j, _)| j).collect())
                .unwrap_or_default();
            println!("frame {i}: expected key {}, lit {lit:?}", i % KEY_COUNT);
        }
    }
    let per = start.elapsed() / n as u32;
    println!("{n} frames, {per:?} per frame ({:.1} fps), worst {worst:?}", 1.0 / per.as_secs_f64());
    0
}

/// `set-effect <list index> <RRGGBB> <dir 0..3>`: one real `0x13` write (brightness 5, speed 3).
fn set_effect(idx: usize, rgb: u32, dir: u8) -> i32 {
    use ek375::lighting::{Direction, EffectConfig, EFFECTS};
    let direction = [Direction::Right, Direction::Left, Direction::Up, Direction::Down][dir as usize];
    let cfg = EffectConfig {
        effect: EFFECTS[idx],
        random_color: false,
        rgb: [(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8],
        brightness: 5,
        speed: 3,
        direction,
    };
    let transport = match HidTransport::open_target(target()) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    for r in cfg.reports().unwrap() {
        let end = r.iter().rposition(|b| *b != 0).map_or(4, |i| i + 1);
        eprintln!("report: {:02X?}", &r[..end]);
    }
    let mut device = Device::new(transport);
    match device.set_effect(&cfg) {
        Ok(()) => {
            println!("effect {:?} sent", cfg.effect);
            0
        }
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

/// `watch-colors [--interval-ms N] [--seconds S]`: read-only poll of `0xF5`,
/// one line per read: `t_ms rt_ms changed lit  RRGGBB x81 (PHYSICAL_KEYS order)`.
fn watch_colors(args: &[&str]) -> i32 {
    let mut interval_ms = 100u64;
    let mut seconds: Option<f64> = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match (*a, it.next().and_then(|v| v.parse::<f64>().ok())) {
            ("--interval-ms", Some(v)) => interval_ms = v as u64,
            ("--seconds", Some(v)) => seconds = Some(v),
            _ => usage(),
        }
    }
    let transport = match HidTransport::open_target(target()) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let mut device = Device::new(transport);
    let start = std::time::Instant::now();
    let (mut reads, mut errors, mut changes) = (0u32, 0u32, 0u32);
    let mut prev: Option<Vec<[u8; 3]>> = None;
    while seconds.map_or(true, |s| start.elapsed().as_secs_f64() < s) {
        let t0 = std::time::Instant::now();
        match device.read_key_colors(9) {
            Ok(colors) => {
                reads += 1;
                let rgb: Vec<[u8; 3]> = colors.iter().map(|c| c.rgb).collect();
                let changed = prev.as_ref().map_or(0, |p| {
                    p.iter().zip(&rgb).filter(|(a, b)| a != b).count()
                });
                if changed > 0 {
                    changes += 1;
                }
                let lit = rgb.iter().filter(|c| **c != [0; 3]).count();
                let line: Vec<String> = rgb
                    .iter()
                    .map(|c| format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2]))
                    .collect();
                println!(
                    "{:7} {:3} {:2} {:2}  {}",
                    start.elapsed().as_millis(),
                    t0.elapsed().as_millis(),
                    changed,
                    lit,
                    line.join(" ")
                );
                prev = Some(rgb);
            }
            Err(e) => {
                errors += 1;
                eprintln!("error: {e}");
            }
        }
        if let Some(rest) = Duration::from_millis(interval_ms).checked_sub(t0.elapsed()) {
            std::thread::sleep(rest);
        }
    }
    let secs = start.elapsed().as_secs_f64();
    eprintln!(
        "summary: {reads} reads, {errors} errors, {changes} reads with changes, {:.1} reads/s over {secs:.1}s",
        reads as f64 / secs
    );
    0
}

fn list() -> i32 {
    let interfaces = list_interfaces();
    if interfaces.is_empty() {
        println!("no matching interfaces (VID 05AC PID 024F)");
        return 1;
    }
    for i in interfaces {
        println!(
            "[{}] product={:?} usage_page=0x{:04X} usage=0x{:04X} interface={} reports(in,out,feature)={:?} path={}",
            if Target::Receiver.matches(&i.product) { "receiver" } else { "cable" },
            i.product, i.usage_page, i.usage, i.interface_number, i.report_lengths, i.path
        );
    }
    0
}

fn read_colors(variant: u8) -> i32 {
    let transport = match HidTransport::open_target(target()) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let mut device = Device::new(transport);
    match device.read_colors(variant) {
        Ok(colors) => {
            println!("{} records", colors.len());
            for (i, c) in colors.iter().enumerate() {
                // record layout: [?] [B] [G] [R]
                println!(
                    "{i:3}: raw={:02X} {:02X} {:02X} {:02X}  rgb=#{:02X}{:02X}{:02X}",
                    c[0], c[1], c[2], c[3], c[3], c[2], c[1]
                );
            }
            0
        }
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}

#[cfg(windows)]
fn local_parts() -> (u16, u8, u8, u8, u8, u8) {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        dow: u16,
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

#[cfg(not(windows))]
fn local_parts() -> (u16, u8, u8, u8, u8, u8) {
    (2026, 1, 1, 0, 0, 0)
}

/// `sync-time [HH:MM]`: one real `0x28` time sync (`04 18`, `04 28`, record, `04 02`, each
/// verified). The PC's local date/time, optionally with hour:minute overridden (seconds 0),
/// e.g. to make the change visible on the TFT. `lcd_view` = 1, as captured from the original.
fn sync_time(hm: Option<(u8, u8)>) -> i32 {
    let (year, month, day, mut hour, mut minute, mut second) = local_parts();
    if let Some((h, m)) = hm {
        (hour, minute, second) = (h, m, 0);
    }
    let time = ek375::protocol::TimeFields { year, month, day, hour, minute, second, lcd_view: 1 };
    let transport = match HidTransport::open_target(target()) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let mut device = Device::new(transport);
    match device.sync_time(time) {
        Ok(()) => {
            println!("time sync sent and acknowledged: {year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}");
            0
        }
        Err(e) => {
            eprintln!("error: {e}");
            1
        }
    }
}