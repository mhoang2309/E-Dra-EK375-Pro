#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    Io(String),
    Timeout,
    Unsupported,
}

impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(message) => write!(f, "I/O error: {message}"),
            Self::Timeout => write!(f, "operation timed out"),
            Self::Unsupported => write!(f, "operation is not supported by this transport"),
        }
    }
}

impl std::error::Error for TransportError {}

pub trait Transport {
    /// Verified feature write (the original's `0x456E40(.., verify=1)`).
    fn write_feature(&mut self, report: &[u8; 65]) -> Result<(), TransportError>;

    /// Feature write *without* the verify GET: `Sleep(before_ms)`, SetFeature, `Sleep(after_ms)`.
    /// The original uses it for effect records (`0x456E40(.., verify=0)`) and for table chunks
    /// (bulk branch of `0x456E40`, `0x4570D0`). Defaults to [`Transport::write_feature`].
    fn write_feature_unverified(
        &mut self,
        report: &[u8; 65],
        before_ms: u32,
        after_ms: u32,
    ) -> Result<(), TransportError> {
        let _ = (before_ms, after_ms);
        self.write_feature(report)
    }
    /// Verified write with an explicit `Sleep` (`0x456E40`'s 5th argument): the `0x20` builders
    /// pass 5 ms, the configuration commands `[this+0x850]` (~10 ms). Defaults to
    /// [`Transport::write_feature`].
    fn write_feature_delay(&mut self, report: &[u8; 65], delay_ms: u32) -> Result<(), TransportError> {
        let _ = delay_ms;
        self.write_feature(report)
    }
    fn write_output(&mut self, report: &[u8; 4097]) -> Result<(), TransportError>;

    /// Output report followed by the original's acknowledgement wait (`0x4571F0` -> `0x4588B0`:
    /// overlapped `ReadFile` of one input report on the same handle, `WaitForSingleObject`
    /// up to `timeout_ms`; a timeout is not an error). Defaults to [`Transport::write_output`].
    fn write_output_acked(&mut self, report: &[u8; 4097], timeout_ms: u32) -> Result<(), TransportError> {
        let _ = timeout_ms;
        self.write_output(report)
    }
    fn read_input(&mut self) -> Result<[u8; 4], TransportError>;

    fn feature_read(
        &mut self,
        _request: &[u8; 65],
        _response: &mut [u8],
    ) -> Result<usize, TransportError> {
        Err(TransportError::Unsupported)
    }
}
