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
    fn write_feature(&mut self, report: &[u8; 65]) -> Result<(), TransportError>;
    fn write_output(&mut self, report: &[u8; 4097]) -> Result<(), TransportError>;
    fn read_input(&mut self) -> Result<[u8; 4], TransportError>;

    fn feature_read(
        &mut self,
        _request: &[u8; 65],
        _response: &mut [u8],
    ) -> Result<usize, TransportError> {
        Err(TransportError::Unsupported)
    }
}
