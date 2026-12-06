use opendo_data::IoError;
use opendo_dta::DtaError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum CliError {
    #[error("{0}")]
    Usage(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Dta(#[from] DtaError),
    #[error(transparent)]
    Data(#[from] IoError),
}

impl CliError {
    pub fn return_code(&self) -> u16 {
        match self {
            CliError::Usage(_) => 198,
            CliError::Io(error) if error.kind() == std::io::ErrorKind::NotFound => 601,
            CliError::Io(_) => 603,
            CliError::Dta(_) => 610,
            CliError::Data(error) => error.return_code(),
        }
    }
}
