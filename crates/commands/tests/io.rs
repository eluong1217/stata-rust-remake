use std::path::PathBuf;
use std::sync::Arc;

use arrow_array::{Float64Array, Int8Array};
use opendo_commands::{register_io, register_structural, DataState, Registry};
use opendo_data::StorageType;
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn registry() -> Registry<DataState> {
    let mut registry = Registry::new();
    register_structural(&mut registry);
    register_io(&mut registry);
    registry
}

fn state(test: &str) -> Result<DataState, Box<dyn std::error::Error>> {
    let directory: PathBuf = std::env::temp_dir().join(format!("opendo-io-{test}"));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory)?;
    let mut state = DataState::new();
    state.directory = Some(directory);
    state.data.add_variable(
        "id",
        StorageType::Byte,
        Arc::new(Int8Array::from(vec![1, 2, 3])),
    )?;
    state.data.add_variable(
        "x",
        StorageType::Double,
        Arc::new(Float64Array::from(vec![Some(1.5), None, Some(3.0)])),
    )?;
    Ok(state)
}

fn run(state: &mut DataState, line: &str) -> Result<(), opendo_lang::StataError> {
    registry().execute(line, state, Context::default())
}

fn rc(state: &mut DataState, line: &str) -> Option<i32> {
    run(state, line).err().map(|e| e.rc)
}

#[test]
fn save_adds_extension_and_reports() -> TestResult {
    let mut state = state("save")?;
    run(&mut state, "save a")?;
    assert_eq!(state.output, "file a.dta saved\n");
    assert_eq!(rc(&mut state, "save a"), Some(602));
    run(&mut state, "save a, replace")?;
    Ok(())
}

#[test]
fn quietly_suppresses_save_message() -> TestResult {
    let mut state = state("quiet")?;
    registry().execute(
        "save a",
        &mut state,
        Context {
            quiet: true,
            ..Context::default()
        },
    )?;
    assert!(state.output.is_empty());
    Ok(())
}

#[test]
fn use_round_trips_and_filters() -> TestResult {
    let mut state = state("use")?;
    run(&mut state, "save a")?;
    run(&mut state, "use a, clear")?;
    assert_eq!(state.data.n_obs(), 3);
    run(&mut state, "use id if id > 1 using a, clear")?;
    assert_eq!(state.data.n_obs(), 2);
    assert_eq!(state.data.variable_names().collect::<Vec<_>>(), ["id"]);
    run(&mut state, "use in 1/1 using a.dta, clear")?;
    assert_eq!(state.data.n_obs(), 1);
    assert_eq!(state.data.n_vars(), 2);
    Ok(())
}

#[test]
fn use_refuses_to_discard_changes() -> TestResult {
    let mut state = state("changed")?;
    run(&mut state, "save a")?;
    run(&mut state, "drop x")?;
    assert_eq!(rc(&mut state, "use a"), Some(4));
    run(&mut state, "use a, clear")?;
    run(&mut state, "use a")?;
    assert_eq!(state.data.n_vars(), 2);
    Ok(())
}

#[test]
fn use_missing_or_bad_file() -> TestResult {
    let mut state = state("missing")?;
    assert_eq!(rc(&mut state, "use nothere, clear"), Some(601));
    std::fs::write(
        state.directory.clone().ok_or("dir")?.join("bad.dta"),
        b"junk",
    )?;
    assert_eq!(rc(&mut state, "use bad, clear"), Some(610));
    Ok(())
}
