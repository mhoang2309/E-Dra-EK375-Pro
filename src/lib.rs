pub mod device;
#[cfg(feature = "hid")]
pub mod hid;
pub mod keymap;
pub mod lighting;
pub mod perkey;
pub mod protocol;
pub mod transport;

pub use device::{Device, DeviceError};
#[allow(deprecated)]
pub use protocol::{
    Command, CommandReport, KeyEntry, LightingEffect, ProtocolError, TimeFields, CMD_MARKER,
    FEATURE_REPORT_LEN, MAX_FEATURE_PAYLOAD, OUTPUT_REPORT_LEN,
};
pub use transport::{Transport, TransportError};
