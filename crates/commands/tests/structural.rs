use std::sync::Arc;

use arrow_array::{Float64Array, Int8Array, StringArray};
use opendo_commands::{register_structural, DataState, Registry};
use opendo_data::StorageType;
use opendo_lang::Context;

fn registry() -> Registry<DataState> {
    let mut registry = Registry::new();
    register_structural(&mut registry);
    registry
}

fn state() -> Result<DataState, Box<dyn std::error::Error>> {
    let mut state = DataState::new();
    state.data.add_variable(
        "id",
        StorageType::Byte,
        Arc::new(Int8Array::from(vec![1, 2, 3, 4])),
    )?;
    state.data.add_variable(
        "price",
        StorageType::Double,
        Arc::new(Float64Array::from(vec![
            Some(1.5),
            None,
            Some(0.0),
            Some(4.5),
        ])),
    )?;
    state.data.add_variable(
        "name",
        StorageType::Str(3),
        Arc::new(StringArray::from(vec!["a", "b", "c", "d"])),
    )?;
    Ok(state)
}

fn run(state: &mut DataState, line: &str) -> Result<(), (i32, String)> {
    registry()
        .execute(line, state, Context::default())
        .map_err(|e| (e.rc, e.message))
}

fn names(state: &DataState) -> Vec<&str> {
    state.data.variable_names().collect()
}

fn rc(state: &mut DataState, line: &str) -> Option<i32> {
    run(state, line).err().map(|e| e.0)
}

#[test]
fn count_reports_selected_observations() -> Result<(), Box<dyn std::error::Error>> {
    let mut state = state()?;
    run(&mut state, "count").map_err(|e| e.1)?;
    run(&mut state, "count if price > 1").map_err(|e| e.1)?;
    run(&mut state, "count if price").map_err(|e| e.1)?;
    run(&mut state, "count in 2/3").map_err(|e| e.1)?;
    run(&mut state, "count in -2/l").map_err(|e| e.1)?;
    assert_eq!(state.output, "    4\n    3\n    3\n    2\n    2\n");
    assert_eq!(rc(&mut state, "count in 3/9"), Some(198));
    assert_eq!(rc(&mut state, "count if name"), Some(109));
    assert_eq!(rc(&mut state, "count id"), Some(198));
    Ok(())
}

#[test]
fn quiet_count_prints_nothing() -> Result<(), Box<dyn std::error::Error>> {
    let mut state = state()?;
    let context = Context {
        quiet: true,
        ..Context::default()
    };
    registry()
        .execute("count", &mut state, context)
        .map_err(|e| e.message)?;
    assert_eq!(state.output, "");
    Ok(())
}

#[test]
fn drop_variables_and_observations() -> Result<(), Box<dyn std::error::Error>> {
    let mut state = state()?;
    run(&mut state, "drop pr").map_err(|e| e.1)?;
    assert_eq!(names(&state), ["id", "name"]);
    run(&mut state, "drop if id == 2").map_err(|e| e.1)?;
    run(&mut state, "drop in 1").map_err(|e| e.1)?;
    assert_eq!(state.data.n_obs(), 2);
    assert_eq!(
        state.output,
        "(1 observation deleted)\n(1 observation deleted)\n"
    );
    assert_eq!(rc(&mut state, "drop"), Some(100));
    assert_eq!(rc(&mut state, "drop nosuch"), Some(111));
    assert_eq!(rc(&mut state, "drop id if id > 1"), Some(198));
    run(&mut state, "drop _all").map_err(|e| e.1)?;
    assert_eq!(state.data.n_vars(), 0);
    Ok(())
}

#[test]
fn keep_variables_and_observations() -> Result<(), Box<dyn std::error::Error>> {
    let mut state = state()?;
    run(&mut state, "keep id name").map_err(|e| e.1)?;
    assert_eq!(names(&state), ["id", "name"]);
    run(&mut state, "keep if id > 1 & id < 4").map_err(|e| e.1)?;
    assert_eq!(state.data.n_obs(), 2);
    assert_eq!(state.output, "(2 observations deleted)\n");
    run(&mut state, "keep if id > 0").map_err(|e| e.1)?;
    assert!(state.output.ends_with("(0 observations deleted)\n"));
    run(&mut state, "keep in 2").map_err(|e| e.1)?;
    assert_eq!(state.data.n_obs(), 1);
    assert_eq!(rc(&mut state, "keep"), Some(100));
    assert_eq!(rc(&mut state, "keep nosuch"), Some(111));
    Ok(())
}

#[test]
fn rename_single_and_grouped() -> Result<(), Box<dyn std::error::Error>> {
    let mut state = state()?;
    run(&mut state, "rename pr cost").map_err(|e| e.1)?;
    assert_eq!(names(&state), ["id", "cost", "name"]);
    run(&mut state, "rename (id cost) (a b)").map_err(|e| e.1)?;
    assert_eq!(names(&state), ["a", "b", "name"]);
    assert_eq!(rc(&mut state, "rename a b"), Some(110));
    assert_eq!(rc(&mut state, "rename a 1x"), Some(198));
    assert_eq!(rc(&mut state, "rename nosuch z"), Some(111));
    assert_eq!(rc(&mut state, "rename (a b) (c)"), Some(198));
    assert_eq!(rc(&mut state, "rename a"), Some(198));
    assert_eq!(names(&state), ["a", "b", "name"]);
    Ok(())
}

#[test]
fn rename_group_failure_changes_nothing() -> Result<(), Box<dyn std::error::Error>> {
    let mut state = state()?;
    assert_eq!(rc(&mut state, "rename (id price) (x name)"), Some(110));
    assert_eq!(names(&state), ["id", "price", "name"]);
    Ok(())
}

#[test]
fn order_variants() -> Result<(), Box<dyn std::error::Error>> {
    let mut state = state()?;
    run(&mut state, "order name").map_err(|e| e.1)?;
    assert_eq!(names(&state), ["name", "id", "price"]);
    run(&mut state, "order name, last").map_err(|e| e.1)?;
    assert_eq!(names(&state), ["id", "price", "name"]);
    run(&mut state, "order name, before(price)").map_err(|e| e.1)?;
    assert_eq!(names(&state), ["id", "name", "price"]);
    run(&mut state, "order id, after(price)").map_err(|e| e.1)?;
    assert_eq!(names(&state), ["name", "price", "id"]);
    run(&mut state, "order price id, alphabetic").map_err(|e| e.1)?;
    assert_eq!(names(&state), ["id", "price", "name"]);
    run(&mut state, "order price name id").map_err(|e| e.1)?;
    assert_eq!(names(&state), ["price", "name", "id"]);
    assert_eq!(rc(&mut state, "order"), Some(100));
    assert_eq!(rc(&mut state, "order id, before(id)"), Some(198));
    assert_eq!(rc(&mut state, "order id, before(nosuch)"), Some(111));
    Ok(())
}

#[test]
fn clear_empties_the_dataset() -> Result<(), Box<dyn std::error::Error>> {
    let mut state = state()?;
    assert_eq!(rc(&mut state, "clear x"), Some(198));
    run(&mut state, "clear").map_err(|e| e.1)?;
    assert_eq!((state.data.n_vars(), state.data.n_obs()), (0, 0));
    Ok(())
}

#[test]
fn abbreviations_resolve() {
    let registry = registry();
    let name = |word: &str| registry.resolve(word).map(|c| c.name());
    assert_eq!(name("k"), Some("keep"));
    assert_eq!(name("dr"), Some("drop"));
    assert_eq!(name("cou"), Some("count"));
    assert_eq!(name("ren"), Some("rename"));
    assert_eq!(name("or"), Some("order"));
    assert_eq!(name("cl"), Some("clear"));
}
