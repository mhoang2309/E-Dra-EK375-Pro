//! Lighting effect configuration, command `0x13` (screen 04 "Light Effect").
//!
//! Follows `docs/SPEC.md`; it replaces the (wrong)
//! `protocol::LightingEffect`, which wrote seven parameters contiguously at `data[1..8]`.
//!
//! # Wire sequence (builder `0x42D290`, task code 5 of the worker queue)
//!
//! ```text
//! 04 18 ...                 begin
//! 04 13 00 00 00 00 00 00 01 ...   header, byte[8] = 1
//! <64-byte effect record>   (sent with verify = 0, all other reports with verify = 1)
//! 04 02 ...                 commit
//! 04 F0 ...                 finalize
//! ```
//!
//! # Effect record (offsets from the stack buffer `ebp-0x54` of `0x42D290`)
//!
//! | Offset | Source (`t_light_data` column) | Meaning |
//! |---|---|---|
//! | 0 | `[this+0x828]` | mode id (list item data, see [`Effect::mode_id`]) |
//! | 1, 2, 3 | `byte2`, `byte3`, `byte4` (`0x42DBB0` writes the colour) | R, G, B |
//! | 8 | `colortype` (`0x42E0D0`: `ebx == 1`) | 1 = random colour switch on |
//! | 9 | `byte6` (slider `+0x42418`, max 5, default 5) | brightness 0..=5 |
//! | 10 | `byte7` (slider `+0x42420`, max 5, default 3) | speed 0..=5 |
//! | 11 | `byte5` (`0x42EA42`) | direction: 0 right, 1 left, 2 up, 3 down |
//! | 14..16 | constant | `0xAA 0x55` (`0x55AA` little endian) |
//!
//! Everything else is zero. The custom-effect selector `0x42D7C0` (sent after the `0x23`
//! colour table) uses the same sequence with mode `0x80`, `data[9] = data[10] = 5` and the
//! row of mode `0x14` (see [`CustomEffectSelector`]).
//!
//! # Sleep time
//!
//! The "sleep time" radio group is *not* part of `0x13`. Its handler (`0x42EC40`, radio ids
//! `0x7A..=0x7D`) stores the index 0..=3 as the profile setting `sleep_light` and enqueues task
//! code 7 (`0x17` system settings), where it ends up as record byte 6
//! (`protocol::SystemSettings::sleep_light`). See [`SleepTime`].

use crate::protocol::{
    feature_reports, Command, CommandReport, SystemSettings, FEATURE_REPORT_LEN,
    MAX_FEATURE_PAYLOAD,
};
use crate::transport::{Transport, TransportError};

/// Mode byte of the custom effect selector (`0x42D7C0`, `byte ptr [ebp-0x54], 0x80`).
pub const CUSTOM_MODE: u8 = 0x80;
/// `t_light_data` mode whose row feeds the custom selector (`push 0x14` at `0x42D860`).
pub const CUSTOM_ROW_MODE: u8 = 0x14;
/// Highest value of the brightness and speed sliders (`[slider+0x14C] = 5`).
pub const LEVEL_MAX: u8 = 5;
/// Default row values from the profile initialiser (`0x402810`, binds 5..=10):
/// colour `FF 00 00`, brightness 5, speed 3, colortype 1.
pub const DEFAULT_RGB: [u8; 3] = [0xFF, 0x00, 0x00];
pub const DEFAULT_BRIGHTNESS: u8 = 5;
pub const DEFAULT_SPEED: u8 = 3;

/// Number of entries of the effect list on screen 04 (string ids 200..=219).
pub const EFFECT_COUNT: usize = 20;

/// The 20 entries of the effect list, in list order (string ids 200..=219).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Effect {
    Static,
    SingleOn,
    SingleOff,
    Glittering,
    Falling,
    Colourful,
    Breath,
    Spectrum,
    Outward,
    Scrolling,
    Rolling,
    Rotating,
    Explode,
    Launch,
    Ripples,
    Flowing,
    Pulsating,
    Tilt,
    Shuttle,
    LedOff,
}

pub const EFFECTS: [Effect; EFFECT_COUNT] = [
    Effect::Static,
    Effect::SingleOn,
    Effect::SingleOff,
    Effect::Glittering,
    Effect::Falling,
    Effect::Colourful,
    Effect::Breath,
    Effect::Spectrum,
    Effect::Outward,
    Effect::Scrolling,
    Effect::Rolling,
    Effect::Rotating,
    Effect::Explode,
    Effect::Launch,
    Effect::Ripples,
    Effect::Flowing,
    Effect::Pulsating,
    Effect::Tilt,
    Effect::Shuttle,
    Effect::LedOff,
];

impl Effect {
    /// Effect for a list row (0 = first entry, "Static").
    pub fn from_list_index(index: usize) -> Option<Self> {
        EFFECTS.get(index).copied()
    }

    pub fn list_index(self) -> usize {
        EFFECTS.iter().position(|e| *e == self).unwrap_or(0)
    }

    /// Language string id of the list label (`push 0xC8..=0xDB` before `0x41BD50`).
    pub fn string_id(self) -> u16 {
        200 + self.list_index() as u16
    }

    /// Mode byte, i.e. the item data given to the list entry when it is added
    /// (`0x439CB8..0x43A8F9`, third argument of `[0x5577F8]`): list index + 1 for the 19
    /// effects, 0 for "LED Off" (the last entry).
    pub fn mode_id(self) -> u8 {
        match self {
            Effect::LedOff => 0,
            other => other.list_index() as u8 + 1,
        }
    }

    pub fn from_mode_id(mode: u8) -> Option<Self> {
        match mode {
            0 => Some(Effect::LedOff),
            1..=19 => Some(EFFECTS[mode as usize - 1]),
            _ => None,
        }
    }

    /// The brightness slider is shown for every effect except LED Off (`0x42C6B0(0)`).
    pub fn uses_brightness(self) -> bool {
        self != Effect::LedOff
    }

    /// Speed slider: shown for every effect except Static (`0x42C810`) and LED Off.
    /// (`0x42CA40`: modes 2..=0x13 load `byte7` into the slider; mode 1 does not.)
    pub fn uses_speed(self) -> bool {
        !matches!(self, Effect::Static | Effect::LedOff)
    }

    /// Random-colour switch and colour panel. Hidden for Colourful (mode 6) and Spectrum
    /// (mode 8) (`0x42C8F0`: `0x423C8`/`0x423CC` hidden, colour panel disabled) and LED Off.
    pub fn uses_color(self) -> bool {
        !matches!(self, Effect::Colourful | Effect::Spectrum | Effect::LedOff)
    }

    /// The two direction buttons shown for this effect (empty: the effect has no direction).
    /// Scrolling (mode 0xA) offers up/down (`0x42C960`); Rolling, Flowing and Tilt
    /// (modes 0xB, 0x10, 0x12; `0x42CE5C`) offer right/left.
    pub fn directions(self) -> &'static [Direction] {
        match self {
            Effect::Scrolling => &[Direction::Up, Direction::Down],
            Effect::Rolling | Effect::Flowing | Effect::Tilt => {
                &[Direction::Right, Direction::Left]
            }
            _ => &[],
        }
    }

    pub fn uses_direction(self) -> bool {
        !self.directions().is_empty()
    }

    /// Direction stored for the effect by the profile initialiser (`byte5`: 3 for mode 0xA,
    /// 0 otherwise, `0x402A1C..0x402A24`); also the one the original pre-selects.
    pub fn default_direction(self) -> Direction {
        if self == Effect::Scrolling {
            Direction::Down
        } else {
            Direction::Right
        }
    }
}

/// Record byte 11 (`byte5`). The four buttons are `CRadioButton`s created at `0x43B5F0..`
/// with the images `direction_right` (`+0x42428`, value 1), `direction_left` (`+0x4242C`,
/// value 0), `direction_top` (`+0x42430`, value 2) and `direction_bottom` (`+0x42434`,
/// value 3) (`0x42E99A..0x42EA27`). The skin's `right` file holds the arrow pointing left (see
/// `ui/src/screens/light.rs`), so button value 1 is the left arrow and value 0 the right arrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Right = 0,
    Left = 1,
    Up = 2,
    Down = 3,
}

impl Direction {
    pub fn from_wire(value: u8) -> Option<Self> {
        match value {
            0 => Some(Direction::Right),
            1 => Some(Direction::Left),
            2 => Some(Direction::Up),
            3 => Some(Direction::Down),
            _ => None,
        }
    }

    /// Arrow position on screen 04: 0 left, 1 up, 2 right, 3 down.
    pub fn from_ui_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(Direction::Left),
            1 => Some(Direction::Up),
            2 => Some(Direction::Right),
            3 => Some(Direction::Down),
            _ => None,
        }
    }

    pub fn ui_index(self) -> usize {
        match self {
            Direction::Left => 0,
            Direction::Up => 1,
            Direction::Right => 2,
            Direction::Down => 3,
        }
    }
}

/// Sleep time radio group (strings 270..=273). Stored as `sleep_light`, sent in `0x17`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepTime {
    Never = 0,
    Min1 = 1,
    Min5 = 2,
    Min30 = 3,
}

impl SleepTime {
    /// Radio index on screen 04 (`0x42EC40`: ids `0x7A`->0, `0x7B`->1, `0x7C`->2, `0x7D`->3).
    pub fn from_index(index: usize) -> Option<Self> {
        match index {
            0 => Some(SleepTime::Never),
            1 => Some(SleepTime::Min1),
            2 => Some(SleepTime::Min5),
            3 => Some(SleepTime::Min30),
            _ => None,
        }
    }

    /// Value of the `sleep_light` setting = byte 6 of the `0x17` record.
    pub fn sleep_light(self) -> u8 {
        self as u8
    }

    /// Minutes until the keyboard sleeps (0 = never), from the labels.
    pub fn minutes(self) -> u8 {
        match self {
            SleepTime::Never => 0,
            SleepTime::Min1 => 1,
            SleepTime::Min5 => 5,
            SleepTime::Min30 => 30,
        }
    }

    /// `settings` with only `sleep_light` replaced (all other fields belong to screen 09).
    pub fn apply_to(self, mut settings: SystemSettings) -> SystemSettings {
        settings.sleep_light = self.sleep_light();
        settings
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LightingError {
    /// Brightness or speed above [`LEVEL_MAX`].
    Level(&'static str),
    Transport(TransportError),
}

impl std::fmt::Display for LightingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Level(name) => write!(f, "{name} must be 0..={LEVEL_MAX}"),
            Self::Transport(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for LightingError {}

impl From<TransportError> for LightingError {
    fn from(value: TransportError) -> Self {
        Self::Transport(value)
    }
}

/// All state of screen 04 that goes into command `0x13`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectConfig {
    pub effect: Effect,
    /// "Random colour" switch (`colortype`).
    pub random_color: bool,
    pub rgb: [u8; 3],
    /// 0..=5
    pub brightness: u8,
    /// 0..=5
    pub speed: u8,
    pub direction: Direction,
}

impl EffectConfig {
    /// A fresh row as created by the profile initialiser.
    pub fn new(effect: Effect) -> Self {
        Self {
            effect,
            random_color: true,
            rgb: DEFAULT_RGB,
            brightness: DEFAULT_BRIGHTNESS,
            speed: DEFAULT_SPEED,
            direction: effect.default_direction(),
        }
    }

    /// The 64-byte effect record. Controls the original hides for the effect keep the stored
    /// default (their row values are never changed by the UI), so they are replaced by the
    /// defaults here as well. LED Off sends an all-zero record apart from the marker
    /// (the original has no `t_light_data` row for mode 0; contents unverified).
    pub fn data(&self) -> Result<[u8; MAX_FEATURE_PAYLOAD], LightingError> {
        if self.brightness > LEVEL_MAX {
            return Err(LightingError::Level("brightness"));
        }
        if self.speed > LEVEL_MAX {
            return Err(LightingError::Level("speed"));
        }
        let mut data = [0u8; MAX_FEATURE_PAYLOAD];
        data[0] = self.effect.mode_id();
        if self.effect != Effect::LedOff {
            let d = Self::new(self.effect);
            let (random, rgb) = if self.effect.uses_color() {
                (self.random_color, self.rgb)
            } else {
                (d.random_color, d.rgb)
            };
            let speed = if self.effect.uses_speed() { self.speed } else { d.speed };
            let direction =
                if self.effect.uses_direction() { self.direction } else { d.direction };
            data[1..4].copy_from_slice(&rgb);
            data[8] = random as u8;
            data[9] = self.brightness;
            data[10] = speed;
            data[11] = direction as u8;
        }
        data[14..16].copy_from_slice(&0x55AAu16.to_le_bytes());
        Ok(data)
    }

    /// The five feature reports of the sequence (65 bytes each, report id 0).
    pub fn reports(&self) -> Result<Vec<[u8; FEATURE_REPORT_LEN]>, LightingError> {
        Ok(sequence(&self.data()?))
    }

    /// Send the sequence (`0x42D290`).
    pub fn apply<T: Transport>(&self, transport: &mut T) -> Result<(), LightingError> {
        send(transport, &self.reports()?)
    }
}

/// Custom effect selector (`0x42D7C0`): called after the `0x23` colour table upload to switch
/// the keyboard to the custom effect. Row of mode `0x14` supplies colour type, colour and
/// direction; brightness and speed are fixed at 5/5 (`mov word ptr [ebp-0x4b], 0x505`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CustomEffectSelector {
    pub color_type: u8,
    pub rgb: [u8; 3],
    pub direction: Direction,
}

impl Default for CustomEffectSelector {
    /// Default row of mode 0x14: colortype 0 (`0x4029D1`), red, direction 0.
    fn default() -> Self {
        Self { color_type: 0, rgb: DEFAULT_RGB, direction: Direction::Right }
    }
}

impl CustomEffectSelector {
    pub fn data(&self) -> [u8; MAX_FEATURE_PAYLOAD] {
        let mut data = [0u8; MAX_FEATURE_PAYLOAD];
        data[0] = CUSTOM_MODE;
        data[1..4].copy_from_slice(&self.rgb);
        data[8] = self.color_type;
        data[9] = 5;
        data[10] = 5;
        data[11] = self.direction as u8;
        data[14..16].copy_from_slice(&0x55AAu16.to_le_bytes());
        data
    }

    pub fn reports(&self) -> Vec<[u8; FEATURE_REPORT_LEN]> {
        sequence(&self.data())
    }

    pub fn apply<T: Transport>(&self, transport: &mut T) -> Result<(), TransportError> {
        send_sequence(transport, &self.reports())
    }
}

fn command(command: Command, byte8: u8) -> [u8; FEATURE_REPORT_LEN] {
    let mut args = [0u8; 62];
    args[6] = byte8; // caller byte 8 = args[8 - 2]
    CommandReport::new(command, &args).expect("62 bytes fit").wire()
}

/// `begin`, `0x13` header (`byte[8] = 1`), data record, `0x02`, `0xF0`.
pub fn sequence(record: &[u8; MAX_FEATURE_PAYLOAD]) -> Vec<[u8; FEATURE_REPORT_LEN]> {
    let mut out = vec![command(Command::Begin, 0), command(Command::LightingEffect, 1)];
    out.extend(feature_reports(record));
    out.push(command(Command::Commit, 0));
    out.push(command(Command::Finalize, 0));
    out
}

/// Index of the effect record in a [`sequence`] (begin, header, **record**, commit, finalize).
pub const RECORD_INDEX: usize = 2;
/// `Sleep` before the unverified record write (`[this+0x850]`, ~10 ms measured).
pub const RECORD_DELAY_MS: u32 = 10;

/// Send a [`sequence`] like `0x42D290` / `0x42D7C0`: every command verified, the record with
/// `verify = 0` (`Sleep(d)` + SetFeature, no GET). Captured from the original:
/// `SET 04 18`/GET, `SET 04 13 ..01`/GET, `SET 0B FF 00 00 .. 01 05 03 .. AA 55` (no GET),
/// `SET 04 02`/GET, `SET 04 F0`/GET.
pub fn send_sequence<T: Transport + ?Sized>(
    transport: &mut T,
    reports: &[[u8; FEATURE_REPORT_LEN]],
) -> Result<(), TransportError> {
    for (i, report) in reports.iter().enumerate() {
        if i == RECORD_INDEX {
            transport.write_feature_unverified(report, RECORD_DELAY_MS, 0)?;
        } else {
            transport.write_feature(report)?;
        }
    }
    Ok(())
}

fn send<T: Transport>(
    transport: &mut T,
    reports: &[[u8; FEATURE_REPORT_LEN]],
) -> Result<(), LightingError> {
    send_sequence(transport, reports)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Mock {
        writes: Vec<[u8; 65]>,
    }

    impl Transport for Mock {
        fn write_feature(&mut self, report: &[u8; 65]) -> Result<(), TransportError> {
            self.writes.push(*report);
            Ok(())
        }
        fn write_output(&mut self, _: &[u8; 4097]) -> Result<(), TransportError> {
            Err(TransportError::Unsupported)
        }
        fn read_input(&mut self) -> Result<[u8; 4], TransportError> {
            Err(TransportError::Unsupported)
        }
    }

    fn hex(report: &[u8; 65]) -> String {
        let end = report.iter().rposition(|b| *b != 0).map_or(0, |p| p + 1);
        report[..end.max(1)].iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
    }

    fn rolling() -> EffectConfig {
        EffectConfig {
            effect: Effect::Rolling,
            random_color: true,
            rgb: [255, 0, 0],
            brightness: 5,
            speed: 3,
            direction: Direction::Right,
        }
    }

    /// Records which writes were verified.
    #[derive(Default)]
    struct Modes {
        writes: Vec<(bool, u8, u8)>,
    }

    impl Transport for Modes {
        fn write_feature(&mut self, r: &[u8; 65]) -> Result<(), TransportError> {
            self.writes.push((true, r[1], r[2]));
            Ok(())
        }
        fn write_feature_unverified(&mut self, r: &[u8; 65], before: u32, _: u32) -> Result<(), TransportError> {
            assert_eq!(before, RECORD_DELAY_MS);
            self.writes.push((false, r[1], r[2]));
            Ok(())
        }
        fn write_output(&mut self, _: &[u8; 4097]) -> Result<(), TransportError> {
            Err(TransportError::Unsupported)
        }
        fn read_input(&mut self) -> Result<[u8; 4], TransportError> {
            Err(TransportError::Unsupported)
        }
    }

    #[test]
    fn record_is_the_only_unverified_write() {
        // Captured from the original: startup effect = default Rolling, record sent without GET.
        let mut t = Modes::default();
        rolling().apply(&mut t).unwrap();
        assert_eq!(
            t.writes,
            [(true, 4, 0x18), (true, 4, 0x13), (false, 0x0B, 0xFF), (true, 4, 0x02), (true, 4, 0xF0)]
        );
        let r = rolling().reports().unwrap();
        assert_eq!(hex(&r[2]), "00 0B FF 00 00 00 00 00 00 01 05 03 00 00 00 AA 55");
    }

    #[test]
    fn mode_ids_follow_list_order() {
        let ids: Vec<u8> = EFFECTS.iter().map(|e| e.mode_id()).collect();
        assert_eq!(ids, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 0]);
        assert_eq!(Effect::Static.string_id(), 200);
        assert_eq!(Effect::LedOff.string_id(), 219);
        for e in EFFECTS {
            assert_eq!(Effect::from_mode_id(e.mode_id()), Some(e));
        }
        assert_eq!(Effect::from_mode_id(0x14), None);
    }

    #[test]
    fn capabilities_match_the_mode_switch() {
        // 0x42CA40: speed for 2..=0x13, none for 1; no colour for 6 and 8; direction groups.
        assert!(!Effect::Static.uses_speed());
        assert!(Effect::Static.uses_color());
        assert!(!Effect::Colourful.uses_color() && Effect::Colourful.uses_speed());
        assert!(!Effect::Spectrum.uses_color() && Effect::Spectrum.uses_speed());
        assert_eq!(Effect::Scrolling.directions(), [Direction::Up, Direction::Down]);
        for e in [Effect::Rolling, Effect::Flowing, Effect::Tilt] {
            assert_eq!(e.directions(), [Direction::Right, Direction::Left]);
        }
        let with_dir = EFFECTS.iter().filter(|e| e.uses_direction()).count();
        assert_eq!(with_dir, 4);
        assert!(!Effect::LedOff.uses_brightness());
    }

    #[test]
    fn rolling_record_bytes() {
        let data = rolling().data().unwrap();
        let mut want = [0u8; 64];
        want[0] = 0x0B;
        want[1] = 0xFF;
        want[8] = 1;
        want[9] = 5;
        want[10] = 3;
        want[14] = 0xAA;
        want[15] = 0x55;
        assert_eq!(data, want);
    }

    #[test]
    fn record_offsets_match_the_vendor_layout() {
        // Distinct values: mode 0x0B, rgb 1 2 3, colortype 0, brightness 4, speed 2, dir left.
        let cfg = EffectConfig {
            effect: Effect::Rolling,
            random_color: false,
            rgb: [1, 2, 3],
            brightness: 4,
            speed: 2,
            direction: Direction::Left,
        };
        let d = cfg.data().unwrap();
        assert_eq!(&d[0..4], [0x0B, 1, 2, 3]);
        assert_eq!(&d[4..8], [0, 0, 0, 0]);
        assert_eq!(&d[8..12], [0, 4, 2, 1]);
        assert_eq!(&d[12..14], [0, 0]);
        assert_eq!(&d[14..16], [0xAA, 0x55]);
        assert!(d[16..].iter().all(|b| *b == 0));
    }

    #[test]
    fn sequence_order_and_headers() {
        let reports = rolling().reports().unwrap();
        assert_eq!(reports.len(), 5);
        let mut begin = [0u8; 65];
        begin[1] = 0x04;
        begin[2] = 0x18;
        assert_eq!(reports[0], begin);
        let mut header = [0u8; 65];
        header[1] = 0x04;
        header[2] = 0x13;
        header[9] = 1; // byte[8] = 1 (wire byte 9, report id at 0)
        assert_eq!(reports[1], header);
        let mut record = [0u8; 65];
        record[1] = 0x0B;
        record[2] = 0xFF;
        record[9] = 1;
        record[10] = 5;
        record[11] = 3;
        record[15] = 0xAA;
        record[16] = 0x55;
        assert_eq!(reports[2], record);
        let mut commit = [0u8; 65];
        commit[1] = 0x04;
        commit[2] = 0x02;
        assert_eq!(reports[3], commit);
        let mut fin = [0u8; 65];
        fin[1] = 0x04;
        fin[2] = 0xF0;
        assert_eq!(reports[4], fin);
    }

    #[test]
    fn hidden_controls_keep_defaults() {
        // Static has no speed/direction: slider state is ignored.
        let cfg = EffectConfig {
            effect: Effect::Static,
            random_color: false,
            rgb: [10, 20, 30],
            brightness: 2,
            speed: 0,
            direction: Direction::Up,
        };
        let d = cfg.data().unwrap();
        assert_eq!(&d[0..4], [1, 10, 20, 30]);
        assert_eq!(&d[8..12], [0, 2, DEFAULT_SPEED, 0]);
        // Spectrum has no colour: default red / random on.
        let spec = EffectConfig { effect: Effect::Spectrum, ..cfg };
        let d = spec.data().unwrap();
        assert_eq!(&d[0..4], [8, 255, 0, 0]);
        assert_eq!(d[8], 1);
        assert_eq!(d[10], 0); // speed applies to Spectrum
        // Scrolling defaults to Down, offers Up/Down.
        let scroll = EffectConfig { effect: Effect::Scrolling, direction: Direction::Up, ..cfg };
        assert_eq!(scroll.data().unwrap()[11], 2);
        assert_eq!(EffectConfig::new(Effect::Scrolling).data().unwrap()[11], 3);
    }

    #[test]
    fn led_off_is_mode_zero() {
        let d = EffectConfig::new(Effect::LedOff).data().unwrap();
        let mut want = [0u8; 64];
        want[14] = 0xAA;
        want[15] = 0x55;
        assert_eq!(d, want);
    }

    #[test]
    fn levels_are_validated() {
        let mut cfg = rolling();
        cfg.brightness = 6;
        assert_eq!(cfg.data(), Err(LightingError::Level("brightness")));
        cfg.brightness = 5;
        cfg.speed = 6;
        assert_eq!(cfg.data(), Err(LightingError::Level("speed")));
    }

    #[test]
    fn custom_selector_bytes() {
        let d = CustomEffectSelector::default().data();
        assert_eq!(&d[0..4], [0x80, 0xFF, 0, 0]);
        assert_eq!(&d[8..12], [0, 5, 5, 0]);
        assert_eq!(&d[14..16], [0xAA, 0x55]);
        let r = CustomEffectSelector { color_type: 1, rgb: [1, 2, 3], direction: Direction::Down }
            .reports();
        assert_eq!(r.len(), 5);
        assert_eq!(r[2][1..5], [0x80, 1, 2, 3]);
        assert_eq!(r[2][9..13], [1, 5, 5, 3]);
    }

    #[test]
    fn apply_writes_five_reports() {
        let mut mock = Mock::default();
        rolling().apply(&mut mock).unwrap();
        assert_eq!(mock.writes.len(), 5);
        assert_eq!(mock.writes[1][2], 0x13);
    }

    #[test]
    fn sleep_time_maps_to_settings_byte() {
        let values: Vec<u8> =
            (0..4).map(|i| SleepTime::from_index(i).unwrap().sleep_light()).collect();
        assert_eq!(values, [0, 1, 2, 3]);
        assert_eq!(SleepTime::Min30.minutes(), 30);
        assert!(SleepTime::from_index(4).is_none());
        let s = SystemSettings {
            flag: 0,
            game_mode: false,
            disable_alt_tab: false,
            disable_alt_f4: false,
            disable_win: false,
            layer_button: false,
            sleep_light: 0,
            response: 1,
        };
        assert_eq!(SleepTime::Min5.apply_to(s).data().unwrap()[6], 2);
    }

    #[test]
    fn direction_ui_mapping_roundtrips() {
        for i in 0..4 {
            assert_eq!(Direction::from_ui_index(i).unwrap().ui_index(), i);
        }
        assert_eq!(Direction::from_ui_index(2), Some(Direction::Right));
        assert_eq!(Direction::from_wire(1), Some(Direction::Left));
    }

    /// Run with `cargo test -p ek375 dry_run -- --nocapture` to print the dry-run bytes.
    #[test]
    fn dry_run_print() {
        let cases = [
            ("Rolling, random on, red, brightness 5, speed 3, right", rolling()),
            (
                "Static, blue (0,0,255), brightness 3",
                EffectConfig {
                    effect: Effect::Static,
                    random_color: false,
                    rgb: [0, 0, 255],
                    brightness: 3,
                    ..EffectConfig::new(Effect::Static)
                },
            ),
            ("LED Off", EffectConfig::new(Effect::LedOff)),
            (
                "Scrolling, green, brightness 4, speed 1, up",
                EffectConfig {
                    effect: Effect::Scrolling,
                    random_color: false,
                    rgb: [0, 255, 0],
                    brightness: 4,
                    speed: 1,
                    direction: Direction::Up,
                },
            ),
        ];
        for (name, cfg) in cases {
            println!("{name}");
            for r in cfg.reports().unwrap() {
                println!("  {}", hex(&r));
            }
        }
    }
}
