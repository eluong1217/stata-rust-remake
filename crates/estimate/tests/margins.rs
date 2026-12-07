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
const Z: [f64; 9] = [0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0];
const G: [f64; 9] = [1.0, 2.0, 3.0, 1.0, 2.0, 3.0, 1.0, 2.0, 3.0];

fn state() -> Result<DataState, Box<dyn Error>> {
    let mut state = DataState::new();
    for (name, values) in [("y", Y), ("x", X), ("g", G), ("z", Z)] {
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

fn cdf(link: &str, xb: f64) -> f64 {
    match link {
        "logit" => 1.0 / (1.0 + (-xb).exp()),
        _ => opendo_estimate::Link::Probit.probability(xb),
    }
}

fn pdf(link: &str, xb: f64) -> f64 {
    match link {
        "logit" => cdf(link, xb) * (1.0 - cdf(link, xb)),
        _ => (-0.5 * xb * xb).exp() / (2.0 * std::f64::consts::PI).sqrt(),
    }
}

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let (sum, n) = values.fold((0.0, 0.0), |(s, n), v| (s + v, n + 1.0));
    sum / n
}

fn xb_of(b: &[f64], x: f64, g: f64) -> f64 {
    b[0] * x + b[1] * f64::from(g == 2.0) + b[2] * f64::from(g == 3.0) + b[3]
}

fn ame_x(link: &str, b: &[f64]) -> f64 {
    mean(
        X.iter()
            .zip(G)
            .map(|(&x, g)| b[0] * pdf(link, xb_of(b, x, g))),
    )
}

fn ame_level(link: &str, b: &[f64], level: f64) -> f64 {
    mean(
        X.iter()
            .map(|&x| cdf(link, xb_of(b, x, level)) - cdf(link, xb_of(b, x, 1.0))),
    )
}

fn numerical_se(f: impl Fn(&[f64]) -> f64, b: &[f64], v: &[Vec<f64>]) -> f64 {
    let h = 1e-6;
    let grad: Vec<f64> = (0..b.len())
        .map(|k| {
            let (mut up, mut down) = (b.to_vec(), b.to_vec());
            up[k] += h;
            down[k] -= h;
            (f(&up) - f(&down)) / (2.0 * h)
        })
        .collect();
    let mut total = 0.0;
    for i in 0..b.len() {
        for j in 0..b.len() {
            total += grad[i] * v[i][j] * grad[j];
        }
    }
    total.sqrt()
}

#[test]
fn binary_ame_matches_formula_and_numerical_se() -> TestResult {
    for link in ["logit", "probit"] {
        let mut state = state()?;
        run(
            &mut state,
            &[&format!("{link} z x i.g"), "margins, dydx(*)"],
        )?;
        let fit = estimates(&state)?;
        let rb = r_matrix(&state, "b")?;
        let rv = r_matrix(&state, "V")?;
        assert_eq!(rb.col_names, vec!["x", "1b.g", "2.g", "3.g"]);
        let b = &fit.b;
        assert!(close(rb.at(0, 0), ame_x(link, b)));
        let se_x = numerical_se(|b| ame_x(link, b), b, &fit.v);
        assert!((rv.at(0, 0).sqrt() - se_x).abs() < 1e-6 * se_x);
        for (col, level) in [(2, 2.0), (3, 3.0)] {
            assert!(close(rb.at(0, col), ame_level(link, b, level)));
            let se = numerical_se(|b| ame_level(link, b, level), b, &fit.v);
            assert!((rv.at(col, col).sqrt() - se).abs() < 1e-6 * se);
        }
    }
    Ok(())
}

#[test]
fn binary_atmeans_evaluates_at_covariate_means() -> TestResult {
    let mean_x = X.iter().sum::<f64>() / X.len() as f64;
    for link in ["logit", "probit"] {
        let mut state = state()?;
        run(
            &mut state,
            &[&format!("{link} z x"), "margins, dydx(x) atmeans"],
        )?;
        let fit = estimates(&state)?;
        let xb = fit.b[0] * mean_x + fit.b[1];
        assert!(close(
            r_matrix(&state, "b")?.at(0, 0),
            fit.b[0] * pdf(link, xb)
        ));
    }
    Ok(())
}

#[test]
fn binary_predict_xb_gives_coefficient() -> TestResult {
    let mut state = state()?;
    run(&mut state, &["logit z x", "margins, dydx(x) predict(xb)"])?;
    let fit = estimates(&state)?;
    assert!(close(r_matrix(&state, "b")?.at(0, 0), fit.b[0]));
    assert!(close(r_matrix(&state, "V")?.at(0, 0), fit.v[0][0]));
    Ok(())
}

#[test]
fn binary_post_replaces_estimates() -> TestResult {
    let mut state = state()?;
    run(&mut state, &["probit z x i.g", "margins, dydx(*) post"])?;
    let posted = estimates(&state)?;
    assert_eq!(posted.macros["cmd"], "margins");
    assert_eq!(posted.names, vec!["x", "2.g", "3.g"]);
    run(&mut state, &["esttab"])?;
    Ok(())
}
