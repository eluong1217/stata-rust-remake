use std::sync::Arc;

use arrow_array::{Float64Array, Int8Array, StringArray};
use opendo_commands::{
    register_generation, register_reshape, register_structural, DataState, Registry,
};
use opendo_data::{NumericColumn, StorageType};
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn run(state: &mut DataState, line: &str) -> Result<(), (i32, String)> {
    let mut registry = Registry::new();
    register_reshape(&mut registry);
    register_generation(&mut registry);
    register_structural(&mut registry);
    registry
        .execute(line, state, Context::default())
        .map_err(|e| (e.rc, e.message))
}

fn run_ok(state: &mut DataState, line: &str) -> TestResult {
    run(state, line).map_err(|e| format!("r({}) {}", e.0, e.1).into())
}

fn wide_state() -> Result<DataState, Box<dyn std::error::Error>> {
    let mut state = DataState::new();
    let data = &mut state.data;
    data.add_variable(
        "id",
        StorageType::Byte,
        Arc::new(Int8Array::from(vec![2, 1])),
    )?;
    data.add_variable(
        "sex",
        StorageType::Str(1),
        Arc::new(StringArray::from(vec!["f", "m"])),
    )?;
    data.add_variable(
        "inc1",
        StorageType::Double,
        Arc::new(Float64Array::from(vec![20.0, 10.0])),
    )?;
    data.add_variable(
        "inc2",
        StorageType::Double,
        Arc::new(Float64Array::from(vec![None, Some(11.0)])),
    )?;
    Ok(state)
}

fn numbers(state: &DataState, name: &str) -> Result<Vec<Option<f64>>, Box<dyn std::error::Error>> {
    let array = state.data.column(name)?;
    let column = NumericColumn::new(array.as_ref()).ok_or("not numeric")?;
    Ok(column.values().map(|value| value.as_number()).collect())
}

fn names(state: &DataState) -> Vec<&str> {
    state.data.variable_names().collect()
}

#[test]
fn long_stacks_sorted_by_i_then_j() -> TestResult {
    let mut state = wide_state()?;
    run_ok(&mut state, "reshape long inc, i(id) j(year)")?;
    assert_eq!(names(&state), ["id", "year", "sex", "inc"]);
    assert_eq!(state.data.n_obs(), 4);
    assert_eq!(
        numbers(&state, "id")?,
        [Some(1.0), Some(1.0), Some(2.0), Some(2.0)]
    );
    assert_eq!(
        numbers(&state, "year")?,
        [Some(1.0), Some(2.0), Some(1.0), Some(2.0)]
    );
    assert_eq!(
        numbers(&state, "inc")?,
        [Some(10.0), Some(11.0), Some(20.0), None]
    );
    assert_eq!(state.data.sorted_by(), ["id", "year"]);
    Ok(())
}

#[test]
fn long_prints_summary() -> TestResult {
    let mut state = wide_state()?;
    run_ok(&mut state, "reshape long inc, i(id) j(year)")?;
    let lines: Vec<&str> = state.output.lines().collect();
    assert_eq!(lines[0], "(note: j = 1 2)");
    assert_eq!(
        lines[2],
        "Data                               wide   ->   long"
    );
    assert_eq!(
        lines[4],
        "Number of obs.                        2   ->       4"
    );
    assert_eq!(
        lines[6],
        "j variable (2 values)                     ->   year"
    );
    assert_eq!(
        lines[8],
        "                              inc1 inc2   ->   inc"
    );
    Ok(())
}

#[test]
fn round_trip_restores_wide() -> TestResult {
    let mut state = wide_state()?;
    run_ok(&mut state, "reshape long inc, i(id) j(year)")?;
    run_ok(&mut state, "reshape wide inc, i(id) j(year)")?;
    assert_eq!(names(&state), ["id", "inc1", "inc2", "sex"]);
    assert_eq!(numbers(&state, "id")?, [Some(1.0), Some(2.0)]);
    assert_eq!(numbers(&state, "inc1")?, [Some(10.0), Some(20.0)]);
    assert_eq!(numbers(&state, "inc2")?, [Some(11.0), None]);
    assert_eq!(state.data.sorted_by(), ["id"]);
    Ok(())
}

#[test]
fn string_j() -> TestResult {
    let mut state = wide_state()?;
    run_ok(&mut state, "rename inc1 incA")?;
    run_ok(&mut state, "reshape long inc, i(id) j(period) string")?;
    assert_eq!(state.data.storage_type("period")?, StorageType::Str(1));
    assert_eq!(state.data.n_obs(), 4);
    Ok(())
}

#[test]
fn wide_names_with_placeholder() -> TestResult {
    let mut state = wide_state()?;
    run_ok(&mut state, "reshape long inc, i(id) j(year)")?;
    run_ok(&mut state, "reshape wide inc@, i(id) j(year)")?;
    assert_eq!(names(&state), ["id", "inc1", "inc2", "sex"]);
    Ok(())
}

#[test]
fn long_rejects_non_unique_i() -> TestResult {
    let mut state = wide_state()?;
    run_ok(&mut state, "replace id = 1")?;
    let error = run(&mut state, "reshape long inc, i(id) j(year)").err();
    assert_eq!(
        error,
        Some((
            9,
            "variable id does not uniquely identify the observations".to_string()
        ))
    );
    assert_eq!(state.data.n_obs(), 2);
    Ok(())
}

#[test]
fn wide_rejects_duplicate_j_within_i() -> TestResult {
    let mut state = wide_state()?;
    run_ok(&mut state, "reshape long inc, i(id) j(year)")?;
    run_ok(&mut state, "replace year = 1")?;
    let error = run(&mut state, "reshape wide inc, i(id) j(year)").err();
    assert_eq!(
        error,
        Some((
            9,
            "values of variable year not unique within id".to_string()
        ))
    );
    Ok(())
}

#[test]
fn wide_rejects_non_constant_variable() -> TestResult {
    let mut state = wide_state()?;
    run_ok(&mut state, "reshape long inc, i(id) j(year)")?;
    run_ok(&mut state, "replace sex = \"x\" in 1")?;
    let error = run(&mut state, "reshape wide inc, i(id) j(year)").err();
    assert_eq!(
        error,
        Some((9, "variable sex not constant within id".to_string()))
    );
    Ok(())
}

#[test]
fn missing_stub_and_bad_direction() -> TestResult {
    let mut state = wide_state()?;
    assert_eq!(
        run(&mut state, "reshape long zzz, i(id) j(year)")
            .err()
            .map(|e| e.0),
        Some(111)
    );
    assert_eq!(
        run(&mut state, "reshape sideways inc, i(id) j(year)")
            .err()
            .map(|e| e.0),
        Some(198)
    );
    assert_eq!(
        run(&mut state, "reshape long inc, j(year)")
            .err()
            .map(|e| e.0),
        Some(100)
    );
    Ok(())
}
