//! Real HID transport built on `hidapi`.
//!
//! The EK375 Pro exposes its channels on *separate* HID interfaces
//! (measured on hardware, see SPEC.md section 7):
//!
//! | Channel | Interface | Usage page | Reports |
//! |---|---|---|---|
//! | feature / command | `MI_03` | `0xFF13` | in 65, out 65, feature 65 |
//! | output payload | `MI_02` | `0xFF68` | in 65, out 4097, feature 0 |
//! | input events | `MI_01` | `0xFFFF` | in 4 |

use std::time::Duration;

use hidapi::{HidApi, HidDevice};

use crate::transport::{Transport, TransportError};

pub const VID: u16 = 0x05AC;
pub const PID: u16 = 0x024F;

pub const FEATURE_PAGE: u16 = 0xFF13;
pub const FEATURE_INTERFACE: i32 = 3;
pub const OUTPUT_PAGE: u16 = 0xFF68;
pub const OUTPUT_INTERFACE: i32 = 2;
pub const INPUT_PAGE: u16 = 0xFFFF;
pub const INPUT_INTERFACE: i32 = 1;

/// Delay between consecutive feature reports.
const FEATURE_GAP: Duration = Duration::from_millis(2);
const INPUT_TIMEOUT_MS: i32 = 1000;

/// A matching HID interface found during enumeration.
#[derive(Debug, Clone)]
pub struct InterfaceInfo {
    pub usage_page: u16,
    pub usage: u16,
    pub interface_number: i32,
    pub path: String,
}

fn io<E: std::fmt::Display>(error: E) -> TransportError {
    TransportError::Io(error.to_string())
}

/// Enumerate all HID interfaces matching the keyboard's VID/PID.
pub fn list_interfaces(api: &HidApi) -> Vec<InterfaceInfo> {
    api.device_list()
        .filter(|d| d.vendor_id() == VID && d.product_id() == PID)
        .map(|d| InterfaceInfo {
            usage_page: d.usage_page(),
            usage: d.usage(),
            interface_number: d.interface_number(),
            path: d.path().to_string_lossy().into_owned(),
        })
        .collect()
}

fn open_channel(
    api: &HidApi,
    page: u16,
    interface: i32,
) -> Result<HidDevice, TransportError> {
    let info = api
        .device_list()
        .find(|d| {
            d.vendor_id() == VID
                && d.product_id() == PID
                && d.usage_page() == page
                && d.interface_number() == interface
        })
        .ok_or_else(|| {
            TransportError::Io(format!(
                "no HID interface with usage page 0x{page:04X} on MI_{interface:02}"
            ))
        })?;
    api.open_path(info.path()).map_err(io)
}

/// Transport talking to the physical keyboard over three HID handles.
///
/// Each channel is opened independently; a missing channel only fails the
/// operations that need it.
pub struct HidTransport {
    feature: Option<HidDevice>,
    output: Option<HidDevice>,
    input: Option<HidDevice>,
}

impl HidTransport {
    /// Open whichever channels are available. Fails only if none could be opened.
    pub fn open() -> Result<Self, TransportError> {
        let api = HidApi::new().map_err(io)?;
        Self::open_with(&api)
    }

    pub fn open_with(api: &HidApi) -> Result<Self, TransportError> {
        let feature = open_channel(api, FEATURE_PAGE, FEATURE_INTERFACE);
        let output = open_channel(api, OUTPUT_PAGE, OUTPUT_INTERFACE);
        let input = open_channel(api, INPUT_PAGE, INPUT_INTERFACE);
        if let (Err(e), Err(_), Err(_)) = (&feature, &output, &input) {
            return Err(e.clone());
        }
        Ok(Self {
            feature: feature.ok(),
            output: output.ok(),
            input: input.ok(),
        })
    }

    pub fn has_feature(&self) -> bool {
        self.feature.is_some()
    }
    pub fn has_output(&self) -> bool {
        self.output.is_some()
    }
    pub fn has_input(&self) -> bool {
        self.input.is_some()
    }

    fn feature_dev(&self) -> Result<&HidDevice, TransportError> {
        self.feature
            .as_ref()
            .ok_or_else(|| TransportError::Io("feature channel (0xFF13) not open".into()))
    }
}

impl Transport for HidTransport {
    fn write_feature(&mut self, report: &[u8; 65]) -> Result<(), TransportError> {
        self.feature_dev()?.send_feature_report(report).map_err(io)?;
        std::thread::sleep(FEATURE_GAP);
        Ok(())
    }

    fn write_output(&mut self, report: &[u8; 4097]) -> Result<(), TransportError> {
        let dev = self
            .output
            .as_ref()
            .ok_or_else(|| TransportError::Io("output channel (0xFF68) not open".into()))?;
        dev.write(report).map_err(io)?;
        Ok(())
    }

    fn read_input(&mut self) -> Result<[u8; 4], TransportError> {
        let dev = self
            .input
            .as_ref()
            .ok_or_else(|| TransportError::Io("input channel (0xFFFF) not open".into()))?;
        let mut buf = [0u8; 4];
        let n = dev.read_timeout(&mut buf, INPUT_TIMEOUT_MS).map_err(io)?;
        if n == 0 {
            return Err(TransportError::Timeout);
        }
        Ok(buf)
    }

    /// Send the request as a feature report, then read the response as
    /// consecutive 64-byte feature-report chunks (SPEC 5.11; IOCTL 0xB0192).
    ///
    /// `request[9]` carries the variant (3 or 9): 9 chunks for variant 9,
    /// 3 chunks for variant 3, never more than `response` can hold.
    fn feature_read(
        &mut self,
        request: &[u8; 65],
        response: &mut [u8],
    ) -> Result<usize, TransportError> {
        let dev = self.feature_dev()?;
        dev.send_feature_report(request).map_err(io)?;
        std::thread::sleep(FEATURE_GAP);

        let chunks = if request[9] == 9 { 9 } else { 3 };
        let mut total = 0;
        for _ in 0..chunks {
            if total + 64 > response.len() {
                break;
            }
            let mut buf = [0u8; 65];
            let n = dev.get_feature_report(&mut buf).map_err(io)?;
            // hidapi returns the report id byte first when id 0 is used on Windows.
            let data = if n > 64 { &buf[1..n] } else { &buf[..n] };
            let take = data.len().min(64);
            response[total..total + take].copy_from_slice(&data[..take]);
            total += take;
            std::thread::sleep(FEATURE_GAP);
        }
        Ok(total)
    }
}
