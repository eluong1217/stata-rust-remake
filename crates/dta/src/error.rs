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
    #[error("unrecognized variable type code {0}")]
    InvalidVariableType(u16),
    #[error("sort order refers to variable {0}, which does not exist")]
    InvalidSortOrder(u32),
    #[error("strL reference (variable {variable}, observation {observation}) has no GSO block")]
    MissingStrL { variable: u32, observation: u64 },
    #[error("unrecognized strL block type {0}; expected 129 or 130")]
    InvalidStrLType(u8),
    #[error("file ended before the .dta contents were complete")]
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
