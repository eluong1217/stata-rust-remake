use std::sync::Arc;

use arrow_array::{Float64Array, Int8Array};
use opendo_commands::{
    register_frames, register_preserve, register_structural, DataState, Registry,
};
use opendo_data::StorageType;
use opendo_lang::{Context, StataError};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn registry() -> Registry<DataState> {
    let mut registry = Registry::new();
    register_structural(&mut registry);
    register_preserve(&mut registry);
    register_frames(&mut registry);
    registry
}

fn sample() -> Result<DataState, Box<dyn std::error::Error>> {
    let mut state = DataState::new();
    state.data.add_variable(
        "g",
        StorageType::Byte,
        Arc::new(Int8Array::from(vec![1, 2, 1, 2])),
    )?;
    state.data.add_variable(
        "x",
        StorageType::Double,
        Arc::new(Float64Array::from(vec![1.5, 2.0, 3.0, 4.0])),
    )?;
    state.data.set_label("demo");
    state.changed = false;
    Ok(state)
}

fn run(state: &mut DataState, line: &str) -> Result<(), StataError> {
    registry().execute(line, state, Context::default())
}

fn rc(state: &mut DataState, line: &str) -> Option<i32> {
    run(state, line).err().map(|e| e.rc)
}

fn take_output(state: &mut DataState) -> String {
    std::mem::take(&mut state.output)
}

#[test]
fn create_and_change_switch_the_active_dataset() -> TestResult {
    let mut state = sample()?;
    run(&mut state, "frame create other")?;
    assert_eq!(state.current_frame(), "default");
    run(&mut state, "frame change other")?;
    assert_eq!(state.current_frame(), "other");
    assert_eq!(state.data.n_vars(), 0);
    state.data.add_variable(
        "z",
        StorageType::Byte,
        Arc::new(Int8Array::from(vec![7, 8])),
    )?;
    run(&mut state, "frame change default")?;
    assert_eq!(state.data.n_obs(), 4);
    assert_eq!(state.data.n_vars(), 2);
    run(&mut state, "frame change other")?;
    assert_eq!(state.data.n_obs(), 2);
    Ok(())
}

#[test]
fn put_copies_selected_variables_and_rows() -> TestResult {
    let mut state = sample()?;
    run(&mut state, "frame put x if g == 2, into(twos)")?;
    assert_eq!(state.current_frame(), "default");
    assert_eq!(state.data.n_obs(), 4);
    run(&mut state, "frame change twos")?;
    assert_eq!(state.data.n_obs(), 2);
    assert_eq!(state.data.variable_names().collect::<Vec<_>>(), ["x"]);
    assert_eq!(state.data.label(), "");
    run(&mut state, "frame change default")?;
    run(&mut state, "frame put g x in 1/3, into(firsts)")?;
    run(&mut state, "frame change firsts")?;
    assert_eq!(state.data.n_obs(), 3);
    assert_eq!(state.data.n_vars(), 2);
    Ok(())
}

#[test]
fn put_leaves_source_untouched_after_changes_in_the_new_frame() -> TestResult {
    let mut state = sample()?;
    run(&mut state, "frame put *, into(copy)")?;
    run(&mut state, "frame change copy")?;
    run(&mut state, "drop x")?;
    run(&mut state, "frame change default")?;
    assert_eq!(state.data.n_vars(), 2);
    Ok(())
}

#[test]
fn drop_removes_a_frame_but_not_the_current_one() -> TestResult {
    let mut state = sample()?;
    run(&mut state, "frame create other")?;
    run(&mut state, "frame drop other")?;
    assert_eq!(rc(&mut state, "frame change other"), Some(111));
    assert_eq!(rc(&mut state, "frame drop default"), Some(198));
    assert_eq!(rc(&mut state, "frame drop other"), Some(111));
    Ok(())
}

#[test]
fn errors_for_unknown_existing_and_malformed() -> TestResult {
    let mut state = sample()?;
    assert_eq!(rc(&mut state, "frame change nope"), Some(111));
    assert_eq!(rc(&mut state, "frame create default"), Some(110));
    run(&mut state, "frame create a")?;
    assert_eq!(rc(&mut state, "frame put x, into(a)"), Some(110));
    assert_eq!(rc(&mut state, "frame put x"), Some(198));
    assert_eq!(rc(&mut state, "frame put, into(b)"), Some(100));
    assert_eq!(rc(&mut state, "frame put nosuch, into(b)"), Some(111));
    assert_eq!(rc(&mut state, "frame create"), Some(100));
    assert_eq!(rc(&mut state, "frame create bad name"), Some(198));
    assert_eq!(rc(&mut state, "frame bogus"), Some(198));
    assert_eq!(state.data.n_obs(), 4);
    Ok(())
}

#[test]
fn pwf_and_frames_dir_report_state() -> TestResult {
    let mut state = sample()?;
    run(&mut state, "pwf")?;
    run(&mut state, "frame put x, into(sub)")?;
    run(&mut state, "frame change sub")?;
    run(&mut state, "frame pwf")?;
    run(&mut state, "frames dir")?;
    let output = take_output(&mut state);
    assert!(output.contains("(current frame is default)"));
    assert!(output.contains("(current frame is sub)"));
    assert!(output.contains("default  4 x 2; demo"));
    assert!(output.contains("* sub      4 x 1"));
    Ok(())
}

#[test]
fn rename_copy_and_reset() -> TestResult {
    let mut state = sample()?;
    run(&mut state, "frame copy default dup")?;
    assert_eq!(rc(&mut state, "frame copy default dup"), Some(110));
    run(&mut state, "frame copy default dup, replace")?;
    run(&mut state, "frame rename dup renamed")?;
    run(&mut state, "frame change renamed")?;
    assert_eq!(state.data.n_obs(), 4);
    run(&mut state, "frame rename renamed again")?;
    assert_eq!(state.current_frame(), "again");
    run(&mut state, "frames reset")?;
    assert_eq!(state.current_frame(), "default");
    assert_eq!(state.data.n_vars(), 0);
    assert_eq!(rc(&mut state, "frame change again"), Some(111));
    Ok(())
}

#[test]
fn changed_flag_follows_each_frame() -> TestResult {
    let mut state = sample()?;
    run(&mut state, "frame put x, into(sub)")?;
    assert!(!state.changed);
    run(&mut state, "frame change sub")?;
    assert!(state.changed);
    run(&mut state, "frame change default")?;
    assert!(!state.changed);
    Ok(())
}
