use opendo_data::{DataError, MissingError};
use opendo_lang::VarlistError;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EvalError {
    #[error("type mismatch")]
    TypeMismatch,
    #[error("unknown function {0}()")]
    UnknownFunction(String),
    #[error("{0}() called with the wrong number of arguments")]
    WrongArgumentCount(String),
    #[error(transparent)]
    Varlist(#[from] VarlistError),
    #[error(transparent)]
    Data(#[from] DataError),
    #[error(transparent)]
    Storage(#[from] MissingError),
}

impl EvalError {
    pub fn return_code(&self) -> u16 {
        match self {
            EvalError::TypeMismatch | EvalError::Storage(_) => 109,
            EvalError::UnknownFunction(_) => 133,
            EvalError::WrongArgumentCount(_) => 198,
            EvalError::Varlist(error) => error.return_code(),
            EvalError::Data(error) => error.return_code(),
        }
    }
}
