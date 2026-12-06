use std::error::Error;
use std::path::Path;
use std::sync::Arc;

use arrow_array::{Float64Array, StringArray};
use opendo_commands::{DataState, Registry};
use opendo_data::{dataset_from_dta, StorageType};
use opendo_dta::read_dta;
use opendo_estimate::{register_regress, EStore};
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn Error>>;

fn registry() -> Registry<DataState> {
    let mut registry = Registry::new();
    register_regress(&mut registry);
    registry
}

fn state() -> Result<DataState, Box<dyn Error>> {
    let mut state = DataState::new();
    let columns = [
        (
            "y",
            vec![
                Some(2.0),
                Some(4.0),
                Some(5.0),
                Some(4.0),
                Some(5.0),
                Some(9.0),
            ],
        ),
        (
            "x",
            vec![Some(1.0), Some(2.0), Some(3.0), Some(4.0), Some(5.0), None],
        ),
        (
            "z",
            vec![
                Some(1.0),
                Some(0.0),
                Some(1.0),
                Some(0.0),
                Some(1.0),
                Some(1.0),
            ],
        ),
    ];
    for (name, values) in columns {
        state.data.add_variable(
            name,
            StorageType::Double,
            Arc::new(Float64Array::from(values)),
        )?;
    }
    state.data.add_variable(
        "s",
        StorageType::Str(1),
        Arc::new(StringArray::from(vec!["a"; 6])),
    )?;
    Ok(state)
}

fn store(state: &DataState) -> Result<&EStore, Box<dyn Error>> {
    state
        .estimates
        .as_ref()
        .and_then(|boxed| boxed.downcast_ref::<EStore>())
        .ok_or_else(|| "no estimates".into())
}

fn run(text: &str, state: &mut DataState) -> Result<(), opendo_lang::StataError> {
    registry().execute(text, state, Context::default())
}

#[test]
fn listwise_deletion_and_estimates() -> TestResult {
    let mut state = state()?;
    run("regress y x", &mut state)?;
    let e = store(&state)?;
    assert_eq!(e.scalars["N"], 5.0);
    assert!((e.b[0] - 0.6).abs() < 1e-9 && (e.b[1] - 2.2).abs() < 1e-9);
    assert_eq!(e.names, ["x", "_cons"]);
    assert_eq!(e.macros["depvar"], "y");
    Ok(())
}

#[test]
fn prints_header_and_table() -> TestResult {
    let mut state = state()?;
    run("regress y x", &mut state)?;
    let lines: Vec<&str> = state.output.lines().collect();
    assert!(lines[0].contains("Source") && lines[0].ends_with("Number of obs =       5"));
    assert!(lines[5].starts_with("       Total |") && lines[5].contains("Root MSE"));
    assert!(lines[2].contains("Model |") && lines[2].contains("Prob > F"));
    assert!(lines.iter().any(|l| l.contains("_cons")));
    assert!(lines.iter().any(|l| l.contains("[95% Conf. Interval]")));
    Ok(())
}

#[test]
fn options_if_in_and_noconstant() -> TestResult {
    let mut state = state()?;
    run("regress y x z if z == 1 in 1/6, level(90)", &mut state)?;
    assert!(state.output.contains("[90% Conf. Interval]"));
    state.output.clear();
    run("regress y x, noconstant", &mut state)?;
    let e = store(&state)?;
    assert_eq!(e.names, ["x"]);
    assert_eq!(e.scalars["df_m"], 1.0);
    run("reg y x", &mut state)?;
    Ok(())
}

#[test]
fn quiet_stores_without_printing() -> TestResult {
    let mut state = state()?;
    let context = Context {
        quiet: true,
        ..Context::default()
    };
    registry().execute("regress y x", &mut state, context)?;
    assert!(state.output.is_empty());
    assert!(state.estimates.is_some());
    Ok(())
}

#[test]
fn errors_use_stata_codes() -> TestResult {
    let mut state = state()?;
    let code = |text: &str, state: &mut DataState| run(text, state).map_err(|e| e.rc);
    assert_eq!(code("regress", &mut state), Err(100));
    assert_eq!(code("regress y nope", &mut state), Err(111));
    assert_eq!(code("regress y s", &mut state), Err(109));
    assert_eq!(code("regress y x, level(5)", &mut state), Err(198));
    assert_eq!(code("regress y x, robust", &mut state), Err(198));
    assert_eq!(code("regress y x if x > 100", &mut state), Err(2000));
    assert!(state.estimates.is_none());
    Ok(())
}

fn replay_corpus(case: &str, setup: &[&str], commands: &[&str]) -> TestResult {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../tests/corpus/{case}"));
    let log = std::fs::read_to_string(dir.join("expected.log"))?;
    let input = std::fs::read(dir.join("input.dta"))?;
    if log.starts_with("NEEDS_STATA_OUTPUT") || input.starts_with(b"NEEDS_STATA_OUTPUT") {
        return Ok(());
    }
    let mut reader = std::io::Cursor::new(input);
    let mut state = DataState::new();
    state.data = dataset_from_dta(&read_dta(&mut reader)?)?;
    let mut expected: Vec<Vec<String>> = Vec::new();
    for line in log.lines() {
        if line.starts_with(". regress") {
            expected.push(Vec::new());
        } else if let Some(block) = expected.last_mut() {
            if !line.trim().is_empty()
                && !line.starts_with(". ")
                && !line.starts_with("file ")
                && !line.starts_with("end of")
            {
                block.push(line.trim_end().to_string());
            }
        }
    }
    for command in setup {
        run(command, &mut state)?;
    }
    for (command, want) in commands.iter().zip(expected) {
        state.output.clear();
        run(command, &mut state)?;
        let got: Vec<String> = state
            .output
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.trim_end().to_string())
            .collect();
        assert_eq!(got, want, "output of `{command}`");
    }
    Ok(())
}

#[test]
fn regress_basic_corpus_case() -> TestResult {
    replay_corpus(
        "regress_basic",
        &[],
        &["regress y x", "regress y x z, noconstant"],
    )
}

#[test]
fn factor_variables_ts_corpus_case() -> TestResult {
    replay_corpus(
        "factor_variables_ts",
        &["tsset t"],
        &["regress y i.g##c.x L.x D.x", "regress y ib2.g#c.x"],
    )
}
