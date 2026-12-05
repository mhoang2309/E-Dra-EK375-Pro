//! Macros (screen 03) and their upload, rebuilt from `DeviceDriver.exe` (SPEC 5.15).
//!
//! The original keeps macros in SQLite (`t_macro_data`, `t_macrorecord(type, record_index, value)`)
//! and uploads **all of them at once** from `0x42F9A0` (called by the macro-save handler `0x432DD0`
//! right after the records are stored). The upload is the `0x19` / `0x15` pair that SPEC 5.8 had
//! mislabelled "LCD content": a `0xE00`-byte table built by [`Upload::table`].
//!
//! A key refers to a macro with the entry `06 slot mode count` ([`crate::keymap::KeyAction::Macro`],
//! builder `0x416B46..0x416BF4`): `slot` is the index of the macro in the table below, `mode` is the
//! "Play once / Play multiple times / Stop when key again" radio (`0`/`1`/`2`, `0x4119F6`) and `count`
//! the loop count (`1..=255`, only for mode 1, else `0`).
//!
//! Table layout (all offsets in the `0xE00` buffer, zero filled):
//! * `0x000..0x190`: 100 index dwords, entry `slot` = `offset` as 16-bit LE + `00 00`
//!   (`0x42FB69`), or `FF FF FF FF` for a macro without events (`0x42FE06`); unused slots stay 0.
//! * `0x190..`: per macro at `offset`: `u16` LE event count (`0x42FDD5`), 6 zero bytes, then
//!   4-byte events `[delay_lo, delay_hi, code, flags]` (`0x42FC17..0x42FD4F`):
//!   key down `00 00 hid B0`, key up `00 00 hid 30`, mouse down `00 00 btn 90`, mouse up
//!   `00 00 btn 10` (btn `1` left, `4` middle, `2` right), delay `lo hi 00 50` (ms, 16 bit).
//!   Between two non-delay events without a delay record the builder inserts `0A 00 00 50`
//!   (10 ms, `0x42FC47..0x42FC92`). `hid` = [`vk_to_hid`] (`0x4598B0`) of the recorded Windows VK.
//! * Tail: `n = ceil(used / 64) + 1` (`0x42FEC2..0x42FEE2`); `AA 55` at `n * 64 - 2`
//!   (`mov word [ebp+edi-0xe56], 0x55AA`, `0x42FF07`); `(n + 1) * 64` bytes are sent.
//!
//! Sequence: `04 19`; `04 15` with `data[8] = n`; `Sleep(30)`; the table in 64-byte chunks;
//! `Sleep(30)`; `04 02` (no `0x18`, no `0xF0`).
use crate::protocol::{feature_reports, Command, CommandReport, FEATURE_REPORT_LEN};

/// Index table: `0x190` bytes of 4-byte entries = 100 macros.
pub const MAX_MACROS: usize = 100;
pub const INDEX_LEN: usize = 0x190;
/// Stack buffer of the original (`sub esp, 0xEA4`, buffer `[ebp-0xE54]`).
pub const BUFFER_LEN: usize = 0xE00;
/// Largest `n` for which `(n + 1) * 64` still fits the buffer; bounds the used bytes.
pub const MAX_USED: usize = 54 * 64;
pub const MARKER: [u8; 2] = [0xAA, 0x55];
/// Recorder clamp: `cmp eax, 0x7918` (`0x430109`).
pub const MAX_RECORDED_DELAY_MS: u16 = 0x7918;
/// Delay inserted between two events that have none (`mov byte [ecx], 0xA`, `0x42FC57`).
pub const AUTO_DELAY_MS: u16 = 10;
/// `Sleep(0x1E)` after the `0x15` header and after the data (`0x42FF1F`, `0x42FF41`).
pub const PAUSE_MS: u8 = 30;
/// Delay after every other report (same convention as the other commands).
pub const DELAY_MS: u8 = 5;

pub type Report = [u8; FEATURE_REPORT_LEN];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MacroError {
    /// Windows VK without an entry in `0x4598B0` (the original would send code 0).
    UnmappedKey(u16),
    /// Mouse button other than 1 (left), 2 (middle), 3 (right).
    BadMouseButton(u8),
    TooManyMacros(usize),
    /// The table does not fit the original's buffer.
    TooLarge { used: usize },
}

impl std::fmt::Display for MacroError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnmappedKey(vk) => write!(f, "key 0x{vk:X} has no HID usage"),
            Self::BadMouseButton(b) => write!(f, "mouse button {b} is not 1..=3"),
            Self::TooManyMacros(n) => write!(f, "{n} macros, maximum is {MAX_MACROS}"),
            Self::TooLarge { used } => write!(f, "macro data is {used} bytes, maximum is {MAX_USED}"),
        }
    }
}

impl std::error::Error for MacroError {}

/// One recorded event. `record()` gives the original's `t_macrorecord` `(type, value)`:
/// 1 delay, 2 key down, 3 key up, 4 mouse down, 5 mouse up (recorder `0x430350..0x4303A4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Windows virtual-key code.
    KeyDown(u16),
    KeyUp(u16),
    /// 1 left, 2 middle, 3 right.
    MouseDown(u8),
    MouseUp(u8),
    /// Milliseconds.
    Delay(u16),
}

impl Event {
    pub fn record(self) -> (u8, u16) {
        match self {
            Event::Delay(v) => (1, v),
            Event::KeyDown(v) => (2, v),
            Event::KeyUp(v) => (3, v),
            Event::MouseDown(b) => (4, b as u16),
            Event::MouseUp(b) => (5, b as u16),
        }
    }

    pub fn from_record(ty: u8, value: u16) -> Option<Self> {
        Some(match ty {
            1 => Event::Delay(value),
            2 => Event::KeyDown(value),
            3 => Event::KeyUp(value),
            4 => Event::MouseDown(u8::try_from(value).ok()?),
            5 => Event::MouseUp(u8::try_from(value).ok()?),
            _ => return None,
        })
    }

    /// The 4-byte event of the upload table.
    pub fn entry(self) -> Result<[u8; 4], MacroError> {
        let mouse = |b: u8| match b {
            1 => Ok(1u8),
            2 => Ok(4),
            3 => Ok(2),
            _ => Err(MacroError::BadMouseButton(b)),
        };
        let key = |vk: u16| match vk_to_hid(vk) {
            0 => Err(MacroError::UnmappedKey(vk)),
            h => Ok(h),
        };
        Ok(match self {
            Event::Delay(ms) => [ms as u8, (ms >> 8) as u8, 0, 0x50],
            Event::KeyDown(vk) => [0, 0, key(vk)?, 0xB0],
            Event::KeyUp(vk) => [0, 0, key(vk)?, 0x30],
            Event::MouseDown(b) => [0, 0, mouse(b)?, 0x90],
            Event::MouseUp(b) => [0, 0, mouse(b)?, 0x10],
        })
    }
}

/// `0x4598B0`: Windows VK to HID usage (0 = not mapped). Verified entry by entry.
pub fn vk_to_hid(vk: u16) -> u8 {
    match vk {
        0x41..=0x5A => (vk - 0x3D) as u8,
        0x31..=0x39 => (vk - 0x13) as u8,
        0x30 => 0x27,
        0x0D => 0x28,
        0x1B => 0x29,
        0x08 => 0x2A,
        0x09 => 0x2B,
        0x20 => 0x2C,
        0xBD => 0x2D,
        0xBB => 0x2E,
        0xDB => 0x2F,
        0xDD => 0x30,
        0xDC => 0x31,
        0x29A => 0x32,
        0xBA => 0x33,
        0xDE => 0x34,
        0xC0 => 0x35,
        0xBC => 0x36,
        0xBE => 0x37,
        0xBF => 0x38,
        0x14 => 0x39,
        0x70..=0x7B => (vk - 0x70) as u8 + 0x3A,
        0x7C..=0x87 => (vk - 0x7C) as u8 + 0x68,
        0x2C => 0x46,
        0x91 => 0x47,
        0x13 => 0x48,
        0x2D => 0x49,
        0x24 => 0x4A,
        0x21 => 0x4B,
        0x2E => 0x4C,
        0x23 => 0x4D,
        0x22 => 0x4E,
        0x27 => 0x4F,
        0x25 => 0x50,
        0x28 => 0x51,
        0x26 => 0x52,
        0x90 => 0x53,
        0x6F => 0x54,
        0x6A => 0x55,
        0x6D => 0x56,
        0x6B => 0x57,
        0x6C => 0x58,
        0x61..=0x69 => (vk - 0x61) as u8 + 0x59,
        0x60 => 0x62,
        0x6E => 0x63,
        0xA2 => 0xE0,
        0xA0 => 0xE1,
        0xA4 => 0xE2,
        0x5B => 0xE3,
        0xA3 => 0xE4,
        0xA1 => 0xE5,
        0xA5 => 0xE6,
        0x5C => 0xE7,
        0x5D => 0x65,
        0xFE => 0xAF,
        0xE2 => 0x64,
        0x12D => 0xEC,
        0x12E => 0xEB,
        _ => 0,
    }
}

/// Short key label for lists (`A`, `F5`, `Enter`, `LShift` ...).
pub fn vk_name(vk: u16) -> String {
    let fixed = match vk {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x13 => "Pause",
        0x14 => "Caps",
        0x1B => "Esc",
        0x20 => "Space",
        0x21 => "PgUp",
        0x22 => "PgDn",
        0x23 => "End",
        0x24 => "Home",
        0x25 => "Left",
        0x26 => "Up",
        0x27 => "Right",
        0x28 => "Down",
        0x2C => "PrtSc",
        0x2D => "Ins",
        0x2E => "Del",
        0x5B => "LWin",
        0x5C => "RWin",
        0x5D => "Menu",
        0x6A => "Num*",
        0x6B => "Num+",
        0x6C => "NumSep",
        0x6D => "Num-",
        0x6E => "Num.",
        0x6F => "Num/",
        0x90 => "NumLock",
        0x91 => "ScrLock",
        0xA0 => "LShift",
        0xA1 => "RShift",
        0xA2 => "LCtrl",
        0xA3 => "RCtrl",
        0xA4 => "LAlt",
        0xA5 => "RAlt",
        0xBA => ";",
        0xBB => "=",
        0xBC => ",",
        0xBD => "-",
        0xBE => ".",
        0xBF => "/",
        0xC0 => "`",
        0xDB => "[",
        0xDC => "\\",
        0xDD => "]",
        0xDE => "'",
        0xE2 => "Key102",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.to_owned();
    }
    match vk {
        0x30..=0x39 | 0x41..=0x5A => (vk as u8 as char).to_string(),
        0x60..=0x69 => format!("Num{}", vk - 0x60),
        0x70..=0x87 => format!("F{}", vk - 0x6F),
        _ => format!("VK{vk:02X}"),
    }
}

/// Inverse of [`vk_name`] (case-insensitive) for the "insert event" field.
pub fn vk_from_name(name: &str) -> Option<u16> {
    let n = name.trim();
    if n.is_empty() {
        return None;
    }
    (0x08u16..=0xFE).find(|&vk| vk_to_hid(vk) != 0 && vk_name(vk).eq_ignore_ascii_case(n))
}

/// Windows VKs the recorder accepts: mapped keys except the generic Shift/Ctrl/Alt (`10..12`).
pub fn recordable_keys() -> Vec<u16> {
    (0x08u16..=0xFE).filter(|&vk| vk_to_hid(vk) != 0).collect()
}

// ---------------------------------------------------------------------------------------------
// Local macro (screen 03)
// ---------------------------------------------------------------------------------------------

/// Delay radios of screen 03 (`517` record delay, `518` no delay, `519` fixed `N` ms, recorder
/// `0x4300A0`: mode 1 inserts the tick difference, mode 3 the fixed value before every event).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DelayMode {
    Record,
    None,
    Fixed(u16),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Macro {
    pub name: String,
    /// Slot = index in the upload table (stable: deleting a macro leaves a gap).
    pub slot: u8,
    pub delay: DelayMode,
    pub events: Vec<Event>,
}

impl Macro {
    pub fn new(name: &str, slot: u8) -> Self {
        Self { name: name.to_owned(), slot, delay: DelayMode::Record, events: Vec::new() }
    }
}

/// Play mode of the key entry (radios `196..198`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayMode {
    Once,
    /// Loop count `1..=255`.
    Repeat(u8),
    /// Plays until the key is pressed again.
    UntilKeyAgain,
}

impl PlayMode {
    /// `(b20, b24)` of the key entry (`0x41198x`: `[ebp-0x30]` radio value, `[ebp-0x2c]` count).
    pub fn bytes(self) -> (u8, u8) {
        match self {
            PlayMode::Once => (0, 0),
            PlayMode::Repeat(n) => (1, n.max(1)),
            PlayMode::UntilKeyAgain => (2, 0),
        }
    }

    pub fn from_bytes(mode: u8, count: u8) -> Option<Self> {
        match mode {
            0 => Some(PlayMode::Once),
            1 => Some(PlayMode::Repeat(count.max(1))),
            2 => Some(PlayMode::UntilKeyAgain),
            _ => None,
        }
    }
}

// ---- JSON (no dependencies): {"name":"X","slot":0,"delay":"record|none|<ms>","events":[[2,65],[3,65]]} ----

pub fn serialize(m: &Macro) -> String {
    let name: String = m.name.chars().filter(|c| !c.is_control() && *c != '"' && *c != '\\').collect();
    let delay = match m.delay {
        DelayMode::Record => "\"record\"".to_owned(),
        DelayMode::None => "\"none\"".to_owned(),
        DelayMode::Fixed(ms) => ms.to_string(),
    };
    let ev: Vec<String> = m
        .events
        .iter()
        .map(|e| {
            let (t, v) = e.record();
            format!("[{t},{v}]")
        })
        .collect();
    format!("{{\"name\":\"{name}\",\"slot\":{},\"delay\":{delay},\"events\":[{}]}}\n", m.slot, ev.join(","))
}

/// Strict: any malformed field rejects the whole file.
pub fn parse(text: &str) -> Option<Macro> {
    let n0 = text.find("\"name\":\"")? + 8;
    let name = text[n0..n0 + text[n0..].find('"')?].to_owned();
    let s0 = text.find("\"slot\":")? + 7;
    let slot: u8 = text[s0..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
    if slot as usize >= MAX_MACROS {
        return None;
    }
    let d0 = text.find("\"delay\":")? + 8;
    let rest = text[d0..].trim_start();
    let delay = if rest.starts_with("\"record\"") {
        DelayMode::Record
    } else if rest.starts_with("\"none\"") {
        DelayMode::None
    } else {
        DelayMode::Fixed(rest.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?)
    };
    let e0 = text.find("\"events\":[")? + 10;
    let end = text[e0..].rfind(']')?;
    let body = &text[e0..e0 + end];
    let mut events = Vec::new();
    let mut rest = body.trim();
    while !rest.is_empty() {
        let rest0 = rest.strip_prefix('[')?;
        let close = rest0.find(']')?;
        let (t, v) = rest0[..close].split_once(',')?;
        events.push(Event::from_record(t.trim().parse().ok()?, v.trim().parse().ok()?)?);
        rest = rest0[close + 1..].trim_start().trim_start_matches(',').trim_start();
    }
    Some(Macro { name, slot, delay, events })
}

// ---------------------------------------------------------------------------------------------
// Upload (`0x19` / `0x15`)
// ---------------------------------------------------------------------------------------------

/// Event entries of one macro including the builder's automatic 10 ms delays.
pub fn encode_events(events: &[Event]) -> Result<Vec<[u8; 4]>, MacroError> {
    let mut out: Vec<[u8; 4]> = Vec::new();
    let mut prev_delay = false;
    for e in events {
        if let Event::Delay(_) = e {
            out.push(e.entry()?);
            prev_delay = true;
        } else {
            if !prev_delay && !out.is_empty() {
                out.push(Event::Delay(AUTO_DELAY_MS).entry()?);
            }
            out.push(e.entry()?);
            prev_delay = false;
        }
    }
    Ok(out)
}

/// What the macro-save handler uploads: macros by slot (`None` = no macro in that slot).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Upload {
    pub slots: Vec<Option<Vec<Event>>>,
}

impl Upload {
    pub fn from_macros(macros: &[Macro]) -> Result<Self, MacroError> {
        let len = macros.iter().map(|m| m.slot as usize + 1).max().unwrap_or(0);
        if len > MAX_MACROS {
            return Err(MacroError::TooManyMacros(len));
        }
        let mut slots = vec![None; len];
        for m in macros {
            slots[m.slot as usize] = Some(m.events.clone());
        }
        Ok(Self { slots })
    }

    /// `(n, data)`: `n` = the `0x15` chunk byte, `data` = `(n + 1) * 64` bytes to send.
    pub fn table(&self) -> Result<(u8, Vec<u8>), MacroError> {
        if self.slots.len() > MAX_MACROS {
            return Err(MacroError::TooManyMacros(self.slots.len()));
        }
        let mut buf = vec![0u8; BUFFER_LEN];
        let mut cur = INDEX_LEN;
        for (i, slot) in self.slots.iter().enumerate() {
            let entries = match slot {
                Some(ev) if !ev.is_empty() => encode_events(ev)?,
                _ => {
                    buf[i * 4..i * 4 + 4].copy_from_slice(&[0xFF; 4]);
                    continue;
                }
            };
            let end = cur + 8 + entries.len() * 4;
            if end > MAX_USED {
                return Err(MacroError::TooLarge { used: end });
            }
            buf[i * 4] = cur as u8;
            buf[i * 4 + 1] = (cur >> 8) as u8;
            buf[cur] = entries.len() as u8;
            buf[cur + 1] = (entries.len() >> 8) as u8;
            for (k, e) in entries.iter().enumerate() {
                buf[cur + 8 + k * 4..cur + 12 + k * 4].copy_from_slice(e);
            }
            cur = end;
        }
        let n = cur.div_ceil(64) + 1;
        buf[n * 64 - 2..n * 64].copy_from_slice(&MARKER);
        buf.truncate((n + 1) * 64);
        Ok((n as u8, buf))
    }

    /// Reports with the pause (ms) the original makes after each of them.
    pub fn steps(&self) -> Result<Vec<(Report, u8)>, MacroError> {
        let (n, data) = self.table()?;
        let cmd = |c: Command, b8: Option<u8>| {
            let mut args = [0u8; 62];
            if let Some(v) = b8 {
                args[6] = v; // data byte 8
            }
            CommandReport::new(c, &args).expect("fixed size").wire()
        };
        let mut s = vec![(cmd(Command::LcdBegin, None), DELAY_MS), (cmd(Command::LcdData, Some(n)), PAUSE_MS)];
        let chunks = feature_reports(&data);
        let last = chunks.len() - 1;
        s.extend(chunks.into_iter().enumerate().map(|(i, r)| (r, if i == last { PAUSE_MS } else { DELAY_MS })));
        s.push((cmd(Command::Commit, None), DELAY_MS));
        Ok(s)
    }

    pub fn reports(&self) -> Result<Vec<Report>, MacroError> {
        Ok(self.steps()?.into_iter().map(|(r, _)| r).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vk_table_matches_vendor_table() {
        assert_eq!(vk_to_hid(0x41), 4); // A
        assert_eq!(vk_to_hid(0x5A), 0x1D);
        assert_eq!(vk_to_hid(0x31), 0x1E);
        assert_eq!(vk_to_hid(0x39), 0x26);
        assert_eq!(vk_to_hid(0x30), 0x27);
        assert_eq!(vk_to_hid(0x0D), 0x28);
        assert_eq!(vk_to_hid(0x7B), 0x45); // F12
        assert_eq!(vk_to_hid(0x7C), 0x68); // F13
        assert_eq!(vk_to_hid(0x87), 0x73);
        assert_eq!(vk_to_hid(0x69), 0x61); // Num9
        assert_eq!(vk_to_hid(0x60), 0x62);
        assert_eq!(vk_to_hid(0xA0), 0xE1);
        assert_eq!(vk_to_hid(0xA5), 0xE6);
        assert_eq!(vk_to_hid(0x5D), 0x65);
        assert_eq!(vk_to_hid(0x10), 0); // generic Shift not mapped
        assert_eq!(vk_to_hid(0x01), 0);
    }

    #[test]
    fn event_entries() {
        assert_eq!(Event::KeyDown(0x41).entry().unwrap(), [0, 0, 4, 0xB0]);
        assert_eq!(Event::KeyUp(0x41).entry().unwrap(), [0, 0, 4, 0x30]);
        assert_eq!(Event::MouseDown(1).entry().unwrap(), [0, 0, 1, 0x90]);
        assert_eq!(Event::MouseUp(2).entry().unwrap(), [0, 0, 4, 0x10]);
        assert_eq!(Event::MouseDown(3).entry().unwrap(), [0, 0, 2, 0x90]);
        assert_eq!(Event::Delay(0x1234).entry().unwrap(), [0x34, 0x12, 0, 0x50]);
        assert_eq!(Event::KeyDown(0x10).entry(), Err(MacroError::UnmappedKey(0x10)));
        assert_eq!(Event::MouseDown(4).entry(), Err(MacroError::BadMouseButton(4)));
    }

    #[test]
    fn auto_delay_between_events() {
        let ev = [Event::KeyDown(0x41), Event::KeyUp(0x41), Event::Delay(100), Event::KeyDown(0x42)];
        let e = encode_events(&ev).unwrap();
        assert_eq!(
            e,
            vec![[0, 0, 4, 0xB0], [10, 0, 0, 0x50], [0, 0, 4, 0x30], [100, 0, 0, 0x50], [0, 0, 5, 0xB0]]
        );
        // a leading delay never gets an extra one, nor does the first event
        let e = encode_events(&[Event::Delay(5), Event::KeyDown(0x41)]).unwrap();
        assert_eq!(e, vec![[5, 0, 0, 0x50], [0, 0, 4, 0xB0]]);
    }

    #[test]
    fn empty_upload_is_index_and_marker() {
        let (n, d) = Upload::default().table().unwrap();
        assert_eq!(n, 8); // used = 0x190 -> 6 + 1 + 1
        assert_eq!(d.len(), 9 * 64);
        assert_eq!(&d[510..512], &MARKER);
        assert!(d[..510].iter().all(|&b| b == 0));
        assert!(d[512..].iter().all(|&b| b == 0));
    }

    #[test]
    fn two_macros_with_a_gap() {
        let up = Upload {
            slots: vec![Some(vec![Event::KeyDown(0x41), Event::KeyUp(0x41)]), None, Some(vec![])],
        };
        let (n, d) = up.table().unwrap();
        // used = 0x190 + 8 + 3*4 = 420 -> ceil 7 -> n = 8
        assert_eq!(n, 8);
        assert_eq!(&d[0..4], &[0x90, 0x01, 0, 0]);
        assert_eq!(&d[4..8], &[0xFF; 4]);
        assert_eq!(&d[8..12], &[0xFF; 4]);
        assert_eq!(&d[12..16], &[0; 4]);
        assert_eq!(&d[0x190..0x192], &[3, 0]);
        assert_eq!(&d[0x192..0x198], &[0; 6]);
        assert_eq!(&d[0x198..0x1A4], &[0, 0, 4, 0xB0, 10, 0, 0, 0x50, 0, 0, 4, 0x30]);
        assert_eq!(&d[510..512], &MARKER);
    }

    #[test]
    fn sequence_bytes() {
        let up = Upload { slots: vec![Some(vec![Event::KeyDown(0x41), Event::KeyUp(0x41)])] };
        let r = up.reports().unwrap();
        // 04 19 / 04 15 n / 9 data chunks / 04 02
        assert_eq!(r.len(), 2 + 9 + 1);
        assert_eq!(&r[0][..4], &[0, 0x04, 0x19, 0]);
        assert_eq!(&r[1][..10], &[0, 0x04, 0x15, 0, 0, 0, 0, 0, 0, 8]);
        assert_eq!(&r[2][1..5], &[0x90, 0x01, 0, 0]);
        assert_eq!(&r[10][..4], &[0, 0, 0, 0]);
        assert_eq!(&r[11][..4], &[0, 0x04, 0x02, 0]);
        let s = up.steps().unwrap();
        assert_eq!((s[1].1, s[10].1, s[9].1), (PAUSE_MS, PAUSE_MS, DELAY_MS));
        // marker is the last two bytes of data chunk 8 (offset 510 -> chunk 7, bytes 62/63)
        assert_eq!(&r[2 + 7][63..65], &MARKER);
    }

    #[test]
    fn limits() {
        let big = vec![Event::KeyDown(0x41); 1000];
        assert!(matches!(Upload { slots: vec![Some(big)] }.table(), Err(MacroError::TooLarge { .. })));
        assert!(matches!(Upload { slots: vec![None; 101] }.table(), Err(MacroError::TooManyMacros(101))));
        // largest accepted macro still gives a table inside the buffer
        let fit = (MAX_USED - INDEX_LEN - 8) / 4;
        let (n, d) = Upload { slots: vec![Some(vec![Event::Delay(1); fit])] }.table().unwrap();
        assert!(d.len() <= BUFFER_LEN && n as usize + 1 == d.len() / 64);
    }

    #[test]
    fn json_round_trip() {
        let m = Macro {
            name: "Test".into(),
            slot: 7,
            delay: DelayMode::Fixed(25),
            events: vec![Event::KeyDown(0x41), Event::Delay(120), Event::KeyUp(0x41), Event::MouseDown(1), Event::MouseUp(1)],
        };
        assert_eq!(parse(&serialize(&m)).unwrap(), m);
        let mut e = m.clone();
        e.delay = DelayMode::Record;
        e.events.clear();
        assert_eq!(parse(&serialize(&e)).unwrap(), e);
        assert!(parse("{\"name\":\"x\",\"slot\":200,\"delay\":\"none\",\"events\":[]}").is_none());
        assert!(parse("{\"name\":\"x\",\"slot\":1,\"delay\":\"none\",\"events\":[[9,1]]}").is_none());
    }

    #[test]
    fn names_and_play_modes() {
        assert_eq!(vk_from_name("a"), Some(0x41));
        assert_eq!(vk_from_name("F5"), Some(0x74));
        assert_eq!(vk_from_name("enter"), Some(0x0D));
        assert_eq!(vk_from_name("nonsense"), None);
        for vk in recordable_keys() {
            assert_eq!(vk_from_name(&vk_name(vk)).map(vk_to_hid), Some(vk_to_hid(vk)), "{vk:#x}");
        }
        assert_eq!(PlayMode::Once.bytes(), (0, 0));
        assert_eq!(PlayMode::Repeat(5).bytes(), (1, 5));
        assert_eq!(PlayMode::UntilKeyAgain.bytes(), (2, 0));
        assert_eq!(PlayMode::from_bytes(1, 0), Some(PlayMode::Repeat(1)));
    }
}
