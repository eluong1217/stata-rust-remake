use std::any::Any;
use std::collections::BTreeMap;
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
    pub estimates: Option<Box<dyn Any>>,
    pub stored_estimates: BTreeMap<String, Box<dyn Any>>,
    pub settings: BTreeMap<String, String>,
    pub new_locals: Vec<(String, String)>,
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
