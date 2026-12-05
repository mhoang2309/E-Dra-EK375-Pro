//! Physical key table (from the vendor `KeyboardLayout.xml`) and the 4-byte
//! key-action entry encoding (`docs/SPEC.md` section 6).
//!
//! Only entry formats that the spec states are modelled as typed variants.
//! Keyboard, consumer and mouse/system entries are matched against the exact
//! table entries from the spec. Anything else, including record types the
//! spec leaves unconfirmed (1, 2, 4, 12) and unknown first bytes, decodes to
//! `KeyAction::Raw` and re-encodes to the same four bytes.

use std::fmt;

/// One physical key from the keyboard layout file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhysicalKey {
    /// Label as written in the layout file. Arrow keys are ASCII-normalised
    /// (the file stores them as mojibake of `←↓↑→`).
    pub name: &'static str,
    /// HID keyboard usage code (`code=` in the layout file).
    pub hid_code: u8,
    /// `key_index` from the layout file. It equals `light_index` on every row.
    pub index: u8,
    /// `[x, y, w, h]` in the 800x300 keyboard map coordinates.
    pub rect: [u16; 4],
}

const fn key(name: &'static str, hid_code: u8, index: u8, rect: [u16; 4]) -> PhysicalKey {
    PhysicalKey {
        name,
        hid_code,
        index,
        rect,
    }
}

/// All 81 keys of `KeyboardLayout.xml`, in file order.
pub static PHYSICAL_KEYS: [PhysicalKey; 81] = [
    key("esc", 0x29, 1, [75, 25, 28, 30]),
    key("F1", 0x3a, 2, [130, 25, 28, 30]),
    key("F2", 0x3b, 3, [170, 25, 28, 30]),
    key("F3", 0x3c, 4, [210, 25, 28, 30]),
    key("F4", 0x3d, 5, [250, 25, 28, 30]),
    key("F5", 0x3e, 6, [305, 25, 28, 30]),
    key("F6", 0x3f, 7, [346, 25, 28, 30]),
    key("F7", 0x40, 8, [387, 25, 28, 30]),
    key("F8", 0x41, 9, [427, 25, 28, 30]),
    key("F9", 0x42, 10, [482, 25, 28, 30]),
    key("F10", 0x43, 11, [522, 25, 28, 30]),
    key("F11", 0x44, 12, [563, 25, 28, 30]),
    key("F12", 0x45, 13, [603, 25, 28, 30]),
    key("~", 0x35, 19, [75, 76, 28, 30]),
    key("1", 0x1e, 20, [115, 76, 28, 30]),
    key("2", 0x1f, 21, [155, 76, 28, 30]),
    key("3", 0x20, 22, [195, 76, 28, 30]),
    key("4", 0x21, 23, [235, 76, 28, 30]),
    key("5", 0x22, 24, [275, 76, 28, 30]),
    key("6", 0x23, 25, [316, 76, 28, 30]),
    key("7", 0x24, 26, [356, 76, 28, 30]),
    key("8", 0x25, 27, [396, 76, 28, 30]),
    key("9", 0x26, 28, [437, 76, 28, 30]),
    key("0", 0x27, 29, [478, 76, 28, 30]),
    key("-", 0x2d, 30, [518, 76, 28, 30]),
    key("=", 0x2e, 31, [558, 76, 28, 30]),
    key("tab", 0x2b, 37, [75, 116, 48, 30]),
    key("Q", 0x14, 38, [135, 116, 28, 30]),
    key("W", 0x1a, 39, [175, 116, 28, 30]),
    key("E", 0x08, 40, [215, 116, 28, 30]),
    key("R", 0x15, 41, [256, 116, 28, 30]),
    key("T", 0x17, 42, [296, 116, 28, 30]),
    key("Y", 0x1c, 43, [336, 116, 28, 30]),
    key("U", 0x18, 44, [377, 116, 28, 30]),
    key("I", 0x0c, 45, [417, 116, 28, 30]),
    key("O", 0x12, 46, [457, 116, 28, 30]),
    key("P", 0x13, 47, [497, 116, 28, 30]),
    key("[", 0x2f, 48, [537, 116, 28, 30]),
    key("]", 0x30, 49, [578, 116, 28, 30]),
    key("Caps", 0x39, 55, [75, 156, 57, 30]),
    key("A", 0x04, 56, [145, 156, 28, 30]),
    key("S", 0x16, 57, [185, 156, 28, 30]),
    key("D", 0x07, 58, [225, 156, 28, 30]),
    key("F", 0x09, 59, [266, 156, 28, 30]),
    key("G", 0x0a, 60, [306, 156, 28, 30]),
    key("H", 0x0b, 61, [346, 156, 28, 30]),
    key("J", 0x0d, 62, [386, 156, 28, 30]),
    key("K", 0x0e, 63, [426, 156, 28, 30]),
    key("L", 0x0f, 64, [467, 156, 28, 30]),
    key(";:", 0x33, 65, [507, 156, 28, 30]),
    key("'\"", 0x34, 66, [547, 156, 28, 30]),
    key("\\|", 0x31, 67, [618, 116, 48, 30]),
    key("shift", 0xe1, 73, [75, 196, 79, 30]),
    key("Z", 0x1d, 74, [166, 196, 28, 30]),
    key("X", 0x1b, 75, [206, 196, 28, 30]),
    key("C", 0x06, 76, [246, 196, 28, 30]),
    key("V", 0x19, 77, [286, 196, 28, 30]),
    key("B", 0x05, 78, [327, 196, 28, 30]),
    key("N", 0x11, 79, [367, 196, 28, 30]),
    key("M", 0x10, 80, [407, 196, 28, 30]),
    key("<", 0x36, 81, [447, 196, 28, 30]),
    key(">", 0x37, 82, [487, 196, 28, 30]),
    key("?", 0x38, 83, [528, 196, 28, 30]),
    key("shift", 0xe5, 84, [568, 196, 58, 30]),
    key("enter", 0x28, 85, [587, 156, 79, 30]),
    key("control", 0xe0, 91, [75, 236, 38, 30]),
    key("win", 0xe3, 92, [126, 236, 38, 30]),
    key("alt", 0xe2, 93, [177, 236, 38, 30]),
    key("space", 0x2c, 94, [228, 236, 238, 30]),
    key("alt", 0xe6, 95, [479, 236, 28, 30]),
    key("fn", 0xaf, 96, [519, 236, 28, 30]),
    key("control", 0xe4, 98, [559, 236, 28, 30]),
    key("left", 0x50, 99, [607, 246, 28, 30]),
    key("down", 0x51, 100, [647, 246, 28, 30]),
    key("up", 0x52, 101, [647, 205, 28, 30]),
    key("right", 0x4f, 102, [687, 246, 28, 30]),
    key("backspace", 0x2a, 103, [599, 76, 67, 30]),
    key("insert", 0x49, 116, [698, 76, 28, 30]),
    key("page up", 0x4b, 118, [698, 156, 28, 30]),
    key("del", 0x4c, 119, [698, 116, 28, 30]),
    key("page down", 0x4e, 121, [698, 196, 28, 30]),
];

/// Looks up a key by its layout-file name (e.g. `"esc"`, `"F1"`, `"Q"`).
/// Names such as `"shift"`, `"control"` and `"alt"` occur twice; this returns
/// the first match in file order.
pub fn find_key(name: &str) -> Option<&'static PhysicalKey> {
    PHYSICAL_KEYS.iter().find(|k| k.name == name)
}

// Entry tables copied from SPEC section 6. Each row is (subtype, entry bytes).

/// Type 5 (keyboard): entry `01 lo hi 00`, subtypes 1..=8.
const KEYBOARD_ENTRIES: [(u8, [u8; 4]); 8] = [
    (1, [0x01, 0x01, 0x01, 0x00]),
    (2, [0x01, 0x01, 0x04, 0x00]),
    (3, [0x01, 0x01, 0x02, 0x00]),
    (4, [0x01, 0x01, 0x03, 0x00]),
    (5, [0x01, 0x03, 0x01, 0x00]),
    (6, [0x01, 0x03, 0xFF, 0x00]),
    (7, [0x01, 0x01, 0x08, 0x00]),
    (8, [0x01, 0x01, 0x10, 0x00]),
];

/// Type 6 (consumer): entry `03 code 00 00`, subtypes 1..=7.
const CONSUMER_ENTRIES: [(u8, [u8; 4]); 7] = [
    (1, [0x03, 0xCD, 0x00, 0x00]),
    (2, [0x03, 0xB7, 0x00, 0x00]),
    (3, [0x03, 0xB6, 0x00, 0x00]),
    (4, [0x03, 0xB5, 0x00, 0x00]),
    (5, [0x03, 0xE9, 0x00, 0x00]),
    (6, [0x03, 0xEA, 0x00, 0x00]),
    (7, [0x03, 0xE2, 0x00, 0x00]),
];

/// Type 7 (mouse/system): entry `02 lo hi 00`, subtypes 1..=8, plus 0xA and 0xB.
const MOUSE_ENTRIES: [(u8, [u8; 4]); 10] = [
    (0x1, [0x02, 0x08, 0x07, 0x00]),
    (0x2, [0x02, 0x08, 0x08, 0x00]),
    (0x3, [0x02, 0x08, 0x0F, 0x00]),
    (0x4, [0x02, 0x01, 0x1A, 0x00]),
    (0x5, [0x02, 0x04, 0x2B, 0x00]),
    (0x6, [0x02, 0x01, 0x06, 0x00]),
    (0x7, [0x02, 0x01, 0x19, 0x00]),
    (0x8, [0x02, 0x01, 0x1B, 0x00]),
    (0xA, [0x02, 0x02, 0x00, 0x00]),
    (0xB, [0x02, 0x01, 0x00, 0x00]),
];

fn subtype_for(table: &[(u8, [u8; 4])], entry: [u8; 4]) -> Option<u8> {
    table
        .iter()
        .find(|(_, e)| *e == entry)
        .map(|(subtype, _)| *subtype)
}

fn entry_for(
    table: &[(u8, [u8; 4])],
    kind: &'static str,
    subtype: u8,
) -> Result<[u8; 4], KeymapError> {
    table
        .iter()
        .find(|(s, _)| *s == subtype)
        .map(|(_, e)| *e)
        .ok_or(KeymapError::UnknownSubtype { kind, subtype })
}

/// A decoded key-action entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    /// Type 5 keyboard key. `subtype` is 1..=8 (SPEC section 6 table).
    Keyboard { subtype: u8 },
    /// Type 6 consumer/system key. `subtype` is 1..=7.
    Consumer { subtype: u8 },
    /// Type 7 mouse/system action. `subtype` is 1..=8, 0xA or 0xB.
    Mouse { subtype: u8 },
    /// Type 8..11 hotkey/compound action, entry `05 02 subtype 00`.
    Hotkey { subtype: u8 },
    /// Type 3 macro slot, entry `06 slot b20 b24`.
    Macro { slot: u8, b20: u8, b24: u8 },
    /// Type 13 extended action, entry `07 b1 b20 b24`.
    Extended { b1: u8, b20: u8, b24: u8 },
    /// Any entry not matched above, kept byte-for-byte.
    Raw([u8; 4]),
}

/// Error returned by [`KeyAction::encode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeymapError {
    /// The subtype is not in the spec's table for that action kind.
    UnknownSubtype { kind: &'static str, subtype: u8 },
}

impl fmt::Display for KeymapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeymapError::UnknownSubtype { kind, subtype } => {
                write!(f, "no {kind} entry for subtype 0x{subtype:02X}")
            }
        }
    }
}

impl std::error::Error for KeymapError {}

impl KeyAction {
    /// Normal key (record type 2, `0x416A8E`): `[02, conv(modifier), conv(code), 00]` where
    /// `conv` is `0x459EC0` (HID `E0..=E7` -> bit mask `1 << (x - E0)`, 0 -> 0, else unchanged).
    /// `modifier` is a HID modifier usage (`E0..=E7`) or 0. A modifier key alone (`code` in
    /// `E0..=E7`, no modifier) is `[02, mask, 00, 00]`; `code` 0 is `[02, 0, 0, 0]` (disabled).
    pub fn key(modifier: u8, code: u8) -> KeyAction {
        fn conv(x: u8) -> u8 {
            if (0xE0..=0xE7).contains(&x) {
                1 << (x - 0xE0)
            } else {
                x
            }
        }
        if modifier == 0 && (0xE0..=0xE7).contains(&code) {
            return KeyAction::Raw([0x02, conv(code), 0, 0]);
        }
        KeyAction::Raw([0x02, conv(modifier), conv(code), 0])
    }

    /// Consumer usage (record type 12, `0x415090`): `[03, usage lo, usage hi, 00]`.
    pub fn consumer_usage(usage: u16) -> KeyAction {
        let [lo, hi] = usage.to_le_bytes();
        KeyAction::Raw([0x03, lo, hi, 0])
    }

    /// Macro playback (record type 3, `0x416B46..0x416BF4`): `[06, slot, mode, count]` with `mode`
    /// 0 play once / 1 play `count` times (1..=255) / 2 until the key is pressed again
    /// (`0x4119F6`, SPEC 5.15). `count` is 0 unless mode 1.
    pub fn macro_play(slot: u8, mode: u8, count: u8) -> KeyAction {
        let count = if mode == 1 { count.max(1) } else { 0 };
        KeyAction::Macro { slot, b20: mode, b24: count }
    }

    /// `(slot, mode, count)` of a macro entry.
    pub fn as_macro(entry: [u8; 4]) -> Option<(u8, u8, u8)> {
        match KeyAction::decode(entry) {
            KeyAction::Macro { slot, b20, b24 } => Some((slot, b20, b24)),
            _ => None,
        }
    }

    /// Encodes the action as a 4-byte entry.
    ///
    /// Fails only when a keyboard, consumer or mouse subtype is not in the
    /// spec table. `Raw` always encodes to its own bytes.
    pub fn encode(&self) -> Result<[u8; 4], KeymapError> {
        Ok(match *self {
            KeyAction::Keyboard { subtype } => entry_for(&KEYBOARD_ENTRIES, "keyboard", subtype)?,
            KeyAction::Consumer { subtype } => entry_for(&CONSUMER_ENTRIES, "consumer", subtype)?,
            KeyAction::Mouse { subtype } => entry_for(&MOUSE_ENTRIES, "mouse", subtype)?,
            KeyAction::Hotkey { subtype } => [0x05, 0x02, subtype, 0x00],
            KeyAction::Macro { slot, b20, b24 } => [0x06, slot, b20, b24],
            KeyAction::Extended { b1, b20, b24 } => [0x07, b1, b20, b24],
            KeyAction::Raw(bytes) => bytes,
        })
    }

    /// Decodes a 4-byte entry. Never fails: unmatched entries become `Raw`.
    ///
    /// Decoding then encoding gives the original bytes for every entry.
    pub fn decode(entry: [u8; 4]) -> KeyAction {
        let [kind, lo, hi, extra] = entry;
        let raw = KeyAction::Raw(entry);
        match kind {
            0x01 => subtype_for(&KEYBOARD_ENTRIES, entry)
                .map_or(raw, |subtype| KeyAction::Keyboard { subtype }),
            0x02 => subtype_for(&MOUSE_ENTRIES, entry)
                .map_or(raw, |subtype| KeyAction::Mouse { subtype }),
            0x03 => subtype_for(&CONSUMER_ENTRIES, entry)
                .map_or(raw, |subtype| KeyAction::Consumer { subtype }),
            0x05 if lo == 0x02 && extra == 0x00 => KeyAction::Hotkey { subtype: hi },
            0x06 => KeyAction::Macro {
                slot: lo,
                b20: hi,
                b24: extra,
            },
            0x07 => KeyAction::Extended {
                b1: lo,
                b20: hi,
                b24: extra,
            },
            _ => raw,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_round_trip(action: KeyAction, entry: [u8; 4]) {
        assert_eq!(action.encode(), Ok(entry), "encode {action:?}");
        assert_eq!(KeyAction::decode(entry), action, "decode {entry:02X?}");
        assert_eq!(KeyAction::decode(action.encode().unwrap()), action);
    }

    #[test]
    fn keymap_table_has_81_unique_keys() {
        assert_eq!(PHYSICAL_KEYS.len(), 81);
        let mut indices: Vec<u8> = PHYSICAL_KEYS.iter().map(|k| k.index).collect();
        indices.sort_unstable();
        indices.dedup();
        assert_eq!(indices.len(), 81, "key_index values must be unique");

        let mut codes: Vec<u8> = PHYSICAL_KEYS.iter().map(|k| k.hid_code).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), 81, "HID codes must be unique");
    }

    #[test]
    fn keymap_rects_fit_800x300_map() {
        for k in PHYSICAL_KEYS.iter() {
            let [x, y, w, h] = k.rect;
            assert!(x + w <= 800 && y + h <= 300, "{} out of bounds", k.name);
        }
    }

    #[test]
    fn keymap_find_key_by_name() {
        assert_eq!(find_key("esc").unwrap().hid_code, 0x29);
        assert_eq!(find_key("Q").unwrap().index, 38);
        assert!(find_key("no-such-key").is_none());
    }

    #[test]
    fn keymap_keyboard_spec_examples_round_trip() {
        let spec: [(u8, [u8; 4]); 8] = [
            (1, [0x01, 0x01, 0x01, 0x00]),
            (2, [0x01, 0x01, 0x04, 0x00]),
            (3, [0x01, 0x01, 0x02, 0x00]),
            (4, [0x01, 0x01, 0x03, 0x00]),
            (5, [0x01, 0x03, 0x01, 0x00]),
            (6, [0x01, 0x03, 0xFF, 0x00]),
            (7, [0x01, 0x01, 0x08, 0x00]),
            (8, [0x01, 0x01, 0x10, 0x00]),
        ];
        for (subtype, entry) in spec {
            assert_round_trip(KeyAction::Keyboard { subtype }, entry);
        }
    }

    #[test]
    fn keymap_consumer_spec_examples_round_trip() {
        let spec: [(u8, [u8; 4]); 7] = [
            (1, [0x03, 0xCD, 0x00, 0x00]),
            (2, [0x03, 0xB7, 0x00, 0x00]),
            (3, [0x03, 0xB6, 0x00, 0x00]),
            (4, [0x03, 0xB5, 0x00, 0x00]),
            (5, [0x03, 0xE9, 0x00, 0x00]),
            (6, [0x03, 0xEA, 0x00, 0x00]),
            (7, [0x03, 0xE2, 0x00, 0x00]),
        ];
        for (subtype, entry) in spec {
            assert_round_trip(KeyAction::Consumer { subtype }, entry);
        }
    }

    #[test]
    fn keymap_mouse_spec_examples_round_trip() {
        let spec: [(u8, [u8; 4]); 10] = [
            (1, [0x02, 0x08, 0x07, 0x00]),
            (2, [0x02, 0x08, 0x08, 0x00]),
            (3, [0x02, 0x08, 0x0F, 0x00]),
            (4, [0x02, 0x01, 0x1A, 0x00]),
            (5, [0x02, 0x04, 0x2B, 0x00]),
            (6, [0x02, 0x01, 0x06, 0x00]),
            (7, [0x02, 0x01, 0x19, 0x00]),
            (8, [0x02, 0x01, 0x1B, 0x00]),
            (0xA, [0x02, 0x02, 0x00, 0x00]),
            (0xB, [0x02, 0x01, 0x00, 0x00]),
        ];
        for (subtype, entry) in spec {
            assert_round_trip(KeyAction::Mouse { subtype }, entry);
        }
    }

    #[test]
    fn keymap_spec_words_match_entry_bytes() {
        // SPEC words are little-endian (lo, hi) in entry bytes 1..=2.
        let words: [(u16, u8); 8] = [
            (0x0101, 1),
            (0x0401, 2),
            (0x0201, 3),
            (0x0301, 4),
            (0x0103, 5),
            (0xFF03, 6),
            (0x0801, 7),
            (0x1001, 8),
        ];
        for (word, subtype) in words {
            let [lo, hi] = word.to_le_bytes();
            assert_eq!(
                KeyAction::Keyboard { subtype }.encode().unwrap(),
                [0x01, lo, hi, 0x00]
            );
        }
    }

    #[test]
    fn macro_play_entries() {
        assert_eq!(KeyAction::macro_play(3, 0, 9).encode().unwrap(), [6, 3, 0, 0]);
        assert_eq!(KeyAction::macro_play(3, 1, 0).encode().unwrap(), [6, 3, 1, 1]);
        assert_eq!(KeyAction::macro_play(0, 1, 255).encode().unwrap(), [6, 0, 1, 255]);
        assert_eq!(KeyAction::macro_play(5, 2, 7).encode().unwrap(), [6, 5, 2, 0]);
        assert_eq!(KeyAction::as_macro([6, 5, 2, 0]), Some((5, 2, 0)));
        assert_eq!(KeyAction::as_macro([2, 0, 4, 0]), None);
    }

    #[test]
    fn keymap_hotkey_macro_extended_round_trip() {
        assert_round_trip(KeyAction::Hotkey { subtype: 9 }, [0x05, 0x02, 0x09, 0x00]);
        assert_round_trip(
            KeyAction::Macro {
                slot: 4,
                b20: 0x11,
                b24: 0x22,
            },
            [0x06, 0x04, 0x11, 0x22],
        );
        assert_round_trip(
            KeyAction::Extended {
                b1: 1,
                b20: 2,
                b24: 3,
            },
            [0x07, 0x01, 0x02, 0x03],
        );
    }

    #[test]
    fn keymap_unknown_entries_round_trip_as_raw() {
        // Unknown first byte.
        let unknown = [0x09, 0x01, 0x02, 0x03];
        assert_eq!(KeyAction::decode(unknown), KeyAction::Raw(unknown));
        assert_eq!(KeyAction::Raw(unknown).encode(), Ok(unknown));

        // Type 1 and type 2 entries are not confirmed by the spec.
        for entry in [[0x05, 0x03, 0x00, 0x00], [0x02, 0x46, 0x01, 0x00]] {
            assert_eq!(KeyAction::decode(entry), KeyAction::Raw(entry));
            assert_eq!(KeyAction::Raw(entry).encode(), Ok(entry));
        }

        // Keyboard-looking entry that is not in the table stays Raw.
        let off_table = [0x01, 0x02, 0x02, 0x00];
        assert_eq!(KeyAction::decode(off_table), KeyAction::Raw(off_table));
    }

    #[test]
    fn keymap_encode_rejects_unknown_subtype() {
        assert_eq!(
            KeyAction::Keyboard { subtype: 9 }.encode(),
            Err(KeymapError::UnknownSubtype {
                kind: "keyboard",
                subtype: 9
            })
        );
        assert!(KeyAction::Consumer { subtype: 0 }.encode().is_err());
        assert!(KeyAction::Mouse { subtype: 0xC }.encode().is_err());
    }
}
