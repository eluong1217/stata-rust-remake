use thiserror::Error;

#[derive(Debug, Error)]
pub enum DtaError {
    #[error("not a Stata .dta file: unrecognized first byte 0x{0:02x}")]
    NotDta(u8),
    #[error("unsupported .dta format {0}; supported formats are 113, 114, 115, 117, 118 and 119")]
    UnsupportedRelease(u16),
    #[error("unrecognized byte order marker {0:?}")]
    UnknownByteOrder(String),
    #[error("unsupported file type {0}; expected 1")]
    UnsupportedFileType(u8),
    #[error("malformed .dta header: expected {expected:?}, found {found:?}")]
    UnexpectedTag { expected: String, found: String },
    #[error("malformed .dta header: release {0:?} is not a number")]
    InvalidRelease(String),
    #[error("file ended before the .dta header was complete")]
    Truncated,
    #[error("I/O error while reading .dta header: {0}")]
    Io(std::io::Error),
}

impl From<std::io::Error> for DtaError {
    fn from(error: std::io::Error) -> Self {
        if error.kind() == std::io::ErrorKind::UnexpectedEof {
            DtaError::Truncated
        } else {
            DtaError::Io(error)
        }
    }
}
