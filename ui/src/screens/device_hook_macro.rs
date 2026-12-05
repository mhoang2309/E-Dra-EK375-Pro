//! Hook + local storage of the macros (screens 03 and 02). Macros are JSON files under
//! `%APPDATA%\ek375\macros\<slot>_<name>.json` (export copies to `export\`, import reads `import\`).
//! `submit` queues the whole macro table (`0x19` + `0x15`, `ek375::macros`) on the device service
//! (dry-run unless `EK375_DRY_RUN=0`). Recording reads the real keyboard with `GetAsyncKeyState`
//! and only while the window has the focus.
use ek375::macros::{self, DelayMode, Event, Macro, Upload};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

fn root() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    base.join("ek375").join("macros")
}

pub fn clean(name: &str) -> String {
    let n: String = name.chars().filter(|c| !c.is_control() && !matches!(c, '"' | '\\' | '/' | ':' | '*' | '?' | '<' | '>' | '|')).collect();
    let n = n.trim().to_owned();
    if n.is_empty() { "Macro".to_owned() } else { n }
}

fn file(m: &Macro) -> PathBuf {
    root().join(format!("{:02}_{}.json", m.slot, clean(&m.name)))
}

fn slot_files(slot: u8) -> Vec<PathBuf> {
    let prefix = format!("{slot:02}_");
    fs::read_dir(root())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json") && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&prefix)))
        .collect()
}

/// All saved macros, ordered by slot (invalid files are skipped; the first file of a slot wins).
pub fn list() -> Vec<Macro> {
    let mut v: Vec<Macro> = Vec::new();
    for e in fs::read_dir(root()).into_iter().flatten().flatten() {
        if e.path().extension().is_some_and(|x| x == "json") {
            if let Some(m) = fs::read_to_string(e.path()).ok().and_then(|t| macros::parse(&t)) {
                if !v.iter().any(|o| o.slot == m.slot) {
                    v.push(m);
                }
            }
        }
    }
    v.sort_by_key(|m| m.slot);
    v
}

pub fn save(m: &Macro) {
    let _ = fs::create_dir_all(root());
    let mut m = m.clone();
    m.name = clean(&m.name);
    for old in slot_files(m.slot) {
        let _ = fs::remove_file(old);
    }
    if let Err(e) = fs::write(file(&m), macros::serialize(&m)) {
        eprintln!("[macro] save {}: {e}", m.name);
    }
}

pub fn delete(slot: u8) {
    for p in slot_files(slot) {
        let _ = fs::remove_file(p);
    }
}

/// Lowest slot that no saved macro uses (`None` when all 100 are taken).
pub fn free_slot(all: &[Macro]) -> Option<u8> {
    (0..macros::MAX_MACROS as u8).find(|s| !all.iter().any(|m| m.slot == *s))
}

pub fn fresh_name(all: &[Macro]) -> String {
    let base = crate::strings::kb(531);
    (1..).map(|n| format!("{base} {n}")).find(|n| !all.iter().any(|m| m.name == *n)).unwrap()
}

pub fn export(m: &Macro) -> PathBuf {
    let dir = root().join("export");
    let _ = fs::create_dir_all(&dir);
    let path = dir.join(format!("{}.json", clean(&m.name)));
    if let Err(e) = fs::write(&path, macros::serialize(m)) {
        eprintln!("[macro] export {}: {e}", m.name);
    }
    path
}

/// Imports every valid `*.json` of `import\` into a free slot (invalid files and a full table are
/// skipped, never half-loaded). Returns the new macros.
pub fn import_all() -> Vec<Macro> {
    let mut added = Vec::new();
    let mut all = list();
    for e in fs::read_dir(root().join("import")).into_iter().flatten().flatten() {
        if e.path().extension().is_some_and(|x| x == "json") {
            let Some(mut m) = fs::read_to_string(e.path()).ok().and_then(|t| macros::parse(&t)) else { continue };
            let Some(slot) = free_slot(&all) else { break };
            m.slot = slot;
            let base = clean(&m.name);
            let mut n = base.clone();
            let mut k = 2;
            while all.iter().any(|o| o.name == n) {
                n = format!("{base} ({k})");
                k += 1;
            }
            m.name = n;
            save(&m);
            all.push(m.clone());
            added.push(m);
        }
    }
    added
}

/// Queue the table of every saved macro. Returns false when it cannot be built (too large).
pub fn submit(all: &[Macro]) -> bool {
    match Upload::from_macros(all) {
        Ok(u) if u.table().is_ok() => {
            if crate::live::send(crate::live::DeviceCmd::MacroUpload(Arc::new(u))).is_none() {
                eprintln!("[macro] no device service: UI only");
            }
            true
        }
        Ok(_) | Err(_) => false,
    }
}

/// Bytes the macros use in the upload table (limit `ek375::macros::MAX_USED`).
pub fn used_bytes(all: &[Macro]) -> usize {
    let mut used = macros::INDEX_LEN;
    for m in all {
        if let Ok(e) = macros::encode_events(&m.events) {
            if !e.is_empty() {
                used += 8 + 4 * e.len();
            }
        }
    }
    used
}

// ---------------------------------------------------------------------------------------------
// Recording from the real keyboard
// ---------------------------------------------------------------------------------------------

#[cfg(windows)]
#[link(name = "user32")]
extern "system" {
    fn GetAsyncKeyState(vk: i32) -> i16;
}

#[cfg(windows)]
fn is_down(vk: u16) -> bool {
    // SAFETY: plain Win32 call without pointers.
    unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 }
}

#[cfg(not(windows))]
fn is_down(_vk: u16) -> bool {
    false
}

/// Polls the keyboard once per frame. Key transitions come back in VK order within a frame.
#[derive(Clone)]
pub struct Recorder {
    keys: Vec<u16>,
    down: Vec<bool>,
    last: Option<Instant>,
    first: bool,
}

impl Recorder {
    /// Keys already held when recording starts are ignored until released.
    pub fn start() -> Self {
        let keys = macros::recordable_keys();
        let down = keys.iter().map(|&k| is_down(k)).collect();
        Self { keys, down, last: None, first: true }
    }

    /// New events since the last call, including the delay events chosen by `delay`.
    /// Does nothing (and swallows nothing) while `focused` is false.
    pub fn poll(&mut self, focused: bool, delay: DelayMode) -> Vec<Event> {
        let mut out = Vec::new();
        for (i, &vk) in self.keys.iter().enumerate() {
            let now = focused && is_down(vk);
            if !focused {
                self.down[i] = is_down(vk);
                continue;
            }
            if now == self.down[i] {
                continue;
            }
            self.down[i] = now;
            let t = Instant::now();
            match delay {
                DelayMode::Record if !self.first => {
                    let ms = self.last.map_or(0, |l| t.duration_since(l).as_millis());
                    out.push(Event::Delay(ms.min(macros::MAX_RECORDED_DELAY_MS as u128) as u16));
                }
                DelayMode::Fixed(ms) if !self.first => out.push(Event::Delay(ms)),
                _ => {}
            }
            self.first = false;
            self.last = Some(t);
            out.push(if now { Event::KeyDown(vk) } else { Event::KeyUp(vk) });
        }
        out
    }
}

/// Short list label of an event.
pub fn describe(e: &Event) -> String {
    match *e {
        Event::KeyDown(vk) => format!("{}  (down)", macros::vk_name(vk)),
        Event::KeyUp(vk) => format!("{}  (up)", macros::vk_name(vk)),
        Event::MouseDown(b) => format!("{}  (down)", mouse_name(b)),
        Event::MouseUp(b) => format!("{}  (up)", mouse_name(b)),
        Event::Delay(ms) => format!("{} {ms} {}", crate::strings::kb(506), crate::strings::kb(520)),
    }
}

pub fn mouse_name(b: u8) -> String {
    crate::strings::kb(506 + b as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn used_bytes_counts_auto_delays() {
        let m = Macro { events: vec![Event::KeyDown(0x41), Event::KeyUp(0x41)], ..Macro::new("a", 0) };
        // header 0x190 + 8 + 3 entries
        assert_eq!(used_bytes(&[m]), 0x190 + 8 + 12);
        assert_eq!(used_bytes(&[Macro::new("e", 1)]), 0x190);
    }

    #[test]
    fn free_slot_is_stable_after_delete() {
        let all = vec![Macro::new("a", 0), Macro::new("c", 2)];
        assert_eq!(free_slot(&all), Some(1));
        assert_eq!(free_slot(&[Macro::new("a", 0), Macro::new("b", 1)]), Some(2));
    }
}
