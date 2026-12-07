use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use thiserror::Error;

const DEFAULT_ROWS: u64 = 1_000_000;

#[derive(Debug, Error)]
pub enum BenchError {
    #[error("{0}")]
    Usage(String),
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{0}")]
    Run(String),
}

struct Measurement {
    name: &'static str,
    seconds: f64,
    peak_bytes: u64,
}

pub fn run(args: &[String], root: &Path) -> Result<(), BenchError> {
    let rows = parse_rows(args)?;
    let scratch = std::env::temp_dir().join(format!("opendo-bench-{}", std::process::id()));
    fs::create_dir_all(&scratch)?;
    let result = measure_all(rows, root, &scratch);
    let _ = fs::remove_dir_all(&scratch);
    let (measurements, file_bytes) = result?;
    print_report(rows, &measurements, file_bytes);
    Ok(())
}

fn parse_rows(args: &[String]) -> Result<u64, BenchError> {
    match args {
        [] => Ok(DEFAULT_ROWS),
        [flag, value] if flag == "--rows" => value
            .parse()
            .map_err(|_| BenchError::Usage(format!("invalid row count {value}"))),
        _ => Err(BenchError::Usage(
            "usage: cargo xtask bench [--rows N]".to_string(),
        )),
    }
}

fn setup_script(rows: u64) -> String {
    format!(
        "set obs {rows}\ngenerate id = _n\ngenerate g = mod(_n, 100) + 1\n\
         generate x = mod(_n * 7919, 10007) / 10007\ngenerate y = 2 * x + mod(_n * 104729, 1009) / 1009\n"
    )
}

fn steps(file: &Path) -> Vec<(&'static str, String)> {
    let path = file.display();
    vec![
        ("sort", "sort x\n".to_string()),
        ("summarize detail", "summarize x, detail\n".to_string()),
        ("regress", "regress y x\n".to_string()),
        ("egen by", "egen m = mean(x), by(g)\n".to_string()),
        ("collapse by", "collapse (mean) x y, by(g)\n".to_string()),
        ("tabulate", "tabulate g\n".to_string()),
        (
            "save and use",
            format!("save \"{path}\", replace\nclear\nuse \"{path}\"\n"),
        ),
    ]
}

fn measure_all(
    rows: u64,
    root: &Path,
    scratch: &Path,
) -> Result<(Vec<Measurement>, u64), BenchError> {
    let binary = build_cli(root)?;
    let dta = scratch.join("bench.dta");
    let setup = setup_script(rows);
    let first = run_script(&binary, scratch, "setup", &setup)?;
    let second = run_script(&binary, scratch, "setup", &setup)?;
    let baseline = if second.0 < first.0 { second } else { first };
    let mut measurements = vec![Measurement {
        name: "setup",
        seconds: baseline.0,
        peak_bytes: baseline.1,
    }];
    for (name, body) in steps(&dta) {
        let (seconds, peak_bytes) = run_script(&binary, scratch, name, &format!("{setup}{body}"))?;
        measurements.push(Measurement {
            name,
            seconds: (seconds - baseline.0).max(0.0),
            peak_bytes,
        });
    }
    let path = dta.display();
    let copy = scratch.join("copy.dta");
    let from_file = [
        ("use only", format!("use \"{path}\"\n")),
        (
            "use then save",
            format!("use \"{path}\"\nsave \"{}\", replace\n", copy.display()),
        ),
    ];
    for (name, script) in from_file {
        let (seconds, peak_bytes) = run_script(&binary, scratch, name, &script)?;
        measurements.push(Measurement {
            name,
            seconds,
            peak_bytes,
        });
    }
    let file_bytes = fs::metadata(&dta).map(|m| m.len()).unwrap_or(0);
    Ok((measurements, file_bytes))
}

fn build_cli(root: &Path) -> Result<PathBuf, BenchError> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_string());
    let status = Command::new(cargo)
        .args(["build", "--release", "-p", "opendo-cli"])
        .current_dir(root)
        .status()?;
    if !status.success() {
        return Err(BenchError::Run("release build failed".to_string()));
    }
    Ok(root.join("target").join("release").join("opendo"))
}

fn run_script(
    binary: &Path,
    scratch: &Path,
    name: &str,
    script: &str,
) -> Result<(f64, u64), BenchError> {
    let file = scratch.join(format!("{}.do", name.replace(' ', "_")));
    fs::write(&file, script)?;
    let started = Instant::now();
    let output = timed_command(binary, &file).output()?;
    let seconds = started.elapsed().as_secs_f64();
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() || stdout.lines().any(|line| line.starts_with("r(")) {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(BenchError::Run(format!("{name} failed: {stdout}{stderr}")));
    }
    let report = String::from_utf8_lossy(&output.stderr);
    let peak = peak_bytes(&report).ok_or_else(|| {
        BenchError::Run(format!("could not read peak memory for {name}: {report}"))
    })?;
    Ok((seconds, peak))
}

#[cfg(target_os = "macos")]
fn timed_command(binary: &Path, file: &Path) -> Command {
    let mut command = Command::new("/usr/bin/time");
    command.arg("-l").arg(binary).arg("run").arg(file);
    command
}

#[cfg(not(target_os = "macos"))]
fn timed_command(binary: &Path, file: &Path) -> Command {
    let mut command = Command::new("/usr/bin/time");
    command.arg("-v").arg(binary).arg("run").arg(file);
    command
}

fn peak_bytes(report: &str) -> Option<u64> {
    report.lines().find_map(|line| {
        let line = line.trim();
        if let Some(rest) = line.strip_suffix("maximum resident set size") {
            return rest.trim().parse().ok();
        }
        let kilobytes = line.strip_prefix("Maximum resident set size (kbytes):")?;
        kilobytes.trim().parse::<u64>().ok().map(|k| k * 1024)
    })
}

fn megabytes(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn print_report(rows: u64, measurements: &[Measurement], file_bytes: u64) {
    println!("rows: {rows}");
    println!("{:<18}{:>10}{:>14}", "step", "seconds", "peak RSS MB");
    for m in measurements {
        println!(
            "{:<18}{:>10.2}{:>14.0}",
            m.name,
            m.seconds,
            megabytes(m.peak_bytes)
        );
    }
    println!(".dta size MB: {:.0}", megabytes(file_bytes));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_row_flag() {
        assert_eq!(parse_rows(&[]).unwrap(), DEFAULT_ROWS);
        let args = ["--rows".to_string(), "250".to_string()];
        assert_eq!(parse_rows(&args).unwrap(), 250);
        assert!(parse_rows(&["--rows".to_string()]).is_err());
    }

    #[test]
    fn reads_peak_from_both_time_formats() {
        assert_eq!(
            peak_bytes("  1.0 real\n  1234  maximum resident set size\n"),
            Some(1234)
        );
        assert_eq!(
            peak_bytes("\tMaximum resident set size (kbytes): 10\n"),
            Some(10240)
        );
        assert_eq!(peak_bytes("nothing"), None);
    }
}
