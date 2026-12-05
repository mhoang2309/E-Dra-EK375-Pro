//! Per-key colour commands of the Custom Lighting screens, described in
//! `docs/SPEC.md` section 9.
//!
//! * `0x23` custom-light colour table, builder `0x42D440` (screen 06, sent on Apply):
//!   `04 18`, `04 23` (`byte[8]` = 9 full / 3 small), table (`0x240` / `0xC0` bytes in 64-byte
//!   chunks), `04 02`, `04 F0`; then the original calls `0x42D7C0` (custom effect selector,
//!   [`custom_effect_select_reports`]). Per-report `Sleep([this+0x850])`.
//!   Full table: 4-byte records `[light_index, R, G, B]` stored at `light_index * 4` (the loop at
//!   `0x42D5D8..0x42D600` writes `+1,+2,+3` from item `+0xC..+0xE` and `+0` = the index), marker
//!   `AA 55` at `0x23E` (`mov word [ebp-0x122], 0x55AA`). Small table: one byte per key at
//!   `light_index` (`0xFF` when the colour is non-zero, `0xFD` in the map branch at `0x42D60E`),
//!   marker at `0xBE`.
//! * `0x20` per-key RGB table, builders `0x427C40` (idle tick of the Custom Light tab, i.e. live
//!   while painting) and `0x435870` (music frame): `04 20` (`byte[8]` = 8 full / 3 small),
//!   table `0x200` / `0xC0` bytes via the bulk writer `0x4570D0`, `04 02`. No `04 18`, no `04 F0`,
//!   and the constant 5 (`push 5` at `0x427CA2`, `0x427EF4`) is the `Sleep` argument of `0x456E40`,
//!   not a channel (`0x456EB5`: `push [ebp+0x14]; call Sleep`); the same MI_03 device is used.
//!   Records are written *sequentially in key-item order* (`edi += 4` per item), not at
//!   `light_index * 4`: `[light_index, R, G, B]`, black when the key is not lit.
//!
//! Variant: the original picks 9/8 when `[device+0x83E] != 0`, else 3. The field is set outside
//! the recovered code; the EK375 Pro answers the `0xF5` readback with variant 9 (SPEC 5.11), so
//! [`Variant::Full`] is used. Colour byte order `[R, G, B]` is inferred from the COLORREF-style
//! dword of `0x42D960` (SPEC 5.11).

use crate::keymap::PHYSICAL_KEYS;
use crate::protocol::{feature_reports, Command, CommandReport, FEATURE_REPORT_LEN};

/// Number of physical keys (`PHYSICAL_KEYS` order).
pub const KEY_COUNT: usize = 81;

/// One 65-byte feature report (report id 0 + 64 bytes).
pub type Report = [u8; FEATURE_REPORT_LEN];

/// Painted colour of every key in `PHYSICAL_KEYS` order; `None` = not painted (unlit).
pub type KeyColors = [Option<[u8; 3]>; KEY_COUNT];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    /// `[device+0x83E] != 0`: 4-byte records (`0x240` / `0x200` byte tables).
    Full,
    /// `[device+0x83E] == 0`: one byte per key (`0xC0` byte tables).
    Small,
}

/// Which table a request writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `0x23` (screen 06).
    CustomTable,
    /// `0x20` (screen 07).
    PerKey,
}

/// Why the UI submitted the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// "Ứng dụng" button.
    Apply,
    /// "Đặt lại" button (the colours are already cleared).
    Reset,
    /// Colours changed while painting (the original's idle upload of the Custom Light tab).
    Live,
}

/// Delay after each report, `Sleep(n)` in `0x456E40` (its 5th argument, `[ebp+0x14]`, goes to
/// `Sleep` at `0x456EB5`). The "5" the `0x20` builders push is this delay, NOT a channel: all
/// commands use the same device object (`[this+0x814]`, MI_03 feature channel).
pub const REALTIME_DELAY_MS: u8 = 5;
/// `[this+0x850]`: ~10 ms measured on the original (hid.dll proxy capture), see SPEC 2.2a.
pub const CONFIG_DELAY_MS: u8 = 10;
/// `Sleep(2)` after each chunk in the bulk writer `0x4570D0` (`0x20` tables).
pub const BULK_DELAY_MS: u8 = 2;

/// What the UI hands to the device hook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub kind: Kind,
    pub action: Action,
    pub colors: KeyColors,
}

impl Request {
    pub fn sequence(&self) -> Sequence {
        match self.kind {
            Kind::CustomTable => custom_light_sequence(&self.colors, Variant::Full),
            Kind::PerKey => per_key_sequence(&self.colors, Variant::Full),
        }
    }
}

/// Reports to send in order.
///
/// Commands (`04 ..`) are verified writes (`0x456E40(.., verify=1)`: Sleep, SET, Sleep, GET).
/// The table chunks (`data`) go out like the original's bulk writers, without a GET:
/// `0x23` through the `len > 0x41` branch of `0x456E40` (SET, `Sleep([this+0x850])`), `0x20`
/// through `0x4570D0` (SET, `Sleep(2)`, whole table within 100 ms).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sequence {
    /// `Sleep` around each verified command (`0x456E40`'s 5th argument, ms).
    pub command_delay_ms: u8,
    /// Sleep after each unverified table chunk (ms).
    pub data_delay_ms: u8,
    /// Indices into `reports` of the table chunks.
    pub data: std::ops::Range<usize>,
    pub reports: Vec<Report>,
    /// Effect sequence sent afterwards (`0x42D440` ends with `call 0x42D7C0`, the mode `0x80`
    /// custom effect selector); empty for `0x20`.
    pub then: Vec<Report>,
}

fn cmd(command: Command, byte8: Option<u8>) -> Report {
    let mut args = [0u8; 62];
    if let Some(v) = byte8 {
        args[6] = v; // data byte 8
    }
    CommandReport::new(command, &args).expect("fixed size").wire()
}

/// `0x23` table (`0x240` full / `0xC0` small bytes).
pub fn custom_light_table(colors: &KeyColors, variant: Variant) -> Vec<u8> {
    match variant {
        Variant::Full => {
            let mut t = vec![0u8; 0x240];
            for (key, c) in PHYSICAL_KEYS.iter().zip(colors.iter()) {
                if let Some([r, g, b]) = c {
                    let i = key.index as usize * 4;
                    t[i..i + 4].copy_from_slice(&[key.index, *r, *g, *b]);
                }
            }
            t[0x23E] = 0xAA;
            t[0x23F] = 0x55;
            t
        }
        Variant::Small => {
            let mut t = vec![0u8; 0xC0];
            for (key, c) in PHYSICAL_KEYS.iter().zip(colors.iter()) {
                if let Some(c) = c {
                    if c != &[0, 0, 0] {
                        t[key.index as usize] = 0xFF;
                    }
                }
            }
            t[0xBE] = 0xAA;
            t[0xBF] = 0x55;
            t
        }
    }
}

/// `0x20` table (`0x200` full / `0xC0` small bytes), records in key order.
pub fn per_key_table(colors: &KeyColors, variant: Variant) -> Vec<u8> {
    match variant {
        Variant::Full => {
            let mut t = vec![0u8; 0x200];
            for (n, (key, c)) in PHYSICAL_KEYS.iter().zip(colors.iter()).enumerate() {
                let [r, g, b] = c.unwrap_or([0, 0, 0]);
                t[n * 4..n * 4 + 4].copy_from_slice(&[key.index, r, g, b]);
            }
            t
        }
        Variant::Small => {
            // Unlit: the index byte stays; lit: the item's `+0x3C` level (unrecovered, 0xFF).
            let mut t = vec![0u8; 0xC0];
            for (n, (key, c)) in PHYSICAL_KEYS.iter().zip(colors.iter()).enumerate() {
                t[n] = if c.is_some() { 0xFF } else { key.index };
            }
            t
        }
    }
}

/// `0x42D440`: `04 18`, `04 23`, table, `04 02`, `04 F0`.
pub fn custom_light_sequence(colors: &KeyColors, variant: Variant) -> Sequence {
    let mut reports = vec![cmd(Command::Begin, None)];
    reports.push(cmd(
        Command::CustomLightTable,
        Some(if variant == Variant::Full { 9 } else { 3 }),
    ));
    reports.extend(feature_reports(&custom_light_table(colors, variant)));
    let data = 2..reports.len();
    reports.push(cmd(Command::Commit, None));
    reports.push(cmd(Command::Finalize, None));
    let then = custom_effect_select_reports(CustomEffectRow::default_row());
    Sequence { command_delay_ms: CONFIG_DELAY_MS, data_delay_ms: CONFIG_DELAY_MS, data, reports, then }
}

/// `0x427C40`: `04 20`, table (64-byte chunks), `04 02`.
pub fn per_key_sequence(colors: &KeyColors, variant: Variant) -> Sequence {
    let mut reports = vec![cmd(
        Command::PerKeyRgb,
        Some(if variant == Variant::Full { 8 } else { 3 }),
    )];
    reports.extend(feature_reports(&per_key_table(colors, variant)));
    let data = 1..reports.len();
    reports.push(cmd(Command::Commit, None));
    Sequence { command_delay_ms: REALTIME_DELAY_MS, data_delay_ms: BULK_DELAY_MS, data, reports, then: Vec::new() }
}

/// The row `0x42D7C0` reads from `t_light_data` (mode `0x14`, selection = its argument). The
/// UI mode list / speed / random controls of screen 07 are not mapped to these bytes (not
/// determinable from the binary); the `0x23` sequence sends the profile default row
/// ([`CustomEffectRow::default_row`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CustomEffectRow {
    /// Record byte 8 (`[ebp-0x5f]`).
    pub b8: u8,
    /// Record bytes 1..=3 (`[ebp-0x5e..-0x5c]`).
    pub p123: [u8; 3],
    /// Record byte 11 (`[ebp-0x5b]`).
    pub b11: u8,
}

impl CustomEffectRow {
    /// Default row of mode `0x14` from the profile initialiser: colortype 0, red, direction 0
    /// (same as `lighting::CustomEffectSelector::default`).
    pub fn default_row() -> Self {
        Self { b8: 0, p123: [0xFF, 0, 0], b11: 0 }
    }
}

/// `0x42D7C0`: `04 18`, `04 13` (`byte[8]=1`), 64-byte record (`byte0=0x80`, `byte[9..=10]=5,5`,
/// `AA 55` at 14), `04 02`, `04 F0`.
pub fn custom_effect_select_reports(row: CustomEffectRow) -> Vec<Report> {
    let mut rec = [0u8; 64];
    rec[0] = 0x80;
    rec[1..4].copy_from_slice(&row.p123);
    rec[8] = row.b8;
    rec[9] = 5;
    rec[10] = 5;
    rec[11] = row.b11;
    rec[14] = 0xAA;
    rec[15] = 0x55;
    let mut reports = vec![cmd(Command::Begin, None), cmd(Command::LightingEffect, Some(1))];
    reports.extend(feature_reports(&rec));
    reports.push(cmd(Command::Commit, None));
    reports.push(cmd(Command::Finalize, None));
    reports
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> KeyColors {
        let mut c: KeyColors = [None; KEY_COUNT];
        c[0] = Some([1, 2, 3]); // esc, index 1
        c[28] = Some([0xFF, 0, 0x10]); // W, index 39
        c
    }

    #[test]
    fn header_bytes() {
        let h = cmd(Command::CustomLightTable, Some(9));
        assert_eq!(h[0], 0);
        assert_eq!(&h[1..4], &[0x04, 0x23, 0x00]);
        assert_eq!(h[9], 9);
        assert!(h[10..].iter().all(|b| *b == 0));
        assert_eq!(cmd(Command::Finalize, None)[2], 0xF0);
    }

    #[test]
    fn custom_table_layout() {
        let t = custom_light_table(&sample(), Variant::Full);
        assert_eq!(t.len(), 0x240);
        assert_eq!(&t[4..8], &[1, 1, 2, 3]);
        assert_eq!(&t[39 * 4..39 * 4 + 4], &[39, 0xFF, 0, 0x10]);
        assert_eq!(&t[0x23E..], &[0xAA, 0x55]);
        assert_eq!(t.iter().filter(|b| **b != 0).count(), 9); // 4 + 3 record bytes + 2 marker bytes
    }

    #[test]
    fn custom_sequence_order() {
        let s = custom_light_sequence(&sample(), Variant::Full);
        assert_eq!(s.data_delay_ms, CONFIG_DELAY_MS);
        assert_eq!(s.command_delay_ms, CONFIG_DELAY_MS);
        assert_eq!(s.data, 2..11);
        assert_eq!(s.then[2][1], 0x80, "custom effect selector follows");
        // begin, header, 9 data chunks, commit, finalize
        assert_eq!(s.reports.len(), 1 + 1 + 9 + 1 + 1);
        assert_eq!(s.reports[0][2], 0x18);
        assert_eq!(s.reports[1][2], 0x23);
        assert_eq!(s.reports[1][9], 9);
        // report 2 is the first data chunk: bytes 4..8 of the table are esc's record
        assert_eq!(&s.reports[2][1 + 4..1 + 8], &[1, 1, 2, 3]);
        // marker: last chunk, table offset 0x23E = chunk offset 62
        let last = &s.reports[10];
        assert_eq!(&last[1 + 62..1 + 64], &[0xAA, 0x55]);
        assert_eq!(s.reports[11][2], 0x02);
        assert_eq!(s.reports[12][2], 0xF0);
    }

    #[test]
    fn small_variant_sizes() {
        let t = custom_light_table(&sample(), Variant::Small);
        assert_eq!((t.len(), t[1], t[39], t[0xBE], t[0xBF]), (0xC0, 0xFF, 0xFF, 0xAA, 0x55));
        let s = custom_light_sequence(&sample(), Variant::Small);
        assert_eq!(s.reports[1][9], 3);
        assert_eq!(s.reports.len(), 1 + 1 + 3 + 1 + 1);
        assert_eq!(per_key_table(&sample(), Variant::Small).len(), 0xC0);
    }

    #[test]
    fn per_key_table_is_sequential() {
        let t = per_key_table(&sample(), Variant::Full);
        assert_eq!(t.len(), 0x200);
        assert_eq!(&t[0..4], &[1, 1, 2, 3]);
        assert_eq!(&t[4..8], &[2, 0, 0, 0]); // F1 unlit: index only
        assert_eq!(&t[28 * 4..28 * 4 + 4], &[39, 0xFF, 0, 0x10]);
        assert_eq!(&t[80 * 4..80 * 4 + 4], &[121, 0, 0, 0]);
        assert!(t[81 * 4..].iter().all(|b| *b == 0));
    }

    #[test]
    fn per_key_sequence_order() {
        let s = per_key_sequence(&sample(), Variant::Full);
        assert_eq!(s.data_delay_ms, BULK_DELAY_MS);
        assert_eq!(s.command_delay_ms, REALTIME_DELAY_MS, "0x20 builders push Sleep(5)");
        assert_eq!(s.data, 1..9);
        assert!(s.then.is_empty());
        assert_eq!(s.reports.len(), 1 + 8 + 1); // header, 8 chunks, commit; no 0x18/0xF0
        assert_eq!(&s.reports[0][1..4], &[0x04, 0x20, 0x00]);
        assert_eq!(s.reports[0][9], 8);
        assert_eq!(s.reports[9][2], 0x02);
    }

    #[test]
    fn effect_select_record() {
        let r = custom_effect_select_reports(CustomEffectRow { b8: 7, p123: [1, 2, 3], b11: 9 });
        assert_eq!(r.len(), 1 + 1 + 1 + 1 + 1);
        assert_eq!(r[1][9], 1);
        let d = &r[2][1..];
        assert_eq!(&d[..4], &[0x80, 1, 2, 3]);
        assert_eq!((d[8], d[9], d[10], d[11]), (7, 5, 5, 9));
        assert_eq!(&d[14..16], &[0xAA, 0x55]);
    }

    #[test]
    fn dry_run_print() {
        for (name, s) in [
            ("0x23", custom_light_sequence(&sample(), Variant::Full)),
            ("0x20", per_key_sequence(&sample(), Variant::Full)),
        ] {
            eprintln!("{name} delay {} ms, {} reports", s.data_delay_ms, s.reports.len());
            for r in s.reports.iter().take(3) {
                eprintln!("  {}", r.iter().take(24).map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" "));
            }
        }
    }
}
