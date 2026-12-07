use std::error::Error;
use std::sync::Arc;

use arrow_array::Float64Array;
use opendo_commands::{DataState, Matrix, Registry};
use opendo_data::StorageType;
use opendo_estimate::{register_all, EStore};
use opendo_lang::{Context, StataError};

type TestResult = Result<(), Box<dyn Error>>;

const Y: [f64; 8] = [1.0, 3.0, 2.0, 5.0, 4.0, 7.0, 6.0, 9.0];
const X: [f64; 8] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.5];
const G: [f64; 8] = [1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0, 3.0];

fn setup() -> Result<(Registry<DataState>, DataState), Box<dyn Error>> {
    let mut registry = Registry::new();
    register_all(&mut registry);
    let mut state = DataState::new();
    for (name, values) in [("y", Y), ("x", X), ("g", G)] {
        state.data.add_variable(
            name,
            StorageType::Double,
            Arc::new(Float64Array::from(values.to_vec())),
        )?;
    }
    Ok((registry, state))
}

fn run(
    registry: &Registry<DataState>,
    state: &mut DataState,
    text: &str,
) -> Result<(), StataError> {
    registry.execute(text, state, Context::default())
}

fn posted<'a>(state: &'a DataState, name: &str) -> Result<&'a Matrix, Box<dyn Error>> {
    Ok(state
        .results
        .e
        .matrices
        .iter()
        .find(|(candidate, _)| candidate == name)
        .map(|(_, matrix)| matrix)
        .ok_or("matrix not posted")?)
}

fn depvar(state: &DataState) -> Option<String> {
    state
        .estimates
        .as_ref()?
        .downcast_ref::<EStore>()?
        .macros
        .get("depvar")
        .cloned()
}

#[test]
fn eststo_stores_and_restores() -> TestResult {
    let (registry, mut state) = setup()?;
    run(&registry, &mut state, "eststo m1: regress y x")?;
    run(
        &registry,
        &mut state,
        "eststo m2, title(\"Second\"): regress x y",
    )?;
    assert_eq!(depvar(&state).as_deref(), Some("x"));
    run(&registry, &mut state, "est restore m1")?;
    assert_eq!(depvar(&state).as_deref(), Some("y"));
    Ok(())
}

#[test]
fn eststo_auto_names_and_clear() -> TestResult {
    let (registry, mut state) = setup()?;
    run(&registry, &mut state, "eststo: quietly regress y x")?;
    run(&registry, &mut state, "regress x y")?;
    run(&registry, &mut state, "eststo")?;
    run(&registry, &mut state, "estimates store keep")?;
    assert!(state.stored_estimates.contains_key("est1"));
    assert!(state.stored_estimates.contains_key("est2"));
    run(&registry, &mut state, "eststo clear")?;
    assert!(!state.stored_estimates.contains_key("est1"));
    assert!(!state.stored_estimates.contains_key("est2"));
    assert!(state.stored_estimates.contains_key("keep"));
    Ok(())
}

#[test]
fn eststo_without_estimates_fails() -> TestResult {
    let (registry, mut state) = setup()?;
    let error = run(&registry, &mut state, "eststo")
        .err()
        .ok_or("no error")?;
    assert_eq!(error.rc, 301);
    Ok(())
}

#[test]
fn estpost_summarize_matches_summarize() -> TestResult {
    let (registry, mut state) = setup()?;
    run(&registry, &mut state, "summarize y")?;
    let mean_y = state.results.r.scalar("mean").cloned().ok_or("no mean")?;
    run(&registry, &mut state, "estpost summarize y x")?;
    let mean = posted(&state, "mean")?;
    assert_eq!(mean.col_names, ["y", "x"]);
    assert_eq!(opendo_commands::Value::number(mean.cells[0]), mean_y);
    assert_eq!(posted(&state, "count")?.cells, [8.0, 8.0]);
    assert!(posted(&state, "sd").is_ok());
    Ok(())
}

#[test]
fn estpost_tabstat_by_statistic_and_variable() -> TestResult {
    let (registry, mut state) = setup()?;
    run(
        &registry,
        &mut state,
        "estpost tabstat y x, s(mean sd) c(s)",
    )?;
    assert_eq!(posted(&state, "mean")?.cols, 2);
    assert_eq!(posted(&state, "sd")?.col_names, ["y", "x"]);
    run(&registry, &mut state, "estpost tabstat y x, s(mean sd)")?;
    assert_eq!(posted(&state, "y")?.col_names, ["mean", "sd"]);
    assert!(posted(&state, "x").is_ok());
    Ok(())
}

#[test]
fn estpost_tabulate_totals() -> TestResult {
    let (registry, mut state) = setup()?;
    run(&registry, &mut state, "estpost tab g")?;
    let counts = posted(&state, "b")?;
    assert_eq!(counts.cells, [3.0, 4.0, 1.0, 8.0]);
    assert_eq!(counts.col_names.last().map(String::as_str), Some("Total"));
    let pct = posted(&state, "pct")?;
    assert_eq!(pct.cells, [37.5, 50.0, 12.5, 100.0]);
    assert_eq!(posted(&state, "cumpct")?.cells, [37.5, 87.5, 100.0, 100.0]);
    Ok(())
}

#[test]
fn matrix_list_reads_posted_results() -> TestResult {
    let (registry, mut state) = setup()?;
    run(&registry, &mut state, "estpost summarize y")?;
    state.output.clear();
    run(&registry, &mut state, "matrix list e(count)")?;
    assert!(state.output.starts_with("e(count)[1,1]"));
    run(&registry, &mut state, "matrix m = e(count)")?;
    assert!(state.results.matrices.contains_key("m"));
    Ok(())
}

#[test]
fn tabstat_columns_option() -> TestResult {
    let (registry, mut state) = setup()?;
    run(&registry, &mut state, "tabstat y x, s(mean sd) c(s)")?;
    assert!(state.output.contains("variable |"));
    state.output.clear();
    run(
        &registry,
        &mut state,
        "tabstat y x, s(mean) columns(variables)",
    )?;
    assert!(state.output.contains("stats |"));
    let error = run(&registry, &mut state, "tabstat y, c(q)").err();
    assert_eq!(error.map(|e| e.rc), Some(198));
    Ok(())
}

#[test]
fn ssc_install_native_and_foreign() -> TestResult {
    let (registry, mut state) = setup()?;
    run(&registry, &mut state, "ssc install estout, replace")?;
    let error = run(&registry, &mut state, "ssc install nosuchpkg")
        .err()
        .ok_or("no error")?;
    assert!(error.message.contains("nosuchpkg"));
    Ok(())
}
