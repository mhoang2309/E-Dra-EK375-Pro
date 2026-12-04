//! Read-only command line tool for the EK375 Pro.

use ek375::hid::{list_interfaces, HidTransport, Target};
use ek375::Device;
use std::sync::OnceLock;
use std::time::Duration;

static TARGET: OnceLock<Target> = OnceLock::new();

fn target() -> Target {
    TARGET.get().copied().unwrap_or_default()
}

fn usage() -> ! {
    eprintln!("usage: ek375-cli [--device cable|receiver] <list | read-colors <3|9> | watch-colors [--interval-ms N] [--seconds S]>");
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
        _ => usage(),
    };
    std::process::exit(code);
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
