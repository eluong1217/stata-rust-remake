use std::sync::Arc;

use arrow_array::{Float64Array, Int8Array, StringArray};
use opendo_commands::{register_io, register_labels, DataState, Registry};
use opendo_data::StorageType;
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn registry() -> Registry<DataState> {
    let mut registry = Registry::new();
    register_labels(&mut registry);
    register_io(&mut registry);
    opendo_commands::register_structural(&mut registry);
    registry
}

fn state(test: &str) -> Result<DataState, Box<dyn std::error::Error>> {
    let directory = std::env::temp_dir().join(format!("opendo-labels-{test}"));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory)?;
    let mut state = DataState::new();
    state.directory = Some(directory);
    state.data.add_variable(
        "sex",
        StorageType::Byte,
        Arc::new(Int8Array::from(vec![0, 1, 2])),
    )?;
    state.data.add_variable(
        "x",
        StorageType::Double,
        Arc::new(Float64Array::from(vec![1.5, 2.0, 3.0])),
    )?;
    state.data.add_variable(
        "s",
        StorageType::Str(3),
        Arc::new(StringArray::from(vec!["a", "b", "c"])),
    )?;
    Ok(state)
}

fn run(state: &mut DataState, line: &str) -> Result<(), opendo_lang::StataError> {
    registry().execute(line, state, Context::default())
}

fn rc(state: &mut DataState, line: &str) -> Option<i32> {
    run(state, line).err().map(|e| e.rc)
}

#[test]
fn define_list_matches_real_stata_layout() -> TestResult {
    let mut state = state("define")?;
    run(
        &mut state,
        "label define sexlbl 0 \"male\" 1 \"female\" 2 \"other\"",
    )?;
    run(&mut state, "label values sex sexlbl")?;
    run(&mut state, "label list")?;
    assert_eq!(
        state.output,
        "sexlbl:\n           0 male\n           1 female\n           2 other\n"
    );
    assert_eq!(state.data.variable("sex")?.value_label(), Some("sexlbl"));
    Ok(())
}

#[test]
fn define_options() -> TestResult {
    let mut state = state("options")?;
    run(&mut state, "label define l 1 \"one\"")?;
    assert_eq!(rc(&mut state, "label define l 2 \"two\""), Some(110));
    run(&mut state, "label define l 2 \"two\", add")?;
    assert_eq!(rc(&mut state, "label define l 2 \"dos\", add"), Some(180));
    run(&mut state, "label define l 2 \"dos\", modify")?;
    run(&mut state, "label define l 9 \"nine\", replace")?;
    let table = &state.data.value_labels()["l"];
    assert_eq!(table.len(), 1);
    assert_eq!(table[&9], "nine");
    assert_eq!(
        rc(&mut state, "label define l 1.5 \"x\", modify"),
        Some(198)
    );
    assert_eq!(rc(&mut state, "label define l 1 \"x\", bogus"), Some(198));
    Ok(())
}

#[test]
fn values_variable_and_drop() -> TestResult {
    let mut state = state("values")?;
    run(&mut state, "label variable x \"The x\"")?;
    assert_eq!(state.data.variable("x")?.label(), "The x");
    run(&mut state, "label var x")?;
    assert_eq!(state.data.variable("x")?.label(), "");
    run(&mut state, "label data \"My data\"")?;
    assert_eq!(state.data.label(), "My data");
    assert_eq!(rc(&mut state, "label values s lbl"), Some(109));
    run(&mut state, "label values sex lbl")?;
    run(&mut state, "label values sex")?;
    assert_eq!(state.data.variable("sex")?.value_label(), None);
    run(&mut state, "label define lbl 1 \"a\"")?;
    run(&mut state, "label drop lbl")?;
    assert_eq!(rc(&mut state, "label list lbl"), Some(111));
    assert_eq!(rc(&mut state, "label drop lbl"), Some(111));
    assert_eq!(rc(&mut state, "label bogus"), Some(198));
    Ok(())
}

#[test]
fn notes_match_real_stata_layout() -> TestResult {
    let mut state = state("notes")?;
    run(&mut state, "notes: first dataset note")?;
    run(&mut state, "notes sex: variable note, with comma")?;
    run(&mut state, "notes")?;
    let lines: Vec<&str> = state.output.lines().filter(|l| !l.is_empty()).collect();
    assert_eq!(
        lines,
        [
            "_dta:",
            "  1.  first dataset note",
            "sex:",
            "  1.  variable note, with comma"
        ]
    );
    run(&mut state, "notes drop sex")?;
    assert!(state.data.variable("sex")?.notes().is_empty());
    run(&mut state, "notes drop _dta")?;
    assert!(state.data.notes().is_empty());
    assert_eq!(rc(&mut state, "notes drop"), Some(100));
    Ok(())
}

#[test]
fn format_sets_and_validates() -> TestResult {
    let mut state = state("format")?;
    run(&mut state, "format x %9.2f")?;
    assert_eq!(state.data.variable("x")?.format(), "%9.2f");
    run(&mut state, "format s %-8s")?;
    assert_eq!(rc(&mut state, "format x %9.0q"), Some(120));
    assert_eq!(rc(&mut state, "format s %9.0g"), Some(120));
    assert_eq!(rc(&mut state, "format x"), Some(198));
    Ok(())
}

#[test]
fn saved_dta_keeps_labels_notes_and_formats() -> TestResult {
    let mut state = state("roundtrip")?;
    run(&mut state, "label define sexlbl 0 \"male\" 1 \"female\"")?;
    run(&mut state, "label values sex sexlbl")?;
    run(&mut state, "label variable x \"The x\"")?;
    run(&mut state, "format x %9.2f")?;
    run(&mut state, "notes: dataset note")?;
    run(&mut state, "notes x: x note")?;
    run(&mut state, "save out")?;
    run(&mut state, "clear")?;
    run(&mut state, "use out")?;
    assert_eq!(state.data.value_labels()["sexlbl"][&1], "female");
    assert_eq!(state.data.variable("sex")?.value_label(), Some("sexlbl"));
    assert_eq!(state.data.variable("x")?.label(), "The x");
    assert_eq!(state.data.variable("x")?.format(), "%9.2f");
    assert_eq!(state.data.notes(), ["dataset note"]);
    assert_eq!(state.data.variable("x")?.notes(), ["x note"]);
    Ok(())
}

fn label_text(state: &DataState, name: &str, value: i32) -> String {
    state.data.value_labels()[name][&value].clone()
}

#[test]
fn numlabel_add_remove_and_mask() -> TestResult {
    let mut state = state("numlabel")?;
    run(&mut state, "label define yn 0 no 1 yes")?;
    run(&mut state, "label define other 2 maybe")?;
    run(&mut state, "numlabel yn, add")?;
    assert_eq!(label_text(&state, "yn", 1), "1. yes");
    assert_eq!(label_text(&state, "other", 2), "maybe");
    let before = state.output.len();
    run(&mut state, "numlabel yn, add")?;
    assert_eq!(label_text(&state, "yn", 1), "1. yes");
    assert_eq!(state.output[before..], *"(no value label to be modified)\n");
    run(&mut state, "numlabel yn, remove")?;
    assert_eq!(label_text(&state, "yn", 1), "yes");
    run(&mut state, "numlabel, add mask(\"#) \")")?;
    assert_eq!(label_text(&state, "yn", 0), "0) no");
    assert_eq!(label_text(&state, "other", 2), "2) maybe");
    run(&mut state, "numlabel _all, remove mask(\"#) \")")?;
    assert_eq!(label_text(&state, "other", 2), "maybe");
    assert_eq!(rc(&mut state, "numlabel nolbl, add"), Some(111));
    assert_eq!(rc(&mut state, "numlabel yn"), Some(198));
    Ok(())
}
