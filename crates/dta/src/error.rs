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
    #[error("cannot write .dta format {0}; the writer supports 117, 118 and 119")]
    UnsupportedWriteRelease(u16),
    #[error("{0} observations with no variables is not a plausible .dta file")]
    ImplausibleObservationCount(u64),
    #[error("{0} observations do not fit in this .dta format")]
    TooManyObservations(usize),
    #[error("{0:?} has characters outside Latin-1, which this .dta format requires")]
    UnencodableText(String),
    #[error("{0} variables do not fit in this .dta format")]
    TooManyVariables(usize),
    #[error("{text:?} needs more than {max} bytes")]
    TextTooLong { text: String, max: usize },
    #[error("timestamp {0:?} must be empty or 17 bytes")]
    InvalidTimestamp(String),
    #[error("observation {observation} has {found} values; expected one per variable")]
    RowWidth { observation: usize, found: usize },
    #[error("value of {variable} in observation {observation} cannot be stored in its type")]
    InvalidCell {
        variable: String,
        observation: usize,
    },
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
