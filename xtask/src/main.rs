mod bench;
mod corpus;
mod frequency;
mod layers;
mod scorecard;

use std::path::PathBuf;
use std::process::ExitCode;

fn workspace_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .map(PathBuf::from)
        .unwrap_or(manifest_dir)
}

fn main() -> ExitCode {
    let task = std::env::args().nth(1);
    match task.as_deref() {
        Some("check-layers") => run_check_layers(),
        Some("corpus") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            ExitCode::from(corpus::run(&args) as u8)
        }
        Some("bench") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            match bench::run(&args, &workspace_root()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("error: {error}");
                    ExitCode::FAILURE
                }
            }
        }
        Some("scorecard") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            ExitCode::from(scorecard::run(&args) as u8)
        }
        Some("frequency") => {
            let args: Vec<String> = std::env::args().skip(2).collect();
            ExitCode::from(frequency::run(&args) as u8)
        }
        _ => {
            eprintln!("usage: cargo xtask <bench|check-layers|corpus|frequency|scorecard>");
            ExitCode::from(2)
        }
    }
}

fn run_check_layers() -> ExitCode {
    match layers::check_workspace(&workspace_root()) {
        Ok(violations) if violations.is_empty() => {
            println!("layering ok");
            ExitCode::SUCCESS
        }
        Ok(violations) => {
            for violation in &violations {
                eprintln!("error: {violation}");
            }
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
