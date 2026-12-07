use std::sync::Arc;

use arrow_array::{Float64Array, Int8Array, StringArray};
use opendo_commands::{register_egen, register_sorting, DataState, Registry};
use opendo_data::StorageType;
use opendo_eval::{evaluate, Column};
use opendo_lang::{parse_expression, Context};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn registry() -> Registry<DataState> {
    let mut registry = Registry::new();
    register_egen(&mut registry);
    register_sorting(&mut registry);
    registry
}

fn sample() -> Result<DataState, Box<dyn std::error::Error>> {
    let mut state = DataState::new();
    state.data.add_variable(
        "g",
        StorageType::Byte,
        Arc::new(Int8Array::from(vec![2, 1, 2, 1, 2])),
    )?;
    state.data.add_variable(
        "x",
        StorageType::Double,
        Arc::new(Float64Array::from(vec![
            Some(1.0),
            Some(2.0),
            None,
            Some(6.0),
            Some(5.0),
        ])),
    )?;
    state.data.add_variable(
        "y",
        StorageType::Double,
        Arc::new(Float64Array::from(vec![
            Some(10.0),
            None,
            None,
            Some(20.0),
            Some(30.0),
        ])),
    )?;
    state.data.add_variable(
        "s",
        StorageType::Str(1),
        Arc::new(StringArray::from(vec!["a", "b", "a", "b", "a"])),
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

#[test]
fn whole_dataset_statistics() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "egen m = mean(x)")?;
    ok(&mut state, "egen t = total(x)")?;
    ok(&mut state, "egen n = count(x)")?;
    ok(&mut state, "egen hi = max(x)")?;
    ok(&mut state, "egen lo = min(x)")?;
    ok(&mut state, "egen sd1 = sd(x)")?;
    assert_eq!(numbers(&state, "m")?, vec![Some(3.5); 5]);
    assert_eq!(numbers(&state, "t")?, vec![Some(14.0); 5]);
    assert_eq!(numbers(&state, "n")?, vec![Some(4.0); 5]);
    assert_eq!(numbers(&state, "hi")?, vec![Some(6.0); 5]);
    assert_eq!(numbers(&state, "lo")?, vec![Some(1.0); 5]);
    let sd = numbers(&state, "sd1")?[0].ok_or("missing sd")?;
    assert!((sd - (17.0_f64 / 3.0).sqrt()).abs() < 1e-5);
    assert_eq!(state.data.storage_type("n")?, StorageType::Long);
    assert_eq!(state.data.storage_type("m")?, StorageType::Float);
    Ok(())
}

#[test]
fn by_option_and_prefixes() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "egen m = mean(x), by(g)")?;
    assert_eq!(
        numbers(&state, "m")?,
        vec![Some(3.0), Some(4.0), Some(3.0), Some(4.0), Some(3.0)]
    );
    assert_eq!(rc(&mut state, "by g: egen z = mean(x)"), Some(5));
    ok(&mut state, "sort g")?;
    ok(&mut state, "by g: egen z = total(y)")?;
    assert_eq!(
        numbers(&state, "z")?,
        vec![Some(20.0), Some(20.0), Some(40.0), Some(40.0), Some(40.0)]
    );
    ok(&mut state, "bysort s: egen c = count(x)")?;
    assert_eq!(state.data.sorted_by(), ["s"]);
    assert_eq!(rc(&mut state, "egen q = mean(x), by(g)"), None);
    Ok(())
}

#[test]
fn sd_and_all_missing_groups() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "egen sd1 = sd(y), by(g)")?;
    let values = numbers(&state, "sd1")?;
    assert_eq!(values[1], None);
    assert_eq!(values[3], None);
    for row in [0, 2, 4] {
        let value = values[row].ok_or("missing sd")?;
        assert!((value - 200.0_f64.sqrt()).abs() < 1e-5);
    }
    Ok(())
}

#[test]
fn if_restricts_the_calculation_and_blanks_other_rows() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "egen m = mean(x) if g == 2")?;
    assert_eq!(
        numbers(&state, "m")?,
        vec![Some(3.0), None, Some(3.0), None, Some(3.0)]
    );
    Ok(())
}

#[test]
fn group_and_tag() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "egen k = group(s g)")?;
    assert_eq!(
        numbers(&state, "k")?,
        vec![Some(1.0), Some(2.0), Some(1.0), Some(2.0), Some(1.0)]
    );
    ok(&mut state, "egen first = tag(g)")?;
    assert_eq!(
        numbers(&state, "first")?,
        vec![Some(1.0), Some(1.0), Some(0.0), Some(0.0), Some(0.0)]
    );
    assert_eq!(state.data.storage_type("first")?, StorageType::Byte);
    Ok(())
}

#[test]
fn group_skips_missing_unless_asked() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "egen k = group(x)")?;
    assert_eq!(
        numbers(&state, "k")?,
        vec![Some(1.0), Some(2.0), None, Some(4.0), Some(3.0)]
    );
    ok(&mut state, "egen k2 = group(x), missing")?;
    assert_eq!(numbers(&state, "k2")?[2], Some(5.0));
    Ok(())
}

#[test]
fn row_functions() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "egen rm = rowmean(x y)")?;
    ok(&mut state, "egen rt = rowtotal(x y)")?;
    ok(&mut state, "egen rt2 = rowtotal(x y), missing")?;
    assert_eq!(
        numbers(&state, "rm")?,
        vec![Some(5.5), Some(2.0), None, Some(13.0), Some(17.5)]
    );
    assert_eq!(
        numbers(&state, "rt")?,
        vec![Some(11.0), Some(2.0), Some(0.0), Some(26.0), Some(35.0)]
    );
    assert_eq!(numbers(&state, "rt2")?[2], None);
    Ok(())
}

#[test]
fn errors() -> TestResult {
    let mut state = sample()?;
    assert_eq!(rc(&mut state, "egen a = bogus(x)"), Some(133));
    assert_eq!(rc(&mut state, "egen x = mean(y)"), Some(110));
    assert_eq!(rc(&mut state, "egen a = mean(s)"), Some(109));
    assert_eq!(rc(&mut state, "egen a = mean(nope)"), Some(111));
    assert_eq!(rc(&mut state, "egen a = group(x), by(g)"), Some(190));
    assert_eq!(rc(&mut state, "egen a mean(x)"), Some(198));
    Ok(())
}

#[test]
fn missing_count_message() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "egen k = group(x)")?;
    assert_eq!(state.output, "(1 missing value generated)\n");
    Ok(())
}

fn close(actual: &[Option<f64>], expected: &[Option<f64>]) -> bool {
    actual.len() == expected.len()
        && actual.iter().zip(expected).all(|pair| match pair {
            (Some(a), Some(b)) => (a - b).abs() < 1e-5,
            (None, None) => true,
            _ => false,
        })
}

fn moments(values: &[Option<f64>]) -> (f64, f64) {
    let present: Vec<f64> = values.iter().flatten().copied().collect();
    let n = present.len() as f64;
    let mean = present.iter().sum::<f64>() / n;
    let var = present.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0);
    (mean, var.sqrt())
}

#[test]
fn std_standardizes() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "egen z = std(x)")?;
    let z = numbers(&state, "z")?;
    assert_eq!(z[2], None);
    let (mean, sd) = moments(&z);
    assert!(mean.abs() < 1e-5 && (sd - 1.0).abs() < 1e-5);
    ok(&mut state, "egen w = std(x), mean(10) std(2)")?;
    let (mean, sd) = moments(&numbers(&state, "w")?);
    assert!((mean - 10.0).abs() < 1e-5 && (sd - 2.0).abs() < 1e-5);
    ok(&mut state, "egen v = std(x) if g == 2")?;
    assert_eq!(numbers(&state, "v")?[1], None);
    Ok(())
}

#[test]
fn std_by_group() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "egen z = std(y), by(g)")?;
    let h = 1.0 / 2f64.sqrt();
    assert!(close(
        &numbers(&state, "z")?,
        &[Some(-h), None, None, None, Some(h)]
    ));
    Ok(())
}

#[test]
fn percentiles() -> TestResult {
    let mut state = sample()?;
    ok(&mut state, "egen m = median(x)")?;
    assert!(close(&numbers(&state, "m")?, &[Some(3.5); 5]));
    ok(&mut state, "egen p25 = pctile(x), p(25)")?;
    assert!(close(&numbers(&state, "p25")?, &[Some(1.5); 5]));
    ok(&mut state, "egen p90 = pctile(y), p(90)")?;
    assert!(close(&numbers(&state, "p90")?, &[Some(30.0); 5]));
    ok(&mut state, "egen pd = pctile(y)")?;
    assert!(close(&numbers(&state, "pd")?, &[Some(20.0); 5]));
    ok(&mut state, "egen gm = median(x), by(g)")?;
    assert!(close(
        &numbers(&state, "gm")?,
        &[Some(3.0), Some(4.0), Some(3.0), Some(4.0), Some(3.0)]
    ));
    ok(&mut state, "egen im = median(x) in 1/2")?;
    assert!(close(
        &numbers(&state, "im")?,
        &[Some(1.5), Some(1.5), None, None, None]
    ));
    Ok(())
}

#[test]
fn percentile_rejects_bad_p() -> TestResult {
    let mut state = sample()?;
    assert_eq!(rc(&mut state, "egen a = pctile(x), p(0)"), Some(198));
    assert_eq!(rc(&mut state, "egen a = pctile(x), p(100)"), Some(198));
    Ok(())
}
