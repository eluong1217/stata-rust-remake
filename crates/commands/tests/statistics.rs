use std::error::Error;
use std::fs;
use std::io::BufReader;
use std::path::Path;
use std::sync::Arc;

use arrow_array::{Float64Array, Int8Array, StringArray};
use opendo_commands::{register_statistics, DataState, Registry};
use opendo_data::{dataset_from_dta, MissingCode, StorageType};
use opendo_dta::read_dta;
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn Error>>;

fn state() -> Result<DataState, Box<dyn Error>> {
    let mut state = DataState::new();
    state.data.add_variable(
        "g",
        StorageType::Byte,
        Arc::new(Int8Array::from(vec![1, 1, 2, 2, 2])),
    )?;
    state.data.add_variable(
        "x",
        StorageType::Double,
        Arc::new(Float64Array::from(vec![1.0, 2.0, 3.0, 4.0, 6.0])),
    )?;
    state.data.add_variable(
        "s",
        StorageType::Str(1),
        Arc::new(StringArray::from(vec!["a", "b", "a", "a", "b"])),
    )?;
    Ok(state)
}

fn run(state: &mut DataState, command: &str) -> Result<Vec<String>, Box<dyn Error>> {
    let mut registry = Registry::new();
    register_statistics(&mut registry);
    let before = state.output.len();
    registry.execute(command, state, Context::default())?;
    Ok(state.output[before..]
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(str::to_string)
        .collect())
}

fn failure(state: &mut DataState, command: &str) -> i32 {
    let mut registry = Registry::new();
    register_statistics(&mut registry);
    registry
        .execute(command, state, Context::default())
        .map_or_else(|e| e.rc, |_| 0)
}

#[test]
fn summarize_prints_moments_and_zero_obs_for_strings() -> TestResult {
    let mut state = state()?;
    let lines = run(&mut state, "summarize x s if g == 2")?;
    assert_eq!(
        lines[2..],
        [
            "           x |         3    4.333333    1.527525          3          6",
            "           s |         0",
        ]
    );
    let empty = run(&mut state, "su x if g == 9")?;
    assert_eq!(empty[2..], ["           x |         0"]);
    assert_eq!(failure(&mut state, "summarize nope"), 111);
    Ok(())
}

#[test]
fn tabulate_oneway_counts_and_percentages() -> TestResult {
    let mut state = state()?;
    let lines = run(&mut state, "tabulate s")?;
    assert_eq!(
        lines,
        [
            "          s |      Freq.     Percent        Cum.",
            "------------+-----------------------------------",
            "          a |          3       60.00       60.00",
            "          b |          2       40.00      100.00",
            "------------+-----------------------------------",
            "      Total |          5      100.00",
        ]
    );
    assert_eq!(failure(&mut state, "tab"), 100);
    assert_eq!(failure(&mut state, "tab g x s"), 103);
    Ok(())
}

#[test]
fn tabulate_missing_keeps_each_missing_code_apart() -> TestResult {
    let mut state = DataState::new();
    let sentinel =
        |letter| MissingCode::from_letter(letter).map_or(f64::NAN, MissingCode::double_sentinel);
    let values = vec![
        1.0,
        MissingCode::SYSTEM.double_sentinel(),
        sentinel('a'),
        1.0,
    ];
    state.data.add_variable(
        "x",
        StorageType::Double,
        Arc::new(Float64Array::from(values)),
    )?;
    let lines = run(&mut state, "tabulate x, missing")?;
    assert_eq!(lines.len(), 7);
    assert!(lines[3].starts_with("          . |"));
    assert!(lines[4].starts_with("         .a |"));
    Ok(())
}

#[test]
fn tabulate_twoway_cross_counts() -> TestResult {
    let mut state = state()?;
    let lines = run(&mut state, "tabulate g s")?;
    assert_eq!(lines.len(), 7);
    assert_eq!(lines[3], "         1 |         1          1 |         2 ");
    assert_eq!(lines[4], "         2 |         2          1 |         3 ");
    assert_eq!(lines[6], "     Total |         3          2 |         5 ");
    Ok(())
}

#[test]
fn tabstat_one_statistic_lists_variables_as_rows() -> TestResult {
    let mut state = state()?;
    let lines = run(&mut state, "tabstat x g")?;
    assert_eq!(lines[0], "    variable |      mean");
    assert_eq!(lines[2], "           x |       3.2");
    assert_eq!(lines[3], "           g |       1.6");
    Ok(())
}

#[test]
fn tabstat_by_adds_group_blocks_and_total() -> TestResult {
    let mut state = state()?;
    let lines = run(&mut state, "tabstat x, stat(mean n) by(g)")?;
    assert_eq!(lines[0], "Summary for variables: x");
    assert_eq!(lines[1], "     by categories of: g");
    assert!(lines.iter().any(|line| line.starts_with("     1 |")));
    let total = lines.iter().position(|line| line.starts_with(" Total |"));
    assert!(total.is_some());
    assert_eq!(failure(&mut state, "tabstat x, stat(bogus)"), 198);
    Ok(())
}

#[test]
fn summarize_matches_stata_corpus_log() -> TestResult {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/example_summarize");
    let log = fs::read_to_string(dir.join("expected.log"))?;
    if log.starts_with("NEEDS_STATA_OUTPUT") {
        return Ok(());
    }
    let mut state = DataState::new();
    let mut reader = BufReader::new(fs::File::open(dir.join("input.dta"))?);
    state.data = dataset_from_dta(&read_dta(&mut reader)?)?;
    let mut expected: Vec<(String, Vec<String>)> = Vec::new();
    for line in log.lines() {
        if let Some(command) = line.strip_prefix(". summarize") {
            expected.push((format!("summarize{command}"), Vec::new()));
        } else if line.starts_with(". ") {
            expected.push((String::new(), Vec::new()));
        } else if let Some((_, output)) = expected.last_mut() {
            if !line.trim().is_empty() {
                output.push(line.trim_end().to_string());
            }
        }
    }
    let mut checked = 0;
    for (command, output) in expected.iter().filter(|(c, _)| !c.is_empty()) {
        let printed: Vec<String> = run(&mut state, command)?
            .iter()
            .map(|line| line.trim_end().to_string())
            .collect();
        assert_eq!(&printed, output, "output of `{command}`");
        checked += 1;
    }
    assert_eq!(checked, 3);
    Ok(())
}
