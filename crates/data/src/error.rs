use thiserror::Error;

use crate::storage::StorageType;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum DataError {
    #[error("{0} invalid name")]
    InvalidName(String),
    #[error("variable {0} already defined")]
    DuplicateName(String),
    #[error("variable {0} not found")]
    VariableNotFound(String),
    #[error("invalid storage type {0}")]
    InvalidStorageType(String),
    #[error("variable {name} has {actual} observations; dataset has {expected}")]
    LengthMismatch {
        name: String,
        expected: usize,
        actual: usize,
    },
    #[error("variable {name} data does not match storage type {storage_type}")]
    TypeMismatch {
        name: String,
        storage_type: StorageType,
    },
    #[error("internal error: {0}")]
    Internal(String),
}

impl DataError {
    pub fn return_code(&self) -> u16 {
        match self {
            DataError::InvalidName(_) => 198,
            DataError::DuplicateName(_) => 110,
            DataError::VariableNotFound(_) => 111,
            DataError::InvalidStorageType(_) => 198,
            DataError::LengthMismatch { .. } => 459,
            DataError::TypeMismatch { .. } => 109,
            DataError::Internal(_) => 198,
        }
    }
}
