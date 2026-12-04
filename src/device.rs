use crate::protocol::{
    feature_reports, output_report, Command, CommandReport, LightingEffect, ProtocolError,
    TimeFields,
};
use crate::transport::{Transport, TransportError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceError {
    Protocol(ProtocolError),
    Transport(TransportError),
    InvalidLength { expected: usize, actual: usize },
    InvalidValue(&'static str),
}

impl std::fmt::Display for DeviceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Protocol(error) => write!(f, "{error}"),
            Self::Transport(error) => write!(f, "{error}"),
            Self::InvalidLength { expected, actual } => {
                write!(f, "expected {expected} bytes, got {actual}")
            }
            Self::InvalidValue(name) => write!(f, "invalid value: {name}"),
        }
    }
}

impl std::error::Error for DeviceError {}

impl From<ProtocolError> for DeviceError {
    fn from(value: ProtocolError) -> Self {
        Self::Protocol(value)
    }
}

impl From<TransportError> for DeviceError {
    fn from(value: TransportError) -> Self {
        Self::Transport(value)
    }
}

pub struct Device<T: Transport> {
    transport: T,
}

impl<T: Transport> Device<T> {
    pub fn new(transport: T) -> Self {
        Self { transport }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    fn command(&mut self, command: Command, args: &[u8]) -> Result<(), DeviceError> {
        let report = CommandReport::new(command, args)?;
        self.transport.write_feature(&report.wire())?;
        Ok(())
    }

    fn feature_data(&mut self, data: &[u8]) -> Result<(), DeviceError> {
        for report in feature_reports(data) {
            self.transport.write_feature(&report)?;
        }
        Ok(())
    }

    pub fn begin(&mut self) -> Result<(), DeviceError> {
        self.command(Command::Begin, &[])
    }

    pub fn commit(&mut self) -> Result<(), DeviceError> {
        self.command(Command::Commit, &[])
    }

    pub fn finalize(&mut self) -> Result<(), DeviceError> {
        self.command(Command::Finalize, &[])
    }

    pub fn upload_base_keymap(&mut self, table: &[u8]) -> Result<(), DeviceError> {
        if table.len() != 0x2B6 {
            return Err(DeviceError::InvalidLength {
                expected: 0x2B6,
                actual: table.len(),
            });
        }
        self.command(Command::BaseKeyMap, &args_with(8, 9))?;
        self.feature_data(table)?;
        self.commit()?;
        self.finalize()
    }

    pub fn upload_fn_keymap(&mut self, table: &[u8]) -> Result<(), DeviceError> {
        if table.len() != 0x2AC {
            return Err(DeviceError::InvalidLength {
                expected: 0x2AC,
                actual: table.len(),
            });
        }
        self.command(Command::FnKeyMap, &args_with(8, 9))?;
        self.feature_data(table)?;
        self.commit()?;
        self.finalize()
    }

    pub fn set_lighting_effect(&mut self, effect: &LightingEffect) -> Result<(), DeviceError> {
        self.command(Command::LightingEffect, &args_with(8, 1))?;
        self.feature_data(&effect.data())?;
        self.commit()?;
        self.finalize()
    }

    pub fn upload_custom_colors(&mut self, table: &[u8], variant: u8) -> Result<(), DeviceError> {
        if !matches!(variant, 3 | 9) {
            return Err(DeviceError::InvalidValue("variant must be 3 or 9"));
        }
        let expected = if variant == 9 { 0x240 } else { 0xC0 };
        if table.len() != expected {
            return Err(DeviceError::InvalidLength {
                expected,
                actual: table.len(),
            });
        }
        self.command(Command::CustomLightTable, &args_with(8, variant))?;
        self.feature_data(table)?;
        self.commit()?;
        self.finalize()
    }

    pub fn upload_per_key_rgb(&mut self, table: &[u8], variant: u8) -> Result<(), DeviceError> {
        if !matches!(variant, 3 | 8) {
            return Err(DeviceError::InvalidValue("variant must be 3 or 8"));
        }
        let expected = if variant == 8 { 0x200 } else { 0xC0 };
        if table.len() != expected {
            return Err(DeviceError::InvalidLength {
                expected,
                actual: table.len(),
            });
        }
        self.command(Command::PerKeyRgb, &args_with(8, variant))?;
        self.feature_data(table)?;
        self.commit()
    }

    pub fn output_payload(&mut self, payload: &[u8]) -> Result<(), DeviceError> {
        let report = output_report(payload)?;
        self.transport.write_output(&report)?;
        Ok(())
    }

    pub fn sync_time(&mut self, time: TimeFields) -> Result<(), DeviceError> {
        self.command(Command::TimeSync, &args_with(8, 1))?;
        self.feature_data(&time.data()?)?;
        self.commit()
    }

    /// Read the live per-key colours (`0xF5`) and decode them for the 81 physical keys,
    /// in `PHYSICAL_KEYS` order.
    pub fn read_key_colors(&mut self, variant: u8) -> Result<Vec<KeyColor>, DeviceError> {
        if !matches!(variant, 3 | 9) {
            return Err(DeviceError::InvalidValue("variant must be 3 or 9"));
        }
        let report = CommandReport::new(Command::ReadColors, &args_with(8, variant))?;
        let mut response = [0u8; COLOR_RESPONSE_LEN];
        let count = self.transport.feature_read(&report.wire(), &mut response)?;
        if count < COLOR_RESPONSE_LEN {
            return Err(DeviceError::InvalidLength {
                expected: COLOR_RESPONSE_LEN,
                actual: count,
            });
        }
        Ok(decode_key_colors(&response, variant))
    }

    /// Raw 4-byte records of the 576-byte `0xF5` response.
    pub fn read_colors(&mut self, variant: u8) -> Result<Vec<[u8; 4]>, DeviceError> {
        if !matches!(variant, 3 | 9) {
            return Err(DeviceError::InvalidValue("variant must be 3 or 9"));
        }
        let report = CommandReport::new(Command::ReadColors, &args_with(8, variant))?;
        let mut response = [0u8; COLOR_RESPONSE_LEN];
        let count = self.transport.feature_read(&report.wire(), &mut response)?;
        if count % 4 != 0 {
            return Err(DeviceError::InvalidValue(
                "response length is not a multiple of 4",
            ));
        }
        Ok(response[..count]
            .chunks_exact(4)
            .map(|chunk| [chunk[0], chunk[1], chunk[2], chunk[3]])
            .collect())
    }
}

/// `0xF5` payload: 9 feature chunks of 64 bytes (after the status echo chunk).
pub const COLOR_RESPONSE_LEN: usize = 576;

/// Colour of one physical key as read back from the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyColor {
    /// `PhysicalKey::index` (= light index, the record number in the response).
    pub index: u8,
    pub rgb: [u8; 3],
}

/// Decode the 576-byte `0xF5` payload (`0x42D960`).
///
/// Variant 9: record `index` is 4 bytes at `index * 4`; bytes 1..=3 are the colour
/// (`dword = b3<<16 | b2<<8 | b1` stored in the key item, i.e. R=b1, G=b2, B=b3);
/// byte 0 is not used by the original. Variant 3: one grey byte at `payload[index]`,
/// scaled by `v * 255 / 256`.
pub fn decode_key_colors(payload: &[u8], variant: u8) -> Vec<KeyColor> {
    crate::keymap::PHYSICAL_KEYS
        .iter()
        .map(|key| {
            let i = key.index as usize;
            let rgb = if variant == 9 {
                match payload.get(i * 4 + 1..i * 4 + 4) {
                    Some(c) => [c[0], c[1], c[2]],
                    None => [0; 3],
                }
            } else {
                let v = payload.get(i).copied().unwrap_or(0) as u32;
                let g = ((v * 255) >> 8) as u8;
                [g; 3]
            };
            KeyColor { index: key.index, rgb }
        })
        .collect()
}

fn args_with(index: usize, value: u8) -> [u8; 62] {
    let mut args = [0u8; 62];
    args[index - 2] = value;
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct MockTransport {
        feature: Vec<[u8; 65]>,
        output: Vec<[u8; 4097]>,
        response: Vec<u8>,
    }

    impl Transport for MockTransport {
        fn write_feature(&mut self, report: &[u8; 65]) -> Result<(), TransportError> {
            self.feature.push(*report);
            Ok(())
        }

        fn write_output(&mut self, report: &[u8; 4097]) -> Result<(), TransportError> {
            self.output.push(*report);
            Ok(())
        }

        fn read_input(&mut self) -> Result<[u8; 4], TransportError> {
            Ok([5, 0xA5, 0, 0])
        }

        fn feature_read(
            &mut self,
            _request: &[u8; 65],
            response: &mut [u8],
        ) -> Result<usize, TransportError> {
            let count = self.response.len().min(response.len());
            response[..count].copy_from_slice(&self.response[..count]);
            Ok(count)
        }
    }

    #[test]
    fn base_keymap_sequence_has_begin_data_commit_finalize() {
        let mut device = Device::new(MockTransport::default());
        device.upload_base_keymap(&[0xAA; 0x2B6]).unwrap();
        let reports = &device.transport().feature;
        assert_eq!(reports[0][..2], [0, 0x04]);
        assert_eq!(reports[0][2], 0x11);
        assert_eq!(reports[0][9], 9);
        assert_eq!(reports[1][1], 0xAA);
        assert_eq!(reports[reports.len() - 2][2], 0x02);
        assert_eq!(reports[reports.len() - 1][2], 0xF0);
    }

    #[test]
    fn time_sync_sends_two_reports_then_commit() {
        let mut device = Device::new(MockTransport::default());
        device
            .sync_time(TimeFields {
                year: 2026,
                month: 12,
                day: 4,
                hour: 1,
                minute: 2,
                second: 3,
            })
            .unwrap();
        let reports = &device.transport().feature;
        assert_eq!(reports[0][2], 0x28);
        assert_eq!(reports[1][1], 26);
        assert_eq!(reports[1][2], 0x5A);
        assert_eq!(reports[1][7], 3);
        assert_eq!(reports[2][2], 0x02);
    }

    fn sample_payload() -> Vec<u8> {
        // Recorded-style layout: key "esc" (index 1) = R 0x10 G 0x20 B 0x30,
        // key "Q" (index 38) = 0xFF 0x00 0x80, other records zero.
        let mut p = vec![0u8; COLOR_RESPONSE_LEN];
        p[4..8].copy_from_slice(&[0x00, 0x10, 0x20, 0x30]);
        p[38 * 4..38 * 4 + 4].copy_from_slice(&[0x00, 0xFF, 0x00, 0x80]);
        p
    }

    #[test]
    fn decode_variant9_maps_light_index_to_record() {
        let colors = decode_key_colors(&sample_payload(), 9);
        assert_eq!(colors.len(), 81);
        assert_eq!(colors[0], KeyColor { index: 1, rgb: [0x10, 0x20, 0x30] });
        let q = colors.iter().find(|c| c.index == 38).unwrap();
        assert_eq!(q.rgb, [0xFF, 0x00, 0x80]);
        assert!(colors.iter().filter(|c| c.rgb != [0; 3]).count() == 2);
    }

    #[test]
    fn decode_recorded_hardware_chunks() {
        // Recorded from the cable keyboard (watch/read-colors 9): chunk 0 and chunk 1
        // data bytes (after the report id). Byte 0 of each record equals its index.
        let chunk0: [u8; 64] = [
            0x00, 0x00, 0x8E, 0x1D, 0x01, 0x00, 0x00, 0x8E, 0x02, 0x00, 0x00, 0x8E, 0x03, 0x0E,
            0x00, 0x8E, 0x04, 0x1D, 0x00, 0x8E, 0x05, 0x30, 0x00, 0x8E, 0x06, 0x47, 0x00, 0x8E,
            0x07, 0x47, 0x00, 0x68, 0x08, 0x47, 0x00, 0x40, 0x09, 0x47, 0x00, 0x22, 0x0A, 0x47,
            0x00, 0x0C, 0x0B, 0x47, 0x00, 0x01, 0x0C, 0x47, 0x02, 0x00, 0x0D, 0x47, 0x0F, 0x00,
            0x0E, 0x00, 0x8E, 0x1D, 0x0F, 0x00, 0x8E, 0x1D,
        ];
        let chunk1: [u8; 32] = [
            0x10, 0x00, 0x8E, 0x2B, 0x11, 0x00, 0x8E, 0x2B, 0x12, 0x00, 0x8E, 0x2B, 0x13, 0x00,
            0x01, 0x8E, 0x14, 0x00, 0x01, 0x8E, 0x15, 0x00, 0x01, 0x8E, 0x16, 0x13, 0x00, 0x8E,
            0x17, 0x23, 0x00, 0x8E,
        ];
        let mut p = vec![0u8; COLOR_RESPONSE_LEN];
        p[..64].copy_from_slice(&chunk0);
        p[64..96].copy_from_slice(&chunk1);
        for i in 1..24usize {
            assert_eq!(p[i * 4], i as u8, "byte 0 of record {i} is its index");
        }
        let colors = decode_key_colors(&p, 9);
        assert_eq!(colors.iter().find(|c| c.index == 1).unwrap().rgb, [0x00, 0x00, 0x8E]);
        assert_eq!(colors.iter().find(|c| c.index == 7).unwrap().rgb, [0x47, 0x00, 0x68]);
        assert_eq!(colors.iter().find(|c| c.index == 0x16).unwrap().rgb, [0x13, 0x00, 0x8E]);
    }

    #[test]
    fn decode_variant3_uses_scaled_grey_byte() {
        let mut p = vec![0u8; COLOR_RESPONSE_LEN];
        p[1] = 0xFF;
        p[2] = 0x80;
        let colors = decode_key_colors(&p, 3);
        assert_eq!(colors[0].rgb, [254; 3]);
        assert_eq!(colors[1].rgb, [127; 3]);
    }

    #[test]
    fn read_key_colors_requires_full_payload() {
        let mut transport = MockTransport::default();
        transport.response = sample_payload();
        let mut device = Device::new(transport);
        assert_eq!(device.read_key_colors(9).unwrap()[0].rgb, [0x10, 0x20, 0x30]);
        let mut short = MockTransport::default();
        short.response = vec![0; 64];
        let mut device = Device::new(short);
        assert!(matches!(
            device.read_key_colors(9),
            Err(DeviceError::InvalidLength { .. })
        ));
    }

    #[test]
    fn read_colors_parses_records() {
        let mut transport = MockTransport::default();
        transport.response = vec![1, 2, 3, 4, 5, 6, 7, 8];
        let mut device = Device::new(transport);
        let colors = device.read_colors(9).unwrap();
        assert_eq!(colors, vec![[1, 2, 3, 4], [5, 6, 7, 8]]);
    }
}
