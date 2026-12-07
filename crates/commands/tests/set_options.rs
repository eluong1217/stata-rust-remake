use opendo_commands::{register_ado, DataState, Registry};
use opendo_lang::{Context, StataError};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn run(state: &mut DataState, text: &str) -> Result<(), StataError> {
    let mut registry = Registry::new();
    register_ado(&mut registry);
    registry.execute(text, state, Context::default())
}

#[test]
fn set_options_are_stored() -> TestResult {
    let mut state = DataState::new();
    for line in [
        "set more off",
        "set more on",
        "set seed 12345",
        "set linesize 100",
        "set varabbrev off, permanently",
        "set type double",
        "set scheme s1mono",
        "set logtype text",
        "set trace off",
        "set rmsg on",
        "set matsize 800",
        "set maxvar 10000",
        "set memory 100m",
        "set emptycells drop",
        "set cformat %9.3f",
        "set level 90",
    ] {
        run(&mut state, line)?;
    }
    assert_eq!(state.settings["more"], "on");
    assert_eq!(state.settings["seed"], "12345");
    assert_eq!(state.settings["level"], "90");
    assert_eq!(state.settings["varabbrev"], "off");
    assert_eq!(state.settings["cformat"], "%9.3f");
    Ok(())
}

#[test]
fn bad_set_values_are_r198() {
    let mut state = DataState::new();
    for line in [
        "set seed abc",
        "set level 5",
        "set level 100",
        "set more maybe",
        "set type int",
        "set linesize x",
    ] {
        assert_eq!(run(&mut state, line).map_err(|e| e.rc), Err(198), "{line}");
    }
    let error = run(&mut state, "set foo 1").unwrap_err();
    assert_eq!(error.rc, 198);
    assert_eq!(error.message, "set foo not implemented");
}
