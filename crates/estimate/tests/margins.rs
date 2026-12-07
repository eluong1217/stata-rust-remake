use std::error::Error;
use std::sync::Arc;

use arrow_array::Float64Array;
use opendo_commands::{DataState, Matrix, Registry};
use opendo_data::StorageType;
use opendo_estimate::{register_all, EStore};
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn Error>>;

const Y: [f64; 9] = [2.0, 4.1, 5.3, 4.0, 6.2, 9.1, 7.7, 8.0, 12.5];
const X: [f64; 9] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 2.5, 3.5, 7.0];
const G: [f64; 9] = [1.0, 2.0, 3.0, 1.0, 2.0, 3.0, 1.0, 2.0, 3.0];

fn state() -> Result<DataState, Box<dyn Error>> {
    let mut state = DataState::new();
    for (name, values) in [("y", Y), ("x", X), ("g", G)] {
        state.data.add_variable(
            name,
            StorageType::Double,
            Arc::new(Float64Array::from(values.to_vec())),
        )?;
    }
    Ok(state)
}

fn run(state: &mut DataState, commands: &[&str]) -> TestResult {
    let mut registry = Registry::new();
    register_all(&mut registry);
    for command in commands {
        registry.execute(command, state, Context::default())?;
    }
    Ok(())
}

fn estimates(state: &DataState) -> Result<EStore, Box<dyn Error>> {
    state
        .estimates
        .as_ref()
        .and_then(|boxed| boxed.downcast_ref::<EStore>())
        .cloned()
        .ok_or_else(|| "no estimates".into())
}

fn r_matrix(state: &DataState, name: &str) -> Result<Matrix, Box<dyn Error>> {
    state
        .results
        .r
        .matrices
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, m)| m.clone())
        .ok_or_else(|| format!("r({name}) missing").into())
}

fn coefficient(store: &EStore, name: &str) -> Result<(f64, usize), Box<dyn Error>> {
    let index = store
        .names
        .iter()
        .position(|n| n == name)
        .ok_or_else(|| format!("{name} missing"))?;
    Ok((store.b[index], index))
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9 * (1.0 + b.abs())
}

#[test]
fn linear_dydx_equals_coefficient_and_se() -> TestResult {
    let mut state = state()?;
    run(&mut state, &["regress y x", "margins, dydx(x)"])?;
    let fit = estimates(&state)?;
    let (b, i) = coefficient(&fit, "x")?;
    let rb = r_matrix(&state, "b")?;
    let rv = r_matrix(&state, "V")?;
    assert_eq!(rb.col_names, vec!["x"]);
    assert!(close(rb.at(0, 0), b));
    assert!(close(rv.at(0, 0), fit.v[i][i]));
    let table = r_matrix(&state, "table")?;
    assert_eq!(table.rows, 9);
    assert!(close(table.at(2, 0), b / fit.v[i][i].sqrt()));
    Ok(())
}

#[test]
fn quadratic_ame_and_delta_method_se() -> TestResult {
    let mut state = state()?;
    run(&mut state, &["regress y c.x##c.x", "margins, dydx(x)"])?;
    let fit = estimates(&state)?;
    let (b1, i1) = coefficient(&fit, "x")?;
    let (b2, i2) = coefficient(&fit, "c.x#c.x")?;
    let mean_x = X.iter().sum::<f64>() / X.len() as f64;
    let expected: f64 = X.iter().map(|x| b1 + 2.0 * b2 * x).sum::<f64>() / X.len() as f64;
    let g = [1.0, 2.0 * mean_x];
    let v = &fit.v;
    let variance =
        g[0] * g[0] * v[i1][i1] + 2.0 * g[0] * g[1] * v[i1][i2] + g[1] * g[1] * v[i2][i2];
    assert!(close(r_matrix(&state, "b")?.at(0, 0), expected));
    assert!(close(r_matrix(&state, "V")?.at(0, 0), variance));
    run(&mut state, &["margins, dydx(x) atmeans"])?;
    assert!(close(
        r_matrix(&state, "b")?.at(0, 0),
        b1 + 2.0 * b2 * mean_x
    ));
    Ok(())
}

#[test]
fn factor_variable_reports_discrete_changes() -> TestResult {
    let mut state = state()?;
    run(&mut state, &["regress y x i.g", "margins, dydx(*)"])?;
    let fit = estimates(&state)?;
    let rb = r_matrix(&state, "b")?;
    assert_eq!(rb.col_names, vec!["x", "1b.g", "2.g", "3.g"]);
    assert!(close(rb.at(0, 1), 0.0));
    for (col, name) in [(2, "2.g"), (3, "3.g")] {
        let (b, i) = coefficient(&fit, name)?;
        assert!(close(rb.at(0, col), b));
        assert!(close(r_matrix(&state, "V")?.at(col, col), fit.v[i][i]));
    }
    Ok(())
}

#[test]
fn interaction_with_factor_averages_slopes() -> TestResult {
    let mut state = state()?;
    run(&mut state, &["regress y c.x##i.g", "margins, dydx(x)"])?;
    let fit = estimates(&state)?;
    let (bx, _) = coefficient(&fit, "x")?;
    let (b2, _) = coefficient(&fit, "2.g#c.x").or_else(|_| coefficient(&fit, "c.x#2.g"))?;
    let (b3, _) = coefficient(&fit, "3.g#c.x").or_else(|_| coefficient(&fit, "c.x#3.g"))?;
    assert!(close(r_matrix(&state, "b")?.at(0, 0), bx + (b2 + b3) / 3.0));
    Ok(())
}

#[test]
fn post_replaces_estimates() -> TestResult {
    let mut state = state()?;
    run(&mut state, &["regress y x i.g", "margins, dydx(*) post"])?;
    let posted = estimates(&state)?;
    assert_eq!(posted.macros["cmd"], "margins");
    assert_eq!(posted.names, vec!["x", "2.g", "3.g"]);
    let rb = r_matrix(&state, "b")?;
    assert!(close(posted.b[0], rb.at(0, 0)));
    assert!(close(posted.v[1][1], r_matrix(&state, "V")?.at(2, 2)));
    run(&mut state, &["esttab"])?;
    Ok(())
}

#[test]
fn unknown_dydx_variable_fails() -> TestResult {
    let mut state = state()?;
    run(&mut state, &["regress y x"])?;
    let mut registry = Registry::new();
    register_all(&mut registry);
    let error = registry
        .execute("margins, dydx(g)", &mut state, Context::default())
        .err()
        .ok_or("expected error")?;
    assert_eq!(error.rc, 322);
    Ok(())
}
