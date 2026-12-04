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

    pub fn read_colors(&mut self, variant: u8) -> Result<Vec<[u8; 4]>, DeviceError> {
        if !matches!(variant, 3 | 9) {
            return Err(DeviceError::InvalidValue("variant must be 3 or 9"));
        }
        let report = CommandReport::new(Command::ReadColors, &args_with(8, variant))?;
        let mut response = [0u8; 576];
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

    #[test]
    fn read_colors_parses_records() {
        let mut transport = MockTransport::default();
        transport.response = vec![1, 2, 3, 4, 5, 6, 7, 8];
        let mut device = Device::new(transport);
        let colors = device.read_colors(9).unwrap();
        assert_eq!(colors, vec![[1, 2, 3, 4], [5, 6, 7, 8]]);
    }
}
