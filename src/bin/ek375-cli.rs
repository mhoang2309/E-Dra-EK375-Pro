//! Read-only command line tool for the EK375 Pro.

use ek375::hid::{list_interfaces, HidTransport};
use ek375::Device;
use hidapi::HidApi;

fn usage() -> ! {
    eprintln!("usage: ek375-cli <list | read-colors <3|9>>");
    std::process::exit(2);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["list"] => list(),
        ["read-colors", v] => match v.parse::<u8>() {
            Ok(variant @ (3 | 9)) => read_colors(variant),
            _ => usage(),
        },
        _ => usage(),
    };
    std::process::exit(code);
}

fn list() -> i32 {
    let api = match HidApi::new() {
        Ok(api) => api,
        Err(e) => {
            eprintln!("error: {e}");
            return 1;
        }
    };
    let interfaces = list_interfaces(&api);
    if interfaces.is_empty() {
        println!("no matching interfaces (VID 05AC PID 024F)");
        return 1;
    }
    for i in interfaces {
        println!(
            "usage_page=0x{:04X} usage=0x{:04X} interface={} path={}",
            i.usage_page, i.usage, i.interface_number, i.path
        );
    }
    0
}

fn read_colors(variant: u8) -> i32 {
    let transport = match HidTransport::open() {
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
