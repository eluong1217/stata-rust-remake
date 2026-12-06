use std::path::{Path, PathBuf};

use opendo_cli::run_do;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/run_basic")
        .join(name)
}

#[test]
fn run_do_matches_recorded_output() {
    let dta = std::env::temp_dir().join("opendo_run_basic_cli.dta");
    let do_file = std::env::temp_dir().join("opendo_run_basic_cli.do");
    let source = std::fs::read_to_string(fixture("input.do"))
        .unwrap()
        .replace("{DTA}", &dta.display().to_string())
        .replace("{CSV}", &fixture("data.csv").display().to_string());
    std::fs::write(&do_file, source).unwrap();
    let (output, result) = run_do(&do_file);
    assert_eq!(result, Ok(()));
    let normalized = output
        .replace(&dta.display().to_string(), "{DTA}")
        .replace(&fixture("data.csv").display().to_string(), "{CSV}");
    let expected = std::fs::read_to_string(fixture("expected.txt")).unwrap();
    assert_eq!(normalized, expected);
}

#[test]
fn run_do_missing_file_is_r601() {
    let (_, result) = run_do(Path::new("/nonexistent/none.do"));
    assert_eq!(result.unwrap_err().rc, 601);
}
