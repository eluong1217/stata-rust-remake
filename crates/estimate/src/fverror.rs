use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub enum FvError {
    #[error("invalid factor-variable specification: {0}")]
    Syntax(String),
    #[error("variable {0} not found")]
    NotFound(String),
    #[error("time variable not set")]
    NotTsset,
    #[error("repeated time values in sample")]
    RepeatedTime,
    #[error("factor variables may contain only integers between 0 and 32,740")]
    BadFactorValue,
    #[error("variables have different numbers of observations")]
    LengthMismatch,
}

impl FvError {
    pub fn r_code(&self) -> u32 {
        match self {
            FvError::Syntax(_) | FvError::LengthMismatch => 198,
            FvError::NotFound(_) | FvError::NotTsset => 111,
            FvError::RepeatedTime => 451,
            FvError::BadFactorValue => 452,
        }
    }
}
