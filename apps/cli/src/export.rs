use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use opendo_data::{write_csv, write_parquet, Dataset};

use crate::error::CliError;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Csv,
    Parquet,
}

impl ExportFormat {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "csv" => Some(ExportFormat::Csv),
            "parquet" => Some(ExportFormat::Parquet),
            _ => None,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Csv => "csv",
            ExportFormat::Parquet => "parquet",
        }
    }
}

pub fn export(dataset: &Dataset, format: ExportFormat, out: &Path) -> Result<(), CliError> {
    let file = BufWriter::new(File::create(out)?);
    match format {
        ExportFormat::Csv => write_csv(file, dataset)?,
        ExportFormat::Parquet => write_parquet(file, dataset)?,
    }
    Ok(())
}
