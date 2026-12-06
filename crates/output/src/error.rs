use std::io;

use opendo_eval::EvalError;
use opendo_lang::ExprError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum OutputError {
    #[error("invalid syntax")]
    Syntax,
    #[error(transparent)]
    Expression(#[from] ExprError),
    #[error(transparent)]
    Eval(#[from] EvalError),
    #[error("invalid format {0}")]
    BadFormat(String),
    #[error("file {0} already exists")]
    LogExists(String),
    #[error("log file already open")]
    LogOpen,
    #[error("no log file open")]
    NoLog,
    #[error("file {path} could not be opened")]
    Io {
        path: String,
        #[source]
        source: io::Error,
    },
}

impl OutputError {
    pub fn return_code(&self) -> i32 {
        match self {
            OutputError::Syntax | OutputError::Expression(_) => 198,
            OutputError::Eval(error) => i32::from(error.return_code()),
            OutputError::BadFormat(_) => 120,
            OutputError::LogExists(_) => 602,
            OutputError::Io { .. } => 603,
            OutputError::LogOpen => 604,
            OutputError::NoLog => 606,
        }
    }
}
