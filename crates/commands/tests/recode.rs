use std::sync::Arc;

use arrow_array::{Float64Array, Int8Array, StringArray};
use opendo_commands::{register_generation, register_recode, DataState, Registry};
use opendo_data::StorageType;
use opendo_eval::{evaluate, Column};
use opendo_lang::{parse_expression, Context};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn sample() -> Result<DataState, Box<dyn std::error::Error>> {
    let mut state = DataState::new();
    state.data.add_variable(
        "x",
        StorageType::Double,
        Arc::new(Float64Array::from(vec![
            Some(1.0),
            Some(2.0),
            Some(3.0),
            Some(5.0),
            Some(9.0),
            None,
        ])),
    )?;
    state.data.add_variable(
        "g",
        StorageType::Byte,
        Arc::new(Int8Array::from(vec![1, 1, 2, 2, 1, 1])),
    )?;
    state.data.add_variable(
        "s",
        StorageType::Str(1),
        Arc::new(StringArray::from(vec!["a"; 6])),
    )?;
    Ok(state)
}

fn run(state: &mut DataState, line: &str) -> Result<(), i32> {
    let mut registry = Registry::new();
    register_generation(&mut registry);
    register_recode(&mut registry);
    registry
        .execute(line, state, Context::default())
        .map_err(|e| e.rc)
}

fn ok(state: &mut DataState, line: &str) -> TestResult {
    run(state, line).map_err(|rc| format!("{line}: r({rc})"))?;
    Ok(())
}

fn numbers(state: &DataState, name: &str) -> Result<Vec<Option<f64>>, Box<dyn std::error::Error>> {
    match evaluate(&parse_expression(name)?, &state.data)? {
        Column::Numeric(values) => Ok(values.iter().map(|v| v.as_number()).collect()),
        Column::Text(_) => Err("not numeric".into()),
    }
}

#[test]
fn ranges_min_max_and_lists_map_as_documented() -> TestResult {
    let mut state = sample()?;
    ok(
        &mut state,
        "recode x (1 2 = 10) (3/5 = 20) (9/max = 30), gen(y)",
    )?;
    assert_eq!(
        numbers(&state, "y")?,
        [
            Some(10.0),
            Some(10.0),
            Some(20.0),
            Some(20.0),
            Some(30.0),
            None
        ]
    );
    ok(&mut state, "recode x (min/2 = 0) (nonmissing = 1), gen(z)")?;
    assert_eq!(
        numbers(&state, "z")?,
        [Some(0.0), Some(0.0), Some(1.0), Some(1.0), Some(1.0), None]
    );
    Ok(())
}

#[test]
fn missing_and_else_rules() -> TestResult {
    let mut state = sample()?;
    ok(
        &mut state,
        "recode x (1 = 0) (missing = 99) (else = 7), gen(y)",
    )?;
    assert_eq!(
        numbers(&state, "y")?,
        [
            Some(0.0),
            Some(7.0),
            Some(7.0),
            Some(7.0),
            Some(7.0),
            Some(99.0)
        ]
    );
    ok(&mut state, "recode x (. = 5) (* = 6), gen(z)")?;
    assert_eq!(numbers(&state, "z")?[5], Some(5.0));
    Ok(())
}

#[test]
fn first_matching_rule_wins() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "recode x (1/3 = 1) (2/5 = 2), gen(y) copyrest")?;
    assert_eq!(
        numbers(&state, "y")?,
        [Some(1.0), Some(1.0), Some(1.0), Some(2.0), Some(9.0), None]
    );
    assert_eq!(
        run(&mut state, "recode x (1/3 = 1) (2/5 = 2), gen(w) test"),
        Err(198)
    );
    Ok(())
}

#[test]
fn generate_keeps_source_and_blanks_excluded_rows() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "recode x (1 = 100) if g == 1, gen(y)")?;
    assert_eq!(
        numbers(&state, "y")?,
        [Some(100.0), None, None, None, None, None]
    );
    assert_eq!(
        numbers(&state, "x")?,
        [Some(1.0), Some(2.0), Some(3.0), Some(5.0), Some(9.0), None]
    );
    ok(&mut state, "recode x (1 = 100) if g == 1, gen(z) copyrest")?;
    assert_eq!(
        numbers(&state, "z")?,
        [
            Some(100.0),
            Some(2.0),
            Some(3.0),
            Some(5.0),
            Some(9.0),
            None
        ]
    );
    assert!(state.output.contains("between x and y"));
    Ok(())
}

#[test]
fn in_place_and_prefix() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "recode x g (1 = 0)")?;
    assert_eq!(
        numbers(&state, "x")?,
        [Some(0.0), Some(2.0), Some(3.0), Some(5.0), Some(9.0), None]
    );
    assert_eq!(
        numbers(&state, "g")?,
        [
            Some(0.0),
            Some(0.0),
            Some(2.0),
            Some(2.0),
            Some(0.0),
            Some(0.0)
        ]
    );
    ok(&mut state, "recode x (0 = 4), prefix(n_)")?;
    assert_eq!(numbers(&state, "n_x")?[0], Some(4.0));
    assert_eq!(numbers(&state, "x")?[0], Some(0.0));
    Ok(())
}

#[test]
fn labelled_rules_create_value_label() -> TestResult {
    let mut state = sample()?;
    ok(
        &mut state,
        "recode g (1 = 5 \"low\") (2 = 6 \"high\"), gen(h) label(hl)",
    )?;
    let table = state.data.value_labels().get("hl").ok_or("no label")?;
    assert_eq!(table.get(&5).map(String::as_str), Some("low"));
    assert_eq!(table.get(&6).map(String::as_str), Some("high"));
    assert_eq!(state.data.variable("h")?.value_label(), Some("hl"));
    Ok(())
}

#[test]
fn errors() -> TestResult {
    let mut state = sample()?;
    assert_eq!(run(&mut state, "recode s (1 = 2)"), Err(109));
    assert_eq!(run(&mut state, "recode x (1 = 2), gen(g)"), Err(110));
    assert_eq!(run(&mut state, "recode x"), Err(198));
    assert_eq!(run(&mut state, "recode (1 = 2)"), Err(100));
    assert_eq!(
        run(&mut state, "recode x (missing = 99) (1 = 0), gen(k)"),
        Err(198)
    );
    Ok(())
}
