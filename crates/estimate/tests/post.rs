use std::error::Error;
use std::sync::Arc;

use arrow_array::Float64Array;
use opendo_commands::{DataState, Registry, Value};
use opendo_data::StorageType;
use opendo_estimate::{f_upper_tail, register_postestimation, register_regress};
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn Error>>;

fn registry() -> Registry<DataState> {
    let mut registry = Registry::new();
    register_regress(&mut registry);
    register_postestimation(&mut registry);
    registry
}

fn state() -> Result<DataState, Box<dyn Error>> {
    let mut state = DataState::new();
    let columns = [
        ("y", vec![2.0, 4.0, 5.0, 4.0, 5.0, 9.0]),
        ("x", vec![1.0, 2.0, 3.0, 4.0, 5.0, f64::NAN]),
        ("z", vec![1.0, 0.0, 1.0, 0.0, 1.0, 1.0]),
    ];
    for (name, values) in columns {
        let values: Vec<Option<f64>> = values
            .into_iter()
            .map(|v| if v.is_nan() { None } else { Some(v) })
            .collect();
        state.data.add_variable(
            name,
            StorageType::Double,
            Arc::new(Float64Array::from(values)),
        )?;
    }
    Ok(state)
}

fn run(text: &str, state: &mut DataState) -> Result<(), opendo_lang::StataError> {
    registry().execute(text, state, Context::default())
}

fn column(state: &DataState, name: &str) -> Result<Vec<Option<f64>>, Box<dyn Error>> {
    let array = state.data.column(name)?;
    let values = array
        .as_any()
        .downcast_ref::<arrow_array::Float32Array>()
        .ok_or("not float")?;
    Ok(values.iter().map(|v| v.map(f64::from)).collect())
}

fn scalar(state: &DataState, name: &str) -> Result<f64, Box<dyn Error>> {
    match state.results.r.scalar(name) {
        Some(Value::Number(n)) => n.as_number().ok_or_else(|| "missing".into()),
        _ => Err("no scalar".into()),
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-5
}

#[test]
fn predict_xb_and_residuals() -> TestResult {
    let mut state = state()?;
    run("regress y x", &mut state)?;
    run("predict yhat", &mut state)?;
    run("predict res, residuals", &mut state)?;
    let yhat = column(&state, "yhat")?;
    let res = column(&state, "res")?;
    assert!(close(yhat[0].ok_or("missing")?, 2.8) && close(yhat[4].ok_or("missing")?, 5.2));
    assert!(close(res[0].ok_or("missing")?, -0.8) && close(res[2].ok_or("missing")?, 1.0));
    assert_eq!((yhat[5], res[5]), (None, None));
    Ok(())
}

#[test]
fn predict_respects_if_and_rejects_bad_calls() -> TestResult {
    let mut state = state()?;
    let code = |text: &str, state: &mut DataState| run(text, state).map_err(|e| e.rc);
    assert_eq!(code("predict a", &mut state), Err(301));
    run("regress y x", &mut state)?;
    run("predict a if z == 1", &mut state)?;
    assert_eq!(column(&state, "a")?[1], None);
    assert_eq!(code("predict a", &mut state), Err(110));
    assert_eq!(code("predict b, nope", &mut state), Err(198));
    assert_eq!(code("predict", &mut state), Err(198));
    Ok(())
}

#[test]
fn test_single_and_equation_forms() -> TestResult {
    let mut state = state()?;
    run("regress y x", &mut state)?;
    state.output.clear();
    run("test x", &mut state)?;
    assert!(close(scalar(&state, "F")?, 4.5));
    assert_eq!((scalar(&state, "df")?, scalar(&state, "df_r")?), (1.0, 3.0));
    assert!(close(scalar(&state, "p")?, f_upper_tail(4.5, 1.0, 3.0)));
    assert!(state.output.contains(" ( 1)  x = 0"));
    assert!(state.output.contains("F(  1,     3) =    4.50"));
    run("test x = 0.6", &mut state)?;
    assert!(scalar(&state, "F")?.abs() < 1e-9);
    run("test (x = 0.6) (_cons = 2.2)", &mut state)?;
    assert_eq!(scalar(&state, "df")?, 2.0);
    assert!(scalar(&state, "F")?.abs() < 1e-9);
    run("test x _cons", &mut state)?;
    assert_eq!(scalar(&state, "df")?, 2.0);
    Ok(())
}

#[test]
fn test_errors() -> TestResult {
    let mut state = state()?;
    let code = |text: &str, state: &mut DataState| run(text, state).map_err(|e| e.rc);
    assert_eq!(code("test x", &mut state), Err(301));
    run("regress y x", &mut state)?;
    assert_eq!(code("test", &mut state), Err(100));
    assert_eq!(code("test nope", &mut state), Err(111));
    assert_eq!(code("test x, level(90)", &mut state), Err(198));
    assert_eq!(code("test (x) (x)", &mut state), Err(498));
    Ok(())
}

#[test]
fn lincom_matches_hand_computation() -> TestResult {
    let mut state = state()?;
    run("regress y x", &mut state)?;
    state.output.clear();
    run("lincom _cons + 2*x", &mut state)?;
    assert!(close(scalar(&state, "estimate")?, 3.4));
    assert!(close(scalar(&state, "se")?, 0.24f64.sqrt()));
    assert_eq!(scalar(&state, "df")?, 3.0);
    assert!(state.output.contains(" ( 1)  2*x + _cons = 0"));
    assert!(state.output.contains("(1) |"));
    run("lincom x - 0.5", &mut state)?;
    assert!(close(scalar(&state, "estimate")?, 0.1));
    run("lincom x, level(90)", &mut state)?;
    assert!(state.output.contains("[90% Conf. Interval]"));
    let code = |text: &str, state: &mut DataState| run(text, state).map_err(|e| e.rc);
    assert_eq!(code("lincom", &mut state), Err(100));
    assert_eq!(code("lincom x = 1", &mut state), Err(198));
    assert_eq!(code("lincom nope", &mut state), Err(111));
    Ok(())
}

#[test]
fn estimates_store_and_restore() -> TestResult {
    let mut state = state()?;
    let code = |text: &str, state: &mut DataState| run(text, state).map_err(|e| e.rc);
    assert_eq!(code("estimates store m0", &mut state), Err(301));
    run("regress y x", &mut state)?;
    run("estimates store m1", &mut state)?;
    run("regress y x z", &mut state)?;
    run("est store m2", &mut state)?;
    run("estimates restore m1", &mut state)?;
    run("lincom x", &mut state)?;
    assert!(close(scalar(&state, "estimate")?, 0.6));
    assert_eq!(code("estimates restore nope", &mut state), Err(111));
    assert_eq!(code("estimates drop m1", &mut state), Err(198));
    run("estimates restore m2", &mut state)?;
    assert_eq!(code("test z", &mut state), Ok(()));
    Ok(())
}
