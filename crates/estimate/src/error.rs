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
    #[error("negative weights encountered")]
    NegativeWeight,
    #[error("fweights must be integers")]
    NonIntegerFrequencyWeight,
    #[error("only one cluster")]
    TooFewClusters,
    #[error("outcome does not vary")]
    OutcomeDoesNotVary,
    #[error("outcome predicts data perfectly")]
    PerfectPrediction,
    #[error("convergence not achieved")]
    ConvergenceNotAchieved,
}

impl EstimateError {
    pub fn r_code(&self) -> u32 {
        match self {
            EstimateError::NoObservations => 2000,
            EstimateError::InsufficientObservations => 2001,
            EstimateError::LengthMismatch => 198,
            EstimateError::MissingValue => 416,
            EstimateError::NegativeWeight => 402,
            EstimateError::NonIntegerFrequencyWeight => 401,
            EstimateError::TooFewClusters => 499,
            EstimateError::OutcomeDoesNotVary => 2000,
            EstimateError::PerfectPrediction => 2000,
            EstimateError::ConvergenceNotAchieved => 430,
        }
    }
}
