//! Build-time data of the desktop app:
//! - `EK375_VERSION`: the project version, read from the root `Cargo.toml` (the one place the
//!   version is set). `ui/Cargo.toml` must carry the same number; the build stops otherwise.
//! - Windows resources of the release exe: icon (`assets/app.ico`) and version info. Only the
//!   Windows target embeds them; other platforms build without resources.

use std::path::Path;

/// `version = "..."` of the `[package]` table of a Cargo manifest.
fn package_version(manifest: &str) -> Option<String> {
    let mut in_package = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
            continue;
        }
        if in_package {
            if let Some(rest) = line.strip_prefix("version") {
                let v = rest.trim_start().strip_prefix('=')?.trim().trim_matches('"');
                return Some(v.to_owned());
            }
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../Cargo.toml");

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../Cargo.toml");
    let text = std::fs::read_to_string(&root).unwrap_or_else(|e| panic!("cannot read {}: {e}", root.display()));
    let version = package_version(&text).unwrap_or_else(|| panic!("no [package] version in {}", root.display()));
    let own = env!("CARGO_PKG_VERSION");
    if version != own {
        panic!("version mismatch: Cargo.toml says {version}, ui/Cargo.toml says {own}; set ui/Cargo.toml to {version}");
    }
    println!("cargo:rustc-env=EK375_VERSION={version}");

    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/app.ico")
        .set("ProductName", "EK375 Keyboard Manager")
        .set("FileDescription", "EK375 Keyboard Manager - E-Dra EK375 Pro keyboard settings")
        .set("InternalName", "EK375")
        .set("OriginalFilename", "EK375.exe")
        .set("CompanyName", "hoangnguyen")
        .set("LegalCopyright", "Copyright (c) 2026 hoangnguyen. MIT License.")
        .set("FileVersion", &version)
        .set("ProductVersion", &version);
    if let Err(e) = res.compile() {
        panic!("cannot embed Windows resources: {e}");
    }
}
