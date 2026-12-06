use std::path::PathBuf;

use opendo_data::Dataset;

#[derive(Debug, Default)]
pub struct DataState {
    pub data: Dataset,
    pub output: String,
    pub changed: bool,
    pub directory: Option<PathBuf>,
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
