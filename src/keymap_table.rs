//! Key-remapping tables of screen 02 (Custom Key): commands `0x11` (base layer, builder
//! `0x416400`, send loop `0x416750`) and `0x27` (Fn layer, builder `0x416F30`),
//! described in SPEC 5.12.
//!
//! Layout (both builders): a zeroed `0x30C`-byte buffer; every configured record writes its 4-byte
//! entry at `key_index * 4` (`key_index` from `KeyboardLayout.xml` = `PhysicalKey::index`);
//! records of type 0 / 4 write nothing; finally `AA 55` (`mov word [ebp-0x122], 0x55AA`) at
//! offset `0x23E`. Only the first `0x2B6` (base) / `0x2AC` (Fn) bytes are sent. An all-zero entry
//! means "no override" (factory behaviour): the original's default configuration has no records,
//! so its default table is all zeros plus the marker ([`KeyMap::default`]).
//!
//! Sequence per layer: `04 18`, `04 11|27` (`byte[8] = 9`), table in 64-byte chunks, `04 02`,
//! `04 F0`. The original uploads each layer on its own.
use crate::keymap::KeyAction;
use crate::protocol::{feature_reports, Command, CommandReport, FEATURE_REPORT_LEN};
use std::collections::BTreeMap;

pub const BUFFER_LEN: usize = 0x30C;
pub const BASE_LEN: usize = 0x2B6;
pub const FN_LEN: usize = 0x2AC;
pub const MARKER_OFFSET: usize = 0x23E;
pub const MARKER: [u8; 2] = [0xAA, 0x55];
/// Entries 0..=142 end before the marker (entry 143 would overlap it).
pub const ENTRY_COUNT: usize = 143;
/// `Sleep` after each report (`[this+0x850]` not recovered; 5 ms like the other commands).
pub const DELAY_MS: u8 = 5;

pub type Report = [u8; FEATURE_REPORT_LEN];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Base,
    Fn,
}

impl Layer {
    pub fn command(self) -> Command {
        match self {
            Layer::Base => Command::BaseKeyMap,
            Layer::Fn => Command::FnKeyMap,
        }
    }
    pub fn len(self) -> usize {
        match self {
            Layer::Base => BASE_LEN,
            Layer::Fn => FN_LEN,
        }
    }
}

/// Entries of one layer. `Default` is the original's default (no overrides).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyMap {
    entries: [[u8; 4]; ENTRY_COUNT],
}

impl Default for KeyMap {
    fn default() -> Self {
        Self { entries: [[0; 4]; ENTRY_COUNT] }
    }
}

impl KeyMap {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn get(&self, index: u8) -> [u8; 4] {
        self.entries.get(index as usize).copied().unwrap_or([0; 4])
    }

    /// Returns false when `index` is outside the table.
    pub fn set(&mut self, index: u8, entry: [u8; 4]) -> bool {
        match self.entries.get_mut(index as usize) {
            Some(e) => {
                *e = entry;
                true
            }
            None => false,
        }
    }

    pub fn set_action(&mut self, index: u8, action: KeyAction) -> bool {
        match action.encode() {
            Ok(e) => self.set(index, e),
            Err(_) => false,
        }
    }

    /// Back to "no override" for one key.
    pub fn clear(&mut self, index: u8) {
        self.set(index, [0; 4]);
    }

    /// Non-zero entries as `(index, entry)`.
    pub fn overrides(&self) -> impl Iterator<Item = (u8, [u8; 4])> + '_ {
        self.entries.iter().enumerate().filter(|(_, e)| **e != [0; 4]).map(|(i, e)| (i as u8, *e))
    }

    /// True when any key plays a macro (entry type 6, SPEC 5.15).
    pub fn uses_macros(&self) -> bool {
        self.entries.iter().any(|e| e[0] == 6)
    }

    /// The bytes the original sends for `layer` (`0x2B6` / `0x2AC`).
    pub fn to_bytes(&self, layer: Layer) -> Vec<u8> {
        let mut buf = [0u8; BUFFER_LEN];
        for (i, e) in self.entries.iter().enumerate() {
            buf[i * 4..i * 4 + 4].copy_from_slice(e);
        }
        buf[MARKER_OFFSET..MARKER_OFFSET + 2].copy_from_slice(&MARKER);
        buf[..layer.len()].to_vec()
    }
}

/// Whole sequence of one layer: `04 18`, `04 11|27`, table, `04 02`, `04 F0`.
pub fn layer_reports(layer: Layer, map: &KeyMap) -> Vec<Report> {
    let cmd = |c: Command, b8: Option<u8>| {
        let mut args = [0u8; 62];
        if let Some(v) = b8 {
            args[6] = v; // data byte 8
        }
        CommandReport::new(c, &args).expect("fixed size").wire()
    };
    let mut r = vec![cmd(Command::Begin, None), cmd(layer.command(), Some(9))];
    r.extend(feature_reports(&map.to_bytes(layer)));
    r.push(cmd(Command::Commit, None));
    r.push(cmd(Command::Finalize, None));
    r
}

/// What Apply submits: both layers, each as its own transaction (base first).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub base: KeyMap,
    pub fn_layer: KeyMap,
}

impl Request {
    pub fn reports(&self) -> Vec<Report> {
        let mut r = layer_reports(Layer::Base, &self.base);
        r.extend(layer_reports(Layer::Fn, &self.fn_layer));
        r
    }
}

/// Consumer usages of the 18 function icons: record type 12 codes 500..=517, switch `0x415090`
/// (jump table `0x415238`). Entry `[03, lo, hi, 00]`.
pub const ICON_USAGES: [u16; 18] = [
    0x0194, 0x0192, 0x018A, 0x0183, // my computer, calculator, mail, media player
    0x00CD, 0x00B7, 0x00B6, 0x00B5, 0x00E9, 0x00EA, 0x00E2, // play/pause stop prev next vol+ vol- mute
    0x0223, 0x0227, 0x0226, 0x0224, 0x0225, 0x022A, 0x0221, // home refresh stop back fwd fav search
];

// ---------------------------------------------------------------------------------------------
// Local profiles (JSON): {"name":"X","mode":0,"base":{"38":"02001400"},"fn":{...}}
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    /// "Momentary"/"Toggle" link of the screen; UI only (its wire encoding is not recovered).
    pub mode: u8,
    pub base: KeyMap,
    pub fn_layer: KeyMap,
}

fn section(m: &KeyMap) -> String {
    let items: Vec<String> =
        m.overrides().map(|(i, e)| format!("\"{i}\":\"{:02x}{:02x}{:02x}{:02x}\"", e[0], e[1], e[2], e[3])).collect();
    format!("{{{}}}", items.join(","))
}

pub fn serialize(p: &Profile) -> String {
    let name: String = p.name.chars().filter(|c| !c.is_control() && *c != '"' && *c != '\\').collect();
    format!("{{\"name\":\"{name}\",\"mode\":{},\"base\":{},\"fn\":{}}}\n", p.mode, section(&p.base), section(&p.fn_layer))
}

fn parse_section(text: &str, key: &str) -> Option<KeyMap> {
    let s = text.find(&format!("\"{key}\":{{"))? + key.len() + 4;
    let body = &text[s..s + text[s..].find('}')?];
    let mut map = BTreeMap::new();
    for item in body.split(',').filter(|t| !t.trim().is_empty()) {
        let (k, v) = item.split_once(':')?;
        let idx: u8 = k.trim().trim_matches('"').parse().ok()?;
        let v = v.trim().trim_matches('"');
        if v.len() != 8 || !v.is_ascii() {
            return None;
        }
        let w = u32::from_str_radix(v, 16).ok()?;
        map.insert(idx, w.to_be_bytes());
    }
    let mut m = KeyMap::default();
    for (i, e) in map {
        if !m.set(i, e) {
            return None;
        }
    }
    Some(m)
}

/// Strict: any malformed entry rejects the whole file.
pub fn parse(text: &str) -> Option<Profile> {
    let n0 = text.find("\"name\":\"")? + 8;
    let name = text[n0..n0 + text[n0..].find('"')?].to_owned();
    let m0 = text.find("\"mode\":")? + 7;
    let mode: u8 = text[m0..].split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()?;
    Some(Profile { name, mode, base: parse_section(text, "base")?, fn_layer: parse_section(text, "fn")? })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::PHYSICAL_KEYS;

    /// Record as the original keeps it (`+0x18` type, `+0x1C`, `+0x20`, `+0x24`).
    struct Rec {
        ty: u32,
        index: usize,
        c1c: u32,
        c20: u32,
        c24: u32,
    }

    fn conv(x: u32) -> u8 {
        // 0x459EC0
        match x {
            0xE0..=0xE7 => 1 << (x - 0xE0),
            _ => x as u8,
        }
    }

    /// Line-by-line port of the entry writes of `0x416400`..`0x416F13` / `0x416F30` (without the
    /// F1-F3/D3/macro-lookup record kinds, which the UI never creates).
    fn original_build(recs: &[Rec], len: usize) -> Vec<u8> {
        let mut b = [0u8; BUFFER_LEN];
        for r in recs {
            let o = r.index * 4;
            match r.ty {
                0 | 4 => {}
                1 => b[o..o + 2].copy_from_slice(&0x0305u16.to_le_bytes()),
                2 => {
                    b[o] = 2;
                    b[o + 1] = conv(r.c20);
                    b[o + 2] = conv(r.c1c);
                    if r.c20 == 0 && (0xE0..=0xE7).contains(&r.c1c) {
                        b[o + 1] = conv(r.c1c);
                        b[o + 2] = 0;
                    }
                }
                3 => {
                    b[o] = 6;
                    b[o + 1] = r.c1c as u8; // slot (index of the macro list)
                    b[o + 2] = r.c20 as u8;
                    b[o + 3] = r.c24 as u8;
                }
                5 => {
                    b[o] = 1;
                    let w: u16 = match r.c1c {
                        1 => 0x101,
                        2 => 0x401,
                        3 => 0x201,
                        4 => 0x301,
                        5 => 0x103,
                        6 => 0xff03,
                        7 => 0x801,
                        8 => 0x1001,
                        _ => 0,
                    };
                    b[o + 1..o + 3].copy_from_slice(&w.to_le_bytes());
                }
                6 => {
                    b[o] = 3;
                    b[o + 1] = [0, 0xcd, 0xb7, 0xb6, 0xb5, 0xe9, 0xea, 0xe2][r.c1c as usize];
                }
                7 => {
                    let w: u16 = match r.c1c {
                        1 => 0x708,
                        2 => 0x808,
                        3 => 0xf08,
                        4 => 0x1a01,
                        5 => 0x2b04,
                        6 => 0x601,
                        7 => 0x1901,
                        8 => 0x1b01,
                        _ => 0,
                    };
                    b[o] = 2;
                    b[o + 1..o + 3].copy_from_slice(&w.to_le_bytes());
                }
                8..=11 => b[o..o + 3].copy_from_slice(&[5, 2, r.c1c as u8]),
                12 => {
                    // 0x415090 for codes 500..=517
                    let u = ICON_USAGES[(r.c1c - 500) as usize];
                    b[o] = 3;
                    b[o + 1] = u as u8;
                    b[o + 2] = (u >> 8) as u8;
                }
                13 => b[o..o + 4].copy_from_slice(&[7, r.c1c as u8, r.c20 as u8, r.c24 as u8]),
                _ => unreachable!(),
            }
        }
        b[0x23E..0x240].copy_from_slice(&0x55AAu16.to_le_bytes());
        b[..len].to_vec()
    }

    #[test]
    fn default_table_is_byte_identical_to_the_original_default() {
        // The original's default configuration has no records: zeros + marker.
        let d = KeyMap::default();
        assert_eq!(d.to_bytes(Layer::Base), original_build(&[], BASE_LEN));
        assert_eq!(d.to_bytes(Layer::Fn), original_build(&[], FN_LEN));
        assert_eq!(d.to_bytes(Layer::Base).len(), 0x2B6);
        assert_eq!(d.to_bytes(Layer::Fn).len(), 0x2AC);
        let t = d.to_bytes(Layer::Base);
        assert_eq!(&t[0x23E..0x240], &[0xAA, 0x55]);
        assert_eq!(t.iter().filter(|b| **b != 0).count(), 2);
        assert!(d.is_default());
    }

    #[test]
    fn edited_tables_match_the_original_builder() {
        let idx = |n: &str| crate::keymap::find_key(n).unwrap().index;
        let recs = [
            Rec { ty: 2, index: idx("Q") as usize, c1c: 0x04, c20: 0, c24: 0 }, // Q -> A
            Rec { ty: 2, index: idx("Caps") as usize, c1c: 0xE0, c20: 0, c24: 0 }, // caps -> ctrl
            Rec { ty: 2, index: idx("W") as usize, c1c: 0x06, c20: 0xE1, c24: 0 }, // shift+C
            Rec { ty: 2, index: idx("E") as usize, c1c: 0, c20: 0, c24: 0 }, // disabled
            Rec { ty: 12, index: idx("F1") as usize, c1c: 511, c20: 0, c24: 0 }, // home
            Rec { ty: 6, index: idx("F2") as usize, c1c: 5, c20: 0, c24: 0 }, // vol+
            Rec { ty: 5, index: idx("F3") as usize, c1c: 6, c20: 0, c24: 0 }, // wheel down
            Rec { ty: 7, index: idx("F4") as usize, c1c: 5, c20: 0, c24: 0 }, // alt+tab
            Rec { ty: 13, index: idx("F5") as usize, c1c: 1, c20: 2, c24: 3 },
            Rec { ty: 3, index: idx("F6") as usize, c1c: 2, c20: 0, c24: 0 },
        ];
        let mut m = KeyMap::default();
        m.set_action(idx("Q"), KeyAction::key(0, 0x04));
        m.set_action(idx("Caps"), KeyAction::key(0, 0xE0));
        m.set_action(idx("W"), KeyAction::key(0xE1, 0x06));
        m.set_action(idx("E"), KeyAction::key(0, 0));
        m.set_action(idx("F1"), KeyAction::consumer_usage(ICON_USAGES[11]));
        m.set_action(idx("F2"), KeyAction::Consumer { subtype: 5 });
        m.set_action(idx("F3"), KeyAction::Keyboard { subtype: 6 });
        m.set_action(idx("F4"), KeyAction::Mouse { subtype: 5 });
        m.set_action(idx("F5"), KeyAction::Extended { b1: 1, b20: 2, b24: 3 });
        m.set_action(idx("F6"), KeyAction::Macro { slot: 2, b20: 0, b24: 0 });
        assert_eq!(m.to_bytes(Layer::Base), original_build(&recs, BASE_LEN));
        assert_eq!(m.to_bytes(Layer::Fn), original_build(&recs, FN_LEN));
        assert_eq!(&m.to_bytes(Layer::Base)[idx("Q") as usize * 4..][..4], &[2, 0, 4, 0]);
        assert_eq!(&m.to_bytes(Layer::Base)[idx("Caps") as usize * 4..][..4], &[2, 1, 0, 0]);
        assert_eq!(&m.to_bytes(Layer::Base)[idx("W") as usize * 4..][..4], &[2, 2, 6, 0]);
    }

    #[test]
    fn icon_entries_follow_0x415090() {
        assert_eq!(KeyAction::consumer_usage(ICON_USAGES[0]).encode().unwrap(), [3, 0x94, 1, 0]);
        // The type-6 icons equal the typed consumer entries.
        for (i, st) in (4..11).zip(1u8..) {
            assert_eq!(KeyAction::consumer_usage(ICON_USAGES[i]).encode(), KeyAction::Consumer { subtype: st }.encode());
        }
    }

    #[test]
    fn all_physical_keys_fit_the_table() {
        for k in PHYSICAL_KEYS.iter() {
            assert!((k.index as usize) < ENTRY_COUNT);
            assert!(k.index as usize * 4 + 4 <= MARKER_OFFSET);
        }
    }

    #[test]
    fn wire_sequence_of_the_default_layers() {
        let r = Request { base: KeyMap::default(), fn_layer: KeyMap::default() }.reports();
        // per layer: begin, header, ceil(0x2B6/64)=11 chunks, commit, finalize
        assert_eq!(r.len(), 2 * (1 + 1 + 11 + 1 + 1));
        assert_eq!(&r[0][..4], &[0, 4, 0x18, 0]);
        assert_eq!(&r[1][..4], &[0, 4, 0x11, 0]);
        assert_eq!(r[1][9], 9); // wire byte 9 = data byte 8
        assert_eq!(r[1].iter().skip(10).filter(|b| **b != 0).count(), 0);
        assert_eq!(&r[13][..3], &[0, 4, 0x02]);
        assert_eq!(&r[14][..3], &[0, 4, 0xF0]);
        assert_eq!(&r[16][..4], &[0, 4, 0x27, 0]);
        assert_eq!(r[16][9], 9);
        // marker lands in chunk 9 (0x23E = 9*64 + 62)
        assert_eq!(&r[2 + 8][1 + 62..1 + 64], &[0xAA, 0x55]);
        // base data is 0x2B6 = 10 full chunks + 54 bytes; the rest of the last report is zero
        assert!(r[2 + 10][1 + 54..].iter().all(|b| *b == 0));
    }

    #[test]
    fn json_round_trip_and_rejects_garbage() {
        let mut p = Profile { name: "Kế hoạch".into(), mode: 1, base: KeyMap::default(), fn_layer: KeyMap::default() };
        p.base.set(38, [2, 0, 4, 0]);
        p.fn_layer.set(2, [3, 0x23, 2, 0]);
        let s = serialize(&p);
        assert_eq!(parse(&s), Some(p));
        assert!(parse("{\"name\":\"x\",\"mode\":0,\"base\":{\"38\":\"zz\"},\"fn\":{}}").is_none());
        assert!(parse("{\"name\":\"x\",\"mode\":0,\"base\":{\"200\":\"02000400\"},\"fn\":{}}").is_none());
    }
}
