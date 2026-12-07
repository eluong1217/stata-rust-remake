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

fn run_in_temp(
    name: &str,
    body: &str,
) -> (std::path::PathBuf, String, Result<(), opendo_lang::DoError>) {
    let dir = std::env::temp_dir().join(format!("opendo_log_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let do_file = dir.join("t.do");
    std::fs::write(&do_file, format!("cd \"{}\"\n{body}", dir.display())).unwrap();
    let (output, result) = run_do(&do_file);
    (dir, output, result)
}

#[test]
fn log_captures_commands_and_output_until_close() {
    let body = "clear\nset obs 3\ngenerate x = _n\nlog using t.log, replace text\ndisplay \"inside\"\nsummarize x\nlog close\ndisplay \"after\"\n";
    let (dir, _, result) = run_in_temp("basic", body);
    assert_eq!(result, Ok(()));
    let log = std::fs::read_to_string(dir.join("t.log")).unwrap();
    assert!(log.contains("log type:  text"), "{log}");
    assert!(log.contains(". display \"inside\"\ninside\n"), "{log}");
    assert!(log.contains(". summarize x\n"), "{log}");
    assert!(log.contains(". log close\n"), "{log}");
    assert!(log.contains("closed on:"), "{log}");
    assert!(!log.contains("after"), "{log}");
    assert!(!log.contains("log using"), "{log}");
}

#[test]
fn log_existing_file_and_missing_log_fail() {
    let body = "log using t.log, text\nlog close\ncapture log using t.log, text\ndisplay _rc\ncapture log close\ndisplay _rc\nlog using t.log, replace text\nlog close\n";
    let (dir, output, result) = run_in_temp("modes", body);
    assert_eq!(result, Ok(()));
    assert!(output.contains("\n602\n"), "{output}");
    assert!(output.contains("\n606\n"), "{output}");
    let log = std::fs::read_to_string(dir.join("t.log")).unwrap();
    assert_eq!(log.matches("opened on").count(), 1);
}

#[test]
fn log_append_keeps_earlier_content() {
    let body = "log using t.log, text\ndisplay \"one\"\nlog close\nlog using t.log, append text\ndisplay \"two\"\nlog close\n";
    let (dir, _, result) = run_in_temp("append", body);
    assert_eq!(result, Ok(()));
    let log = std::fs::read_to_string(dir.join("t.log")).unwrap();
    assert!(log.contains("one") && log.contains("two"), "{log}");
    assert_eq!(log.matches("opened on").count(), 2);
}

#[test]
fn prefixed_commands_echo_full_line_and_quiet_do_echoes_nothing() {
    let body = "clear\nset obs 2\ngenerate x = _n\nlog using t.log, replace text\ncapture drop nosuchvar\nquietly summarize x\ncapture noisily display 1\nlog close\nquietly do inner.do\n";
    let dir = std::env::temp_dir().join(format!("opendo_echo_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("inner.do"), "display \"inner\"\n").unwrap();
    let do_file = dir.join("t.do");
    std::fs::write(&do_file, format!("cd \"{}\"\n{body}", dir.display())).unwrap();
    let (output, result) = run_do(&do_file);
    assert_eq!(result, Ok(()));
    let log = std::fs::read_to_string(dir.join("t.log")).unwrap();
    for text in [&output, &log] {
        assert!(
            text.contains(
                ". capture drop nosuchvar\n. quietly summarize x\n. capture noisily display 1\n1\n"
            ),
            "{text}"
        );
    }
    assert!(!output.contains("inner"), "{output}");
}
