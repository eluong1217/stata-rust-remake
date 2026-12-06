use std::sync::Arc;

use arrow_array::{Float64Array, Int8Array, StringArray};
use opendo_commands::{register_describe, DataState, Registry};
use opendo_data::StorageType;
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn state() -> Result<DataState, Box<dyn std::error::Error>> {
    let mut state = DataState::new();
    state.data.add_variable(
        "id",
        StorageType::Byte,
        Arc::new(Int8Array::from(vec![1, 2, 3])),
    )?;
    state.data.add_variable(
        "x",
        StorageType::Double,
        Arc::new(Float64Array::from(vec![1.5, 2.0, 3.0])),
    )?;
    state.data.add_variable(
        "s",
        StorageType::Str(3),
        Arc::new(StringArray::from(vec!["a", "bb", "ccc"])),
    )?;
    Ok(state)
}

fn run(state: &mut DataState, command: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut registry = Registry::new();
    register_describe(&mut registry);
    let before = state.output.len();
    registry.execute(command, state, Context::default())?;
    Ok(state.output[before..].lines().map(str::to_string).collect())
}

#[test]
fn list_selects_rows_and_variables() -> TestResult {
    let mut state = state()?;
    let lines = run(&mut state, "list id s if id > 1")?;
    assert_eq!(
        lines,
        [
            "     +----------+",
            "     | id     s |",
            "     |----------|",
            "  2. |  2    bb |",
            "  3. |  3   ccc |",
            "     +----------+",
        ]
    );
    Ok(())
}

#[test]
fn list_noobs_drops_observation_numbers() -> TestResult {
    let mut state = state()?;
    let lines = run(&mut state, "list x in 1, noobs")?;
    assert_eq!(
        lines,
        [
            "  +-----+",
            "  |   x |",
            "  |-----|",
            "  | 1.5 |",
            "  +-----+"
        ]
    );
    Ok(())
}

#[test]
fn describe_short_skips_the_table() -> TestResult {
    let mut state = state()?;
    state.changed = true;
    let lines = run(&mut state, "describe, short")?;
    assert_eq!(lines[1], "Contains data");
    assert_eq!(lines[2].trim_end(), "  obs:             3");
    assert_eq!(lines[4].trim_end(), " size:            36");
    assert_eq!(lines[6], "     Note:  dataset has changed since last saved");
    Ok(())
}

#[test]
fn describe_varlist_lists_only_those_variables() -> TestResult {
    let mut state = state()?;
    let lines = run(&mut state, "describe x")?;
    let rows: Vec<&String> = lines.iter().filter(|l| l.starts_with("x ")).collect();
    assert_eq!(rows.len(), 1);
    assert!(!lines.iter().any(|l| l.starts_with("id ")));
    Ok(())
}
