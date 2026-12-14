mod describe;
mod error;
mod export;
mod guard;
mod list;
mod mcp;
mod results_json;
mod snapshots;

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use opendo_data::{dataset_from_dta, Dataset};
use opendo_dta::read_dta;
use opendo_lang::{run_source, DoError, Session};
use opendo_output::LoggedFrontend;

pub use describe::describe;
pub use error::CliError;
pub use export::{export, ExportFormat};
pub use guard::McpConfig;
pub use list::list;
pub use mcp::McpServer;

pub struct Loaded {
    pub dataset: Dataset,
    pub timestamp: String,
}

pub fn load(path: &Path) -> Result<Loaded, CliError> {
    let dta = read_dta(&mut BufReader::new(File::open(path)?))?;
    Ok(Loaded {
        dataset: dataset_from_dta(&dta)?,
        timestamp: dta.timestamp,
    })
}

fn usage() -> CliError {
    CliError::Usage(
        "usage: opendo describe FILE | list FILE [--rows N] | export FILE --to csv|parquet [--out PATH] | run FILE.do | mcp [--root DIR] [--read-only] [--time-limit SECS] [--max-snapshots N]"
            .to_string(),
    )
}

pub fn run_do(path: &Path) -> (String, Result<(), DoError>) {
    let Ok(source) = std::fs::read_to_string(path) else {
        let file = path.display().to_string();
        return (
            String::new(),
            Err(DoError {
                message: format!("file {file} not found"),
                file,
                line: 0,
                rc: 601,
            }),
        );
    };
    let mut frontend = LoggedFrontend::default();
    let result = run_source(
        &mut Session::default(),
        &path.display().to_string(),
        &source,
        &mut frontend,
    );
    (std::mem::take(&mut frontend.state.output), result)
}

pub fn run(args: &[String]) -> Result<String, CliError> {
    let (command, rest) = args.split_first().ok_or_else(usage)?;
    let (file, options) = rest.split_first().ok_or_else(usage)?;
    let path = Path::new(file);
    match (command.as_str(), options) {
        ("describe", []) => {
            let loaded = load(path)?;
            Ok(describe(file, &loaded.dataset, &loaded.timestamp))
        }
        ("list", []) => Ok(list(&load(path)?.dataset, None)),
        ("list", [flag, rows]) if flag == "--rows" => {
            let rows = rows.parse().map_err(|_| usage())?;
            Ok(list(&load(path)?.dataset, Some(rows)))
        }
        ("export", [flag, format, rest @ ..]) if flag == "--to" => {
            let format = ExportFormat::parse(format).ok_or_else(usage)?;
            let out = match rest {
                [] => path.with_extension(format.extension()),
                [flag, out] if flag == "--out" => out.into(),
                _ => return Err(usage()),
            };
            export(&load(path)?.dataset, format, &out)?;
            Ok(format!("file {} saved\n", out.display()))
        }
        _ => Err(usage()),
    }
}
