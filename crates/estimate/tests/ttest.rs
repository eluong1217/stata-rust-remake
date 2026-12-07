use std::error::Error;
use std::sync::Arc;

use arrow_array::Float64Array;
use opendo_commands::{DataState, Registry, Value};
use opendo_data::StorageType;
use opendo_estimate::register_ttest;
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn Error>>;

fn state() -> Result<DataState, Box<dyn Error>> {
    let mut state = DataState::new();
    let columns = [
        (
            "x",
            vec![
                Some(1.0),
                Some(2.0),
                Some(3.0),
                Some(4.0),
                Some(5.0),
                Some(6.0),
                None,
            ],
        ),
        (
            "y",
            vec![
                Some(2.0),
                Some(2.0),
                Some(5.0),
                Some(7.0),
                Some(8.0),
                None,
                Some(9.0),
            ],
        ),
        (
            "g",
            vec![
                Some(0.0),
                Some(0.0),
                Some(0.0),
                Some(1.0),
                Some(1.0),
                Some(1.0),
                Some(1.0),
            ],
        ),
        (
            "h",
            vec![
                Some(0.0),
                Some(1.0),
                Some(2.0),
                Some(0.0),
                Some(1.0),
                Some(2.0),
                Some(0.0),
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
    Ok(state)
}

fn run(text: &str, state: &mut DataState) -> Result<(), opendo_lang::StataError> {
    let mut registry = Registry::new();
    register_ttest(&mut registry);
    registry.execute(text, state, Context::default())
}

fn scalar(state: &DataState, name: &str) -> Result<f64, Box<dyn Error>> {
    match state.results.r.scalar(name) {
        Some(Value::Number(value)) => value.as_number().ok_or_else(|| name.into()),
        _ => Err(format!("missing r({name})").into()),
    }
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() < 1e-6
}

#[test]
fn one_sample() -> TestResult {
    let mut state = state()?;
    run("ttest x == 2", &mut state)?;
    let t = (3.5 - 2.0) / (1.870828693386971 / 6f64.sqrt());
    assert!(close(scalar(&state, "t")?, t));
    assert!(close(scalar(&state, "df_t")?, 5.0));
    assert!(close(scalar(&state, "N_1")?, 6.0));
    assert!(close(scalar(&state, "mu_1")?, 3.5));
    assert!((0.10..0.115).contains(&scalar(&state, "p")?));
    assert!(close(scalar(&state, "p_l")? + scalar(&state, "p_u")?, 1.0));
    assert!(state.output.contains("One-sample t test"));
    Ok(())
}

#[test]
fn pooled_unequal_and_welch() -> TestResult {
    let mut state = state()?;
    run("ttest y, by(g)", &mut state)?;
    let (s1, s2): (f64, f64) = (3f64.sqrt(), 1.0);
    let sp = ((2.0 * s1 * s1 + 2.0 * s2 * s2) / 4.0).sqrt();
    let se = sp * (1.0 / 3.0 + 1.0 / 3.0f64).sqrt();
    assert!(close(scalar(&state, "t")?, (3.0 - 8.0) / se));
    assert!(close(scalar(&state, "df_t")?, 4.0));
    assert!(close(scalar(&state, "sd")?, 9.1f64.sqrt()));
    assert!(close(scalar(&state, "N_2")?, 3.0));
    run("ttest y, by(g) unequal", &mut state)?;
    let (va, vb) = (s1 * s1 / 3.0, s2 * s2 / 3.0);
    let satterthwaite = (va + vb).powi(2) / (va * va / 2.0 + vb * vb / 2.0);
    assert!(close(scalar(&state, "df_t")?, satterthwaite));
    assert!(close(scalar(&state, "t")?, -5.0 / (va + vb).sqrt()));
    run("ttest y, by(g) welch", &mut state)?;
    let welch = (va + vb).powi(2) / (va * va / 4.0 + vb * vb / 4.0) - 2.0;
    assert!(close(scalar(&state, "df_t")?, welch));
    assert!(state.output.contains("Welch's degrees of freedom"));
    Ok(())
}

#[test]
fn paired_drops_incomplete_rows() -> TestResult {
    let mut state = state()?;
    run("ttest x == y", &mut state)?;
    assert!(close(scalar(&state, "N_1")?, 5.0));
    assert!(close(scalar(&state, "df_t")?, 4.0));
    assert!(close(scalar(&state, "mu_1")?, 3.0));
    assert!(close(scalar(&state, "mu_2")?, 4.8));
    let diffs = [-1.0, 0.0, -2.0, -3.0, -3.0];
    let mean = -1.8;
    let var = diffs.iter().map(|d: &f64| (d - mean).powi(2)).sum::<f64>() / 4.0;
    assert!(state.results.r.scalar("sd_d").is_none());
    assert!(close(
        scalar(&state, "t")?,
        mean / (var.sqrt() / 5f64.sqrt())
    ));
    Ok(())
}

#[test]
fn unpaired_two_variables_uses_each_variable() -> TestResult {
    let mut state = state()?;
    run("ttest x == y, unpaired", &mut state)?;
    assert!(close(scalar(&state, "N_1")?, 6.0));
    assert!(close(scalar(&state, "N_2")?, 6.0));
    assert!(close(scalar(&state, "df_t")?, 10.0));
    Ok(())
}

#[test]
fn level_narrows_interval() -> TestResult {
    let mut wide = state()?;
    let mut narrow = state()?;
    run("ttest x == 2, level(99)", &mut wide)?;
    run("ttest x == 2, level(90)", &mut narrow)?;
    assert!(close(scalar(&narrow, "level")?, 90.0));
    assert!(wide.output.contains("[99% Conf. Interval]"));
    assert!(narrow.output.contains("[90% Conf. Interval]"));
    let lines = |state: &DataState| {
        state
            .output
            .lines()
            .find(|line| line.trim_start().starts_with("x |"))
            .map(|line| {
                let cells: Vec<f64> = line
                    .split('|')
                    .nth(1)
                    .unwrap_or("")
                    .split_whitespace()
                    .filter_map(|cell| cell.parse().ok())
                    .collect();
                cells[5] - cells[4]
            })
    };
    assert!(lines(&narrow) < lines(&wide));
    Ok(())
}

#[test]
fn three_groups_fail() -> TestResult {
    let mut state = state()?;
    let error = run("ttest x, by(h)", &mut state)
        .err()
        .ok_or("expected error")?;
    assert_eq!(error.rc, 420);
    Ok(())
}

#[test]
fn if_restricts_sample() -> TestResult {
    let mut state = state()?;
    run("ttest x == 2 if x < 5", &mut state)?;
    assert!(close(scalar(&state, "N_1")?, 4.0));
    Ok(())
}
