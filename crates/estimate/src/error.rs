use thiserror::Error;

#[derive(Debug, Error, PartialEq)]
pub enum EstimateError {
    #[error("no observations")]
    NoObservations,
    #[error("variables have different numbers of observations")]
    LengthMismatch,
    #[error("insufficient observations")]
    InsufficientObservations,
    #[error("missing value in estimation sample")]
    MissingValue,
}

impl EstimateError {
    pub fn r_code(&self) -> u32 {
        match self {
            EstimateError::NoObservations => 2000,
            EstimateError::InsufficientObservations => 2001,
            EstimateError::LengthMismatch => 198,
            EstimateError::MissingValue => 416,
        }
    }
}
