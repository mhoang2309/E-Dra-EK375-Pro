//! Per-user settings in `%APPDATA%\ek375\settings.json` (written on first change).
//! Every read and write is best-effort: a missing or unreadable file means "use the default".

use std::path::PathBuf;

const KEY: &str = "send_real_commands";

fn path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("ek375").join("settings.json"))
}

/// Saved choice of screen 09's "send real commands" switch; `None` when nothing is saved.
pub fn send_real_commands() -> Option<bool> {
    let text = std::fs::read_to_string(path()?).ok()?;
    let rest = text.split(KEY).nth(1)?;
    let value = rest.split(':').nth(1)?.trim_start();
    if value.starts_with("true") {
        Some(true)
    } else if value.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

/// Save the switch. Failures are ignored: the setting then simply does not survive a restart.
pub fn set_send_real_commands(on: bool) {
    let Some(p) = path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(p, format!("{{\n  \"{KEY}\": {on}\n}}\n"));
}
