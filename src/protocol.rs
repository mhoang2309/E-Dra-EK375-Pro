#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Command {
    Commit = 0x02,
    BaseKeyMap = 0x11,
    LightingEffect = 0x13,
    LcdData = 0x15,
    SystemSettings = 0x17,
    Begin = 0x18,
    LcdBegin = 0x19,
    PerKeyRgb = 0x20,
    CustomLightTable = 0x23,
    FnKeyMap = 0x27,
    TimeSync = 0x28,
    Animation = 0x72,
    Finalize = 0xF0,
    ReadColors = 0xF5,
}

impl Command {
    pub const fn as_u8(self) -> u8 {
        self as u8
    }
}

pub const CMD_MARKER: u8 = 0x04;
pub const FEATURE_REPORT_LEN: usize = 65;
pub const OUTPUT_REPORT_LEN: usize = 4097;
pub const MAX_FEATURE_PAYLOAD: usize = FEATURE_REPORT_LEN - 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    PayloadTooLarge { actual: usize, max: usize },
    InvalidField(&'static str),
}

impl std::fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::PayloadTooLarge { actual, max } => {
                write!(f, "payload is {actual} bytes, maximum is {max}")
            }
            Self::InvalidField(field) => write!(f, "invalid field: {field}"),
        }
    }
}

impl std::error::Error for ProtocolError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandReport {
    data: [u8; MAX_FEATURE_PAYLOAD],
}

impl CommandReport {
    pub fn new(command: Command, args: &[u8]) -> Result<Self, ProtocolError> {
        if args.len() > MAX_FEATURE_PAYLOAD - 2 {
            return Err(ProtocolError::PayloadTooLarge {
                actual: args.len(),
                max: MAX_FEATURE_PAYLOAD - 2,
            });
        }
        let mut data = [0u8; MAX_FEATURE_PAYLOAD];
        data[0] = CMD_MARKER;
        data[1] = command.as_u8();
        data[2..2 + args.len()].copy_from_slice(args);
        Ok(Self { data })
    }

    pub fn wire(&self) -> [u8; FEATURE_REPORT_LEN] {
        let mut report = [0u8; FEATURE_REPORT_LEN];
        report[1..].copy_from_slice(&self.data);
        report
    }
}

pub fn feature_reports(data: &[u8]) -> Vec<[u8; FEATURE_REPORT_LEN]> {
    data.chunks(MAX_FEATURE_PAYLOAD)
        .map(|chunk| {
            let mut report = [0u8; FEATURE_REPORT_LEN];
            report[1..1 + chunk.len()].copy_from_slice(chunk);
            report
        })
        .collect()
}

pub fn output_report(payload: &[u8]) -> Result<[u8; OUTPUT_REPORT_LEN], ProtocolError> {
    if payload.len() > OUTPUT_REPORT_LEN - 1 {
        return Err(ProtocolError::PayloadTooLarge {
            actual: payload.len(),
            max: OUTPUT_REPORT_LEN - 1,
        });
    }
    let mut report = [0u8; OUTPUT_REPORT_LEN];
    report[1..1 + payload.len()].copy_from_slice(payload);
    Ok(report)
}

#[deprecated(note = "use ek375::keymap::KeyAction / ek375::keymap_table (matches the vendor builders 0x416400/0x416F30)")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyEntry(pub [u8; 4]);

#[allow(deprecated)]
impl KeyEntry {
    pub fn new(action_type: u8, param: u16, extra: u8) -> Self {
        let [lo, hi] = param.to_le_bytes();
        Self([action_type, lo, hi, extra])
    }

    pub fn keyboard(code: u16) -> Self {
        Self::new(1, code, 0)
    }

    pub fn mouse(code: u16) -> Self {
        Self::new(2, code, 0)
    }

    pub fn consumer(code: u8) -> Self {
        Self([3, code, 0, 0])
    }

    pub fn hotkey(subtype: u8) -> Self {
        Self([5, 2, subtype, 0])
    }

    pub fn macro_slot(slot: u8) -> Self {
        Self::new(6, slot as u16, 0)
    }

    pub fn extended(a: u8, b: u8, c: u8) -> Self {
        Self([7, a, b, c])
    }
}

/// Wrong layout (seven contiguous parameters at `data[1..8]`) and no `0x18` begin; the original
/// builder (`0x42D290`) is implemented in [`crate::lighting`].
#[deprecated(note = "use ek375::lighting::EffectConfig (matches the vendor builder 0x42D290)")]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LightingEffect {
    pub mode: u8,
    pub params: [u8; 7],
}

#[allow(deprecated)]
impl LightingEffect {
    pub fn data(&self) -> [u8; MAX_FEATURE_PAYLOAD] {
        let mut data = [0u8; MAX_FEATURE_PAYLOAD];
        data[0] = self.mode;
        data[1..8].copy_from_slice(&self.params);
        data[14..16].copy_from_slice(&0x55AAu16.to_le_bytes());
        data
    }
}

/// Time-sync record of `0x28` (`0x437B20`, SPEC 5.10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeFields {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    /// Byte 1 of the record: `LCDViewList::GetCurSel() + 1` in the original (the selected LCD
    /// view; 0 when nothing is selected).
    pub lcd_view: u8,
}

impl TimeFields {
    /// 64-byte record, offsets from `0x437B20` (buffer base `ebp-0x48`):
    /// `[0]=0, [1]=lcd_view, [2]=0x5A, [3]=year%2000 (div 0x7D0, remainder), [4]=month, [5]=day,
    /// [6]=hour, [7]=minute, [8]=second, [62..64]=0x55AA`. (`wDayOfWeek` is not used.)
    pub fn data(&self) -> Result<[u8; MAX_FEATURE_PAYLOAD], ProtocolError> {
        if !(2000..=2255).contains(&self.year) {
            return Err(ProtocolError::InvalidField("year"));
        }
        if !(1..=12).contains(&self.month) {
            return Err(ProtocolError::InvalidField("month"));
        }
        if !(1..=31).contains(&self.day) {
            return Err(ProtocolError::InvalidField("day"));
        }
        if self.hour > 23 || self.minute > 59 || self.second > 59 {
            return Err(ProtocolError::InvalidField("time"));
        }
        let mut data = [0u8; MAX_FEATURE_PAYLOAD];
        data[1] = self.lcd_view;
        data[2] = 0x5A;
        data[3] = (self.year % 2000) as u8;
        data[4] = self.month;
        data[5] = self.day;
        data[6] = self.hour;
        data[7] = self.minute;
        data[8] = self.second;
        data[62..64].copy_from_slice(&0x55AAu16.to_le_bytes());
        Ok(data)
    }
}

/// System-settings record of `0x17` (`0x436B20`, SPEC 5.9).
///
/// The original packs the state of its dialog controls into the record (buffer base `ebp-0x58`):
/// `[1]` = game mode (`CCheckButton` `[this+0x4273c]`, string `gamemode`);
/// only when game mode is on: `[2]` Alt+Tab disabled (`+0x42740`, `disable_alttab`),
/// `[3]` Alt+F4 disabled (`+0x42744`, `disable_altf4`), `[4]` Windows key disabled
/// (`+0x42748`, `disable_win`); `[5]` = `KeyLayerButton` (`+0x42398`) checked;
/// `[6]` = `_wtoi` of the stored `sleep_light` setting; `[8]` = `MComboBox::GetCurData`
/// of the response-time list (`+0x42708`, items carry data 1..=5); `[62..64]` = `0x55AA`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemSettings {
    /// `[this+0x818]`: byte 2 of the `0x17` command report (not recovered; 0 is used).
    pub flag: u8,
    pub game_mode: bool,
    pub disable_alt_tab: bool,
    pub disable_alt_f4: bool,
    pub disable_win: bool,
    /// `KeyLayerButton` state (record byte 5). Not controlled from the settings screen.
    pub layer_button: bool,
    /// Stored `sleep_light` value (record byte 6). Not controlled from the settings screen.
    pub sleep_light: u8,
    /// Response-time list data, 1..=5 (record byte 8).
    pub response: u8,
}

impl SystemSettings {
    pub fn data(&self) -> Result<[u8; MAX_FEATURE_PAYLOAD], ProtocolError> {
        if !(1..=5).contains(&self.response) {
            return Err(ProtocolError::InvalidField("response time"));
        }
        let mut data = [0u8; MAX_FEATURE_PAYLOAD];
        if self.game_mode {
            data[1] = 1;
            data[2] = self.disable_alt_tab as u8;
            data[3] = self.disable_alt_f4 as u8;
            data[4] = self.disable_win as u8;
        }
        data[5] = self.layer_button as u8;
        data[6] = self.sleep_light;
        data[8] = self.response;
        data[62..64].copy_from_slice(&0x55AAu16.to_le_bytes());
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_wire_has_report_id_zero_and_marker() {
        let report = CommandReport::new(Command::Begin, &[]).unwrap();
        assert_eq!(report.wire()[..4], [0x00, 0x04, 0x18, 0x00]);
    }

    #[test]
    fn command_places_args_after_opcode() {
        let mut args = [0u8; 7];
        args[6] = 9;
        let report = CommandReport::new(Command::BaseKeyMap, &args).unwrap();
        assert_eq!(report.wire()[9], 0x09);
    }

    #[test]
    fn feature_chunks_are_shifted_by_report_id() {
        let data = [0xAAu8; 130];
        let reports = feature_reports(&data);
        assert_eq!(reports.len(), 3);
        assert_eq!(reports[0][0], 0);
        assert_eq!(reports[0][1], 0xAA);
        assert_eq!(reports[0][64], 0xAA);
        assert_eq!(reports[2][1], 0xAA);
        assert_eq!(reports[2][2], 0xAA);
        assert_eq!(reports[2][3], 0);
    }

    #[test]
    fn output_report_prepends_report_id() {
        let report = output_report(&[0x42; 8]).unwrap();
        assert_eq!(report[0], 0);
        assert_eq!(report[1], 0x42);
        assert_eq!(report[9], 0);
    }

    #[test]
    #[allow(deprecated)]
    fn key_entries_match_recovered_layout() {
        assert_eq!(KeyEntry::keyboard(0x1001).0, [1, 1, 0x10, 0]);
        assert_eq!(KeyEntry::mouse(0x2B04).0, [2, 4, 0x2B, 0]);
        assert_eq!(KeyEntry::consumer(0xCD).0, [3, 0xCD, 0, 0]);
        assert_eq!(KeyEntry::hotkey(9).0, [5, 2, 9, 0]);
        assert_eq!(KeyEntry::macro_slot(4).0, [6, 4, 0, 0]);
        assert_eq!(KeyEntry::extended(1, 2, 3).0, [7, 1, 2, 3]);
    }

    #[test]
    #[allow(deprecated)]
    fn effect_marker_is_at_offset_fourteen() {
        let effect = LightingEffect {
            mode: 1,
            params: [1, 2, 3, 4, 5, 6, 7],
        };
        let data = effect.data();
        assert_eq!(data[0], 1);
        assert_eq!(data[7], 7);
        assert_eq!(&data[14..16], &[0xAA, 0x55]);
    }

    #[test]
    fn time_report_layout() {
        let time = TimeFields {
            year: 2026,
            month: 12,
            day: 4,
            hour: 13,
            minute: 14,
            second: 15,
            lcd_view: 1,
        };
        let data = time.data().unwrap();
        // Offsets from 0x437B20.
        assert_eq!(&data[..9], &[0, 1, 0x5A, 26, 12, 4, 13, 14, 15]);
        assert!(data[9..62].iter().all(|b| *b == 0));
        assert_eq!(&data[62..64], &[0xAA, 0x55]);
    }

    #[test]
    fn time_year_is_remainder_mod_2000() {
        let t = TimeFields { year: 2000, month: 1, day: 1, hour: 0, minute: 0, second: 0, lcd_view: 0 };
        assert_eq!(t.data().unwrap()[3], 0);
        assert!(TimeFields { year: 1999, ..t }.data().is_err());
    }

    fn settings() -> SystemSettings {
        SystemSettings {
            flag: 0,
            game_mode: true,
            disable_alt_tab: true,
            disable_alt_f4: false,
            disable_win: true,
            layer_button: false,
            sleep_light: 0,
            response: 3,
        }
    }

    #[test]
    fn settings_record_layout() {
        let d = settings().data().unwrap();
        assert_eq!(&d[..9], &[0, 1, 1, 0, 1, 0, 0, 0, 3]);
        assert!(d[9..62].iter().all(|b| *b == 0));
        assert_eq!(&d[62..64], &[0xAA, 0x55]);
    }

    #[test]
    fn settings_sub_flags_are_ignored_without_game_mode() {
        let d = SystemSettings { game_mode: false, ..settings() }.data().unwrap();
        assert_eq!(&d[..5], &[0, 0, 0, 0, 0]);
        assert_eq!(d[8], 3);
    }

    #[test]
    fn settings_response_must_be_1_to_5() {
        assert!(SystemSettings { response: 0, ..settings() }.data().is_err());
        assert!(SystemSettings { response: 6, ..settings() }.data().is_err());
    }
}
