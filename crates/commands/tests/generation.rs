use std::sync::Arc;

use arrow_array::{Float64Array, Int8Array, StringArray};
use opendo_commands::{register_generation, register_sorting, DataState, Registry};
use opendo_data::StorageType;
use opendo_eval::{evaluate, Column};
use opendo_lang::{parse_expression, Context};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn registry() -> Registry<DataState> {
    let mut registry = Registry::new();
    register_generation(&mut registry);
    register_sorting(&mut registry);
    registry
}

fn sample() -> Result<DataState, Box<dyn std::error::Error>> {
    let mut state = DataState::new();
    state.data.add_variable(
        "id",
        StorageType::Byte,
        Arc::new(Int8Array::from(vec![3, 1, 2, 1])),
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
        Arc::new(StringArray::from(vec!["c", "a", "b", "d"])),
    )?;
    Ok(state)
}

fn run(state: &mut DataState, line: &str) -> Result<(), (i32, String)> {
    registry()
        .execute(line, state, Context::default())
        .map_err(|e| (e.rc, e.message))
}

fn ok(state: &mut DataState, line: &str) -> TestResult {
    run(state, line).map_err(|e| format!("{line}: r({}) {}", e.0, e.1))?;
    Ok(())
}

fn rc(state: &mut DataState, line: &str) -> Option<i32> {
    run(state, line).err().map(|e| e.0)
}

fn numbers(state: &DataState, name: &str) -> Result<Vec<Option<f64>>, Box<dyn std::error::Error>> {
    match evaluate(&parse_expression(name)?, &state.data)? {
        Column::Numeric(values) => Ok(values.iter().map(|v| v.as_number()).collect()),
        Column::Text(_) => Err("not numeric".into()),
    }
}

fn texts(state: &DataState, name: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    match evaluate(&parse_expression(name)?, &state.data)? {
        Column::Text(values) => Ok(values),
        Column::Numeric(_) => Err("not text".into()),
    }
}

fn storage(state: &DataState, name: &str) -> Result<StorageType, Box<dyn std::error::Error>> {
    Ok(state.data.storage_type(name)?)
}

#[test]
fn generate_defaults_to_float_and_honors_types() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "generate x = price * 2")?;
    ok(&mut state, "gen double y = id / 3")?;
    ok(&mut state, "gen byte z = id")?;
    ok(&mut state, "gen s = name + \"xy\"")?;
    ok(&mut state, "gen str6 t = name")?;
    assert_eq!(storage(&state, "x")?, StorageType::Float);
    assert_eq!(storage(&state, "y")?, StorageType::Double);
    assert_eq!(storage(&state, "z")?, StorageType::Byte);
    assert_eq!(storage(&state, "s")?, StorageType::Str(3));
    assert_eq!(storage(&state, "t")?, StorageType::Str(6));
    assert_eq!(
        numbers(&state, "x")?,
        [Some(3.0), None, Some(0.0), Some(9.0)]
    );
    assert_eq!(texts(&state, "s")?, ["cxy", "axy", "bxy", "dxy"]);
    Ok(())
}

#[test]
fn generate_leaves_unselected_rows_missing_and_reports() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "gen x = id if id > 1")?;
    ok(&mut state, "gen str2 s = name in 2/3")?;
    assert_eq!(numbers(&state, "x")?, [Some(3.0), None, Some(2.0), None]);
    assert_eq!(texts(&state, "s")?, ["", "a", "b", ""]);
    assert_eq!(
        state.output,
        "(2 missing values generated)\n(2 missing values generated)\n"
    );
    ok(&mut state, "gen w = 1 if id == 3")?;
    assert!(state.output.ends_with("(3 missing values generated)\n"));
    ok(&mut state, "gen v = 1 if id > 0 & id < 3 & price < 1")?;
    ok(&mut state, "gen u = id if id == 3")?;
    assert!(state.output.ends_with("(3 missing values generated)\n"));
    Ok(())
}

#[test]
fn generate_singular_missing_message() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "gen x = 1 if id != 2")?;
    assert_eq!(state.output, "(1 missing value generated)\n");
    Ok(())
}

#[test]
fn generate_errors() -> TestResult {
    let mut state = sample()?;
    assert_eq!(rc(&mut state, "gen id = 1"), Some(110));
    assert_eq!(rc(&mut state, "gen x"), Some(100));
    assert_eq!(rc(&mut state, "gen str5 x = 1"), Some(109));
    assert_eq!(rc(&mut state, "gen byte x = name"), Some(109));
    assert_eq!(rc(&mut state, "gen x = nosuch"), Some(111));
    assert_eq!(rc(&mut state, "gen 1x = 1"), Some(198));
    assert_eq!(rc(&mut state, "gen a b c = 1"), Some(198));
    assert_eq!(rc(&mut state, "gen x = 1, bogus"), Some(198));
    assert_eq!(state.data.n_vars(), 3);
    Ok(())
}

#[test]
fn replace_updates_selected_rows_and_counts_changes() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "replace price = 9 if id == 1")?;
    assert_eq!(
        numbers(&state, "price")?,
        [Some(1.5), Some(9.0), Some(0.0), Some(9.0)]
    );
    assert_eq!(state.output, "(2 real changes made)\n");
    ok(&mut state, "replace price = 9")?;
    assert!(state.output.ends_with("(2 real changes made)\n"));
    ok(&mut state, "replace price = . if id == 3")?;
    assert!(state
        .output
        .ends_with("(1 real change made, 1 to missing)\n"));
    ok(&mut state, "rep name = \"z\" in 1")?;
    assert!(state.output.ends_with("(1 real change made)\n"));
    assert_eq!(texts(&state, "name")?, ["z", "a", "b", "d"]);
    Ok(())
}

#[test]
fn replace_promotes_storage_unless_told_not_to() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "replace id = 1000 in 1")?;
    assert_eq!(storage(&state, "id")?, StorageType::Int);
    ok(&mut state, "replace id = 100000 in 1")?;
    assert_eq!(storage(&state, "id")?, StorageType::Long);
    ok(&mut state, "replace id = 1.5 in 1")?;
    assert_eq!(storage(&state, "id")?, StorageType::Double);
    assert!(state.output.contains("id was long now double\n"));
    let mut small = sample()?;
    ok(&mut small, "replace id = 1.5 in 1")?;
    assert_eq!(storage(&small, "id")?, StorageType::Float);
    ok(&mut state, "replace name = \"abcdef\" in 1")?;
    assert_eq!(storage(&state, "name")?, StorageType::Str(6));
    assert_eq!(texts(&state, "name")?[0], "abcdef");
    let mut small = sample()?;
    ok(&mut small, "replace id = 1000 in 1, nopromote")?;
    assert!(!small.output.contains("was"));
    assert_eq!(storage(&small, "id")?, StorageType::Byte);
    assert_eq!(numbers(&small, "id")?[0], None);
    Ok(())
}

#[test]
fn replace_keeps_float_and_checks_types() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "gen x = 1")?;
    ok(&mut state, "replace x = 0.1")?;
    assert_eq!(storage(&state, "x")?, StorageType::Float);
    assert_eq!(rc(&mut state, "replace x = \"a\""), Some(109));
    assert_eq!(rc(&mut state, "replace name = 1"), Some(109));
    assert_eq!(rc(&mut state, "replace nosuch = 1"), Some(111));
    assert_eq!(rc(&mut state, "replace x"), Some(100));
    assert_eq!(rc(&mut state, "replace x id = 1"), Some(198));
    Ok(())
}

#[test]
fn sort_orders_rows_and_records_keys() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "sort id name")?;
    assert_eq!(texts(&state, "name")?, ["a", "d", "b", "c"]);
    assert_eq!(state.data.sorted_by(), ["id", "name"]);
    ok(&mut state, "so price")?;
    assert_eq!(
        numbers(&state, "price")?,
        [Some(0.0), Some(1.5), Some(4.5), None]
    );
    assert_eq!(rc(&mut state, "sort"), Some(100));
    assert_eq!(rc(&mut state, "sort nosuch"), Some(111));
    Ok(())
}

#[test]
fn sort_places_missing_last_and_is_stable_for_ties() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "sort id")?;
    assert_eq!(texts(&state, "name")?, ["a", "d", "b", "c"]);
    Ok(())
}

#[test]
fn gsort_handles_directions_and_missing() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "gsort -price")?;
    assert_eq!(
        numbers(&state, "price")?,
        [Some(4.5), Some(1.5), Some(0.0), None]
    );
    assert!(state.data.sorted_by().is_empty());
    ok(&mut state, "gsort -price, mfirst")?;
    assert_eq!(
        numbers(&state, "price")?,
        [None, Some(4.5), Some(1.5), Some(0.0)]
    );
    ok(&mut state, "gsort id -name")?;
    assert_eq!(texts(&state, "name")?, ["d", "a", "b", "c"]);
    assert_eq!(state.data.sorted_by(), ["id"]);
    ok(&mut state, "gsort +name")?;
    assert_eq!(texts(&state, "name")?, ["a", "b", "c", "d"]);
    assert_eq!(rc(&mut state, "gsort"), Some(100));
    assert_eq!(rc(&mut state, "gsort -nosuch"), Some(111));
    assert_eq!(rc(&mut state, "gsort id, generate(x)"), Some(198));
    Ok(())
}

#[test]
fn sort_clears_when_columns_are_replaced() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "sort id")?;
    ok(&mut state, "replace id = 5 in 1")?;
    assert!(state.data.sorted_by().is_empty());
    Ok(())
}

#[test]
fn abbreviations_resolve() {
    let registry = registry();
    let name = |word: &str| registry.resolve(word).map(|c| c.name());
    assert_eq!(name("g"), Some("generate"));
    assert_eq!(name("gen"), Some("generate"));
    assert_eq!(name("rep"), Some("replace"));
    assert_eq!(name("so"), Some("sort"));
    assert_eq!(name("gs"), Some("gsort"));
}
