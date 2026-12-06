use std::error::Error;
use std::path::Path;

use opendo_estimate::Frontend;
use opendo_lang::{run_source, Session};

type TestResult = Result<(), Box<dyn Error>>;

fn printed(text: &str) -> Vec<&str> {
    text.lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty() && !line.starts_with('.'))
        .collect()
}

fn replay(case: &str, first_call: &str) -> TestResult {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus")
        .join(case);
    let source = std::fs::read_to_string(dir.join("case.do"))?;
    let log = std::fs::read_to_string(dir.join("expected.log"))?;
    let mut frontend = Frontend::default();
    run_source(&mut Session::default(), "case.do", &source, &mut frontend)?;
    let want = log
        .split_once(first_call)
        .and_then(|(_, rest)| rest.split_once("end of do-file"))
        .map(|(body, _)| printed(body))
        .ok_or("log layout changed")?;
    assert_eq!(printed(&frontend.state.output), want);
    Ok(())
}

#[test]
fn pkg_tabmiss_corpus_case() -> TestResult {
    replay("pkg_tabmiss", ". tabmiss x\n")
}

#[test]
fn pkg_winsorize_corpus_case() -> TestResult {
    replay("pkg_winsorize", ". winsorize x, gen(xw) cut(4)\n")
}
