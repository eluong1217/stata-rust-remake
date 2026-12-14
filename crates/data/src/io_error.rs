use std::io;

use arrow_schema::ArrowError;
use opendo_dta::DtaError;
use parquet::errors::ParquetError;
use thiserror::Error;

use crate::error::DataError;
use crate::missing::MissingError;

#[derive(Debug, Error)]
pub enum IoError {
    #[error(transparent)]
    Data(#[from] DataError),
    #[error(transparent)]
    Missing(#[from] MissingError),
    #[error(transparent)]
    Dta(#[from] DtaError),
    #[error(transparent)]
    Csv(#[from] csv::Error),
    #[error(transparent)]
    Parquet(#[from] ParquetError),
    #[error(transparent)]
    Arrow(#[from] ArrowError),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("variable {variable} observation {observation} cannot be converted")]
    Cell {
        variable: String,
        observation: usize,
    },
    #[error("{message}")]
    Message { code: u16, message: String },
    #[error("variable {0} holds binary strL data, which cannot be stored as text")]
    BinaryStrL(String),
    #[error("{0}")]
    Foreign(String),
    #[error("column {name} has unsupported type {data_type}")]
    UnsupportedColumn { name: String, data_type: String },
}

impl IoError {
    pub fn return_code(&self) -> u16 {
        match self {
            IoError::Data(error) => error.return_code(),
            IoError::Dta(_) | IoError::Foreign(_) => 610,
            IoError::Io(error) if error.kind() == io::ErrorKind::NotFound => 601,
            IoError::Io(_) => 603,
            IoError::Message { code, .. } => *code,
            IoError::Missing(_)
            | IoError::Csv(_)
            | IoError::Parquet(_)
            | IoError::Arrow(_)
            | IoError::Cell { .. }
            | IoError::BinaryStrL(_)
            | IoError::UnsupportedColumn { .. } => 198,
        }
    }
}
