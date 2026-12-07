use opendo_commands::{register_ado, register_generation, DataState, Registry};
use opendo_data::StorageType;
use opendo_eval::{evaluate, Column};
use opendo_lang::{parse_expression, Context, StataError};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn run(state: &mut DataState, text: &str) -> Result<(), StataError> {
    let mut registry = Registry::new();
    register_ado(&mut registry);
    register_generation(&mut registry);
    registry.execute(text, state, Context::default())
}

fn numbers(
    state: &DataState,
    expression: &str,
) -> Result<Vec<Option<f64>>, Box<dyn std::error::Error>> {
    match evaluate(&parse_expression(expression)?, &state.data)? {
        Column::Numeric(values) => Ok(values.iter().map(|v| v.as_number()).collect()),
        Column::Text(_) => Err("text".into()),
    }
}

fn texts(state: &DataState, expression: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    match evaluate(&parse_expression(expression)?, &state.data)? {
        Column::Text(values) => Ok(values),
        Column::Numeric(_) => Err("numeric".into()),
    }
}

#[test]
fn set_obs_creates_missing_observations() -> TestResult {
    let mut state = DataState::new();
    run(&mut state, "set obs 3")?;
    assert_eq!(state.data.n_obs(), 3);
    run(&mut state, "generate x = _n * 2")?;
    run(&mut state, "generate str3 s = \"ab\" in 2")?;
    assert_eq!(numbers(&state, "x")?, [Some(2.0), Some(4.0), Some(6.0)]);
    assert_eq!(texts(&state, "s")?, ["", "ab", ""]);
    Ok(())
}

#[test]
fn set_obs_adds_to_existing_data() -> TestResult {
    let mut state = DataState::new();
    run(&mut state, "set obs 2")?;
    run(&mut state, "generate x = _n")?;
    run(&mut state, "generate str2 s = \"q\"")?;
    run(&mut state, "set obs 4")?;
    assert_eq!(numbers(&state, "x")?, [Some(1.0), Some(2.0), None, None]);
    assert_eq!(texts(&state, "s")?, ["q", "q", "", ""]);
    run(&mut state, "replace x = 9 if _n > 2")?;
    assert_eq!(
        numbers(&state, "x")?,
        [Some(1.0), Some(2.0), Some(9.0), Some(9.0)]
    );
    Ok(())
}

#[test]
fn set_obs_rejects_bad_counts() -> TestResult {
    let mut state = DataState::new();
    run(&mut state, "set obs 3")?;
    for text in [
        "set obs 2",
        "set obs -1",
        "set obs 1.5",
        "set obs",
        "set obs x y",
    ] {
        let error = run(&mut state, text).err().ok_or("accepted")?;
        assert_eq!(error.rc, 198, "{text}");
    }
    Ok(())
}

#[test]
fn input_reads_string_variables() -> TestResult {
    let mut state = DataState::new();
    run(
        &mut state,
        "input str6 name x str4 code\nann 1.5 \"a b\"\nbob . xy",
    )?;
    assert_eq!(state.data.storage_type("name")?, StorageType::Str(6));
    assert_eq!(state.data.storage_type("code")?, StorageType::Str(4));
    assert_eq!(texts(&state, "name")?, ["ann", "bob"]);
    assert_eq!(texts(&state, "code")?, ["a b", "xy"]);
    assert_eq!(numbers(&state, "x")?, [Some(1.5), None]);
    run(&mut state, "replace name = \"zed\" in 2")?;
    assert_eq!(texts(&state, "name")?, ["ann", "zed"]);
    Ok(())
}
