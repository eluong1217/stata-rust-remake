use std::error::Error;
use std::fs;
use std::sync::Arc;

use arrow_array::{Float64Array, Int8Array, StringArray};
use opendo_commands::{register_io, register_merge, DataState, Registry};
use opendo_data::{Dataset, StorageType};
use opendo_eval::Column;
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn Error>>;

fn registry() -> Registry<DataState> {
    let mut registry = Registry::new();
    register_merge(&mut registry);
    register_io(&mut registry);
    registry
}

fn dataset(
    ids: &[Option<i8>],
    name: &str,
    values: &[Option<f64>],
) -> Result<Dataset, Box<dyn Error>> {
    let mut data = Dataset::new();
    data.add_variable(
        "id",
        StorageType::Byte,
        Arc::new(Int8Array::from(ids.to_vec())),
    )?;
    data.add_variable(
        name,
        StorageType::Double,
        Arc::new(Float64Array::from(values.to_vec())),
    )?;
    Ok(data)
}

fn save(dir: &std::path::Path, file: &str, data: Dataset) -> TestResult {
    let mut state = DataState::new();
    state.directory = Some(dir.to_path_buf());
    state.data = data;
    registry().execute(
        &format!("save {file}, replace"),
        &mut state,
        Context::default(),
    )?;
    Ok(())
}

fn setup(
    tag: &str,
    kind_master_ids: &[Option<i8>],
    using_ids: &[Option<i8>],
) -> Result<DataState, Box<dyn Error>> {
    let dir = std::env::temp_dir().join(format!("opendo-merge-{tag}"));
    fs::create_dir_all(&dir)?;
    let using_values: Vec<Option<f64>> = using_ids
        .iter()
        .map(|id| id.map(|v| f64::from(v) * 100.0))
        .collect();
    save(&dir, "using", dataset(using_ids, "u", &using_values)?)?;
    let master_values: Vec<Option<f64>> =
        kind_master_ids.iter().map(|id| id.map(f64::from)).collect();
    let mut state = DataState::new();
    state.directory = Some(dir);
    state.data = dataset(kind_master_ids, "m", &master_values)?;
    Ok(state)
}

fn run(state: &mut DataState, line: &str) -> Result<(), (i32, String)> {
    registry()
        .execute(line, state, Context::default())
        .map_err(|e| (e.rc, e.message))
}

fn numbers(state: &DataState, name: &str) -> Result<Vec<Option<f64>>, Box<dyn Error>> {
    let column =
        opendo_eval::evaluate(&opendo_lang::Expr::Variable(name.to_string()), &state.data)?;
    match column {
        Column::Numeric(values) => Ok(values.iter().map(|v| v.as_number()).collect()),
        Column::Text(_) => Err("text".into()),
    }
}

#[test]
fn one_to_one_reports_table_and_sorts() -> TestResult {
    let mut state = setup(
        "11",
        &[Some(3), Some(1), Some(2)],
        &[Some(2), Some(4), Some(1)],
    )?;
    run(&mut state, "merge 1:1 id using using").map_err(|e| e.1)?;
    let expected = [
        "",
        "    Result                           # of obs.",
        "    -----------------------------------------",
        "    not matched                             2",
        "        from master                         1  (_merge==1)",
        "        from using                          1  (_merge==2)",
        "",
        "    matched                                 2  (_merge==3)",
        "    -----------------------------------------",
        "",
    ]
    .join("\n");
    assert_eq!(state.output, expected);
    assert_eq!(
        numbers(&state, "id")?,
        [Some(1.0), Some(2.0), Some(3.0), Some(4.0)]
    );
    assert_eq!(
        numbers(&state, "m")?,
        [Some(1.0), Some(2.0), Some(3.0), None]
    );
    assert_eq!(
        numbers(&state, "u")?,
        [Some(100.0), Some(200.0), None, Some(400.0)]
    );
    assert_eq!(
        numbers(&state, "_merge")?,
        [Some(3.0), Some(3.0), Some(1.0), Some(2.0)]
    );
    assert_eq!(state.data.sorted_by(), ["id"]);
    assert_eq!(state.data.variable("_merge")?.value_label(), Some("_merge"));
    Ok(())
}

#[test]
fn keep_assert_generate_and_keepusing() -> TestResult {
    let mut state = setup("keep", &[Some(1), Some(2)], &[Some(2), Some(3)])?;
    run(
        &mut state,
        "merge 1:1 id using using, keep(match) gen(flag) noreport keepusing(u)",
    )
    .map_err(|e| e.1)?;
    assert_eq!(state.output, "");
    assert_eq!(numbers(&state, "id")?, [Some(2.0)]);
    assert_eq!(numbers(&state, "flag")?, [Some(3.0)]);
    assert!(!state.data.has_variable("_merge"));

    let mut state = setup("assert", &[Some(1), Some(2)], &[Some(2), Some(3)])?;
    assert_eq!(
        run(&mut state, "merge 1:1 id using using, assert(match)").map_err(|e| e.0),
        Err(9)
    );
    let mut state = setup("assert_ok", &[Some(1), Some(2)], &[Some(2), Some(3)])?;
    run(
        &mut state,
        "merge 1:1 id using using, assert(master match using) nogenerate",
    )
    .map_err(|e| e.1)?;
    assert!(!state.data.has_variable("_merge"));
    assert_eq!(state.data.n_obs(), 3);
    Ok(())
}

#[test]
fn many_to_one_and_one_to_many() -> TestResult {
    let mut state = setup("m1", &[Some(1), Some(1), Some(2)], &[Some(1), Some(3)])?;
    run(&mut state, "merge m:1 id using using, noreport").map_err(|e| e.1)?;
    assert_eq!(
        numbers(&state, "u")?,
        [Some(100.0), Some(100.0), None, Some(300.0)]
    );
    assert_eq!(
        numbers(&state, "_merge")?,
        [Some(3.0), Some(3.0), Some(1.0), Some(2.0)]
    );

    let mut state = setup("1m", &[Some(1), Some(2)], &[Some(1), Some(1), Some(2)])?;
    run(&mut state, "merge 1:m id using using, noreport").map_err(|e| e.1)?;
    assert_eq!(state.data.n_obs(), 3);
    assert_eq!(numbers(&state, "m")?, [Some(1.0), Some(1.0), Some(2.0)]);

    let mut state = setup("dup_master", &[Some(1), Some(1)], &[Some(1)])?;
    assert_eq!(
        run(&mut state, "merge 1:1 id using using").map_err(|e| e.0),
        Err(459)
    );
    let mut state = setup("dup_using", &[Some(1)], &[Some(1), Some(1)])?;
    assert_eq!(
        run(&mut state, "merge m:1 id using using").map_err(|e| e.0),
        Err(459)
    );
    Ok(())
}

#[test]
fn merge_errors() -> TestResult {
    let mut state = setup("errors", &[Some(1)], &[Some(1)])?;
    assert_eq!(
        run(&mut state, "merge 1:1 nope using using").map_err(|e| e.0),
        Err(111)
    );
    assert_eq!(
        run(&mut state, "merge 1:1 id using missing").map_err(|e| e.0),
        Err(601)
    );
    assert_eq!(
        run(&mut state, "merge m:m id using using").map_err(|e| e.0),
        Err(198)
    );
    assert_eq!(
        run(&mut state, "merge 1:1 id using using, bogus").map_err(|e| e.0),
        Err(198)
    );
    run(&mut state, "merge 1:1 id using using, noreport").map_err(|e| e.1)?;
    assert_eq!(
        run(&mut state, "merge 1:1 id using using").map_err(|e| e.0),
        Err(110)
    );
    Ok(())
}

#[test]
fn missing_keys_match_each_other() -> TestResult {
    let mut state = setup("missing", &[Some(1), None], &[None, Some(1)])?;
    run(&mut state, "merge 1:1 id using using, noreport").map_err(|e| e.1)?;
    assert_eq!(numbers(&state, "_merge")?, [Some(3.0), Some(3.0)]);
    assert_eq!(numbers(&state, "id")?, [Some(1.0), None]);
    Ok(())
}

#[test]
fn append_stacks_and_fills() -> TestResult {
    let mut state = setup("append", &[Some(1), Some(2)], &[Some(5)])?;
    run(&mut state, "append using using, generate(src)").map_err(|e| e.1)?;
    assert_eq!(numbers(&state, "id")?, [Some(1.0), Some(2.0), Some(5.0)]);
    assert_eq!(numbers(&state, "m")?, [Some(1.0), Some(2.0), None]);
    assert_eq!(numbers(&state, "u")?, [None, None, Some(500.0)]);
    assert_eq!(numbers(&state, "src")?, [Some(0.0), Some(0.0), Some(1.0)]);
    assert_eq!(
        run(&mut state, "append using using, generate(src)").map_err(|e| e.0),
        Err(110)
    );
    assert_eq!(
        run(&mut state, "append using nothere").map_err(|e| e.0),
        Err(601)
    );
    assert_eq!(run(&mut state, "append").map_err(|e| e.0), Err(100));
    Ok(())
}

#[test]
fn append_type_mismatch_needs_force() -> TestResult {
    let mut state = setup("append_type", &[Some(1)], &[Some(2)])?;
    let dir = state.directory.clone().ok_or("directory")?;
    let mut text = Dataset::new();
    text.add_variable(
        "id",
        StorageType::Str(3),
        Arc::new(StringArray::from(vec!["x"])),
    )?;
    save(&dir, "texty", text)?;
    assert_eq!(
        run(&mut state, "append using texty").map_err(|e| e.0),
        Err(106)
    );
    run(&mut state, "append using texty, force").map_err(|e| e.1)?;
    assert_eq!(numbers(&state, "id")?, [Some(1.0), None]);
    Ok(())
}
