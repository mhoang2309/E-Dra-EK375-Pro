//! Per-user settings in `%APPDATA%\ek375\settings.json` (written on first change).
//! Every read and write is best-effort: a missing or unreadable file means "use the default".

use std::path::PathBuf;

const REAL: &str = "send_real_commands";
const LANG: &str = "language";

fn path() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("ek375").join("settings.json"))
}

/// Raw text after `"key":` in the settings file.
fn value(text: &str, key: &str) -> Option<String> {
    let rest = text.split(&format!("\"{key}\"")).nth(1)?;
    let v = rest.split(':').nth(1)?.trim_start();
    Some(v.chars().take_while(|c| c.is_ascii_alphanumeric()).collect())
}

fn read(key: &str) -> Option<String> {
    value(&std::fs::read_to_string(path()?).ok()?, key)
}

/// Rewrite the file with both settings (the one being changed taken from `set`).
fn write(set: (&str, String)) {
    let Some(p) = path() else { return };
    let text = std::fs::read_to_string(&p).unwrap_or_default();
    let get = |k: &str| if set.0 == k { Some(set.1.clone()) } else { value(&text, k) };
    let fields: Vec<String> = [REAL, LANG].iter().filter_map(|k| get(k).map(|v| format!("  \"{k}\": {v}"))).collect();
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(p, format!("{{\n{}\n}}\n", fields.join(",\n")));
}

/// Saved choice of screen 09's "send real commands" switch; `None` when nothing is saved.
pub fn send_real_commands() -> Option<bool> {
    match read(REAL)?.as_str() {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

/// Save the switch. Failures are ignored: the setting then simply does not survive a restart.
pub fn set_send_real_commands(on: bool) {
    write((REAL, on.to_string()));
}

/// Saved UI language (LCID); `None` when nothing is saved.
pub fn language() -> Option<u32> {
    read(LANG)?.parse().ok()
}

pub fn set_language(lcid: u32) {
    write((LANG, lcid.to_string()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_settings_are_read_from_one_file() {
        let text = "{\n  \"send_real_commands\": true,\n  \"language\": 1033\n}\n";
        assert_eq!(value(text, REAL).as_deref(), Some("true"));
        assert_eq!(value(text, LANG).as_deref(), Some("1033"));
        assert_eq!(value("{}", LANG), None);
    }
}
