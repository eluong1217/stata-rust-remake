use std::path::PathBuf;

use opendo_data::Dataset;

use crate::results::Results;

#[derive(Debug, Default)]
pub struct DataState {
    pub data: Dataset,
    pub output: String,
    pub changed: bool,
    pub directory: Option<PathBuf>,
    pub source: Option<String>,
    pub timestamp: String,
    pub results: Results,
}

impl DataState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn print(&mut self, line: &str) {
        self.output.push_str(line);
        self.output.push('\n');
    }
}
