use std::sync::Arc;

use arrow_array::{Float64Array, Int8Array, StringArray};
use opendo_commands::{register_aggregation, register_conversion, DataState, Registry};
use opendo_data::StorageType;
use opendo_eval::Column;
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn state() -> Result<DataState, Box<dyn std::error::Error>> {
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
            Some(4.0),
            Some(5.0),
        ])),
    )?;
    state.data.add_variable(
        "s",
        StorageType::Str(3),
        Arc::new(StringArray::from(vec!["b", "a", "b", "a", "c"])),
    )?;
    Ok(state)
}

fn run(state: &mut DataState, line: &str) -> Result<Vec<String>, (i32, String)> {
    let mut registry = Registry::new();
    register_aggregation(&mut registry);
    register_conversion(&mut registry);
    let before = state.output.len();
    registry
        .execute(line, state, Context::default())
        .map_err(|e| (e.rc, e.message))?;
    Ok(state.output[before..].lines().map(str::to_string).collect())
}

fn numbers(state: &DataState, name: &str) -> Result<Vec<Option<f64>>, Box<dyn std::error::Error>> {
    match opendo_commands_column(state, name)? {
        Column::Numeric(values) => Ok(values.iter().map(|v| v.as_number()).collect()),
        Column::Text(_) => Err("text".into()),
    }
}

fn texts(state: &DataState, name: &str) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    match opendo_commands_column(state, name)? {
        Column::Text(values) => Ok(values),
        Column::Numeric(_) => Err("numeric".into()),
    }
}

fn opendo_commands_column(state: &DataState, name: &str) -> Result<Column, opendo_eval::EvalError> {
    opendo_eval::evaluate(&opendo_lang::Expr::Variable(name.to_string()), &state.data)
}

#[test]
fn collapse_by_group_computes_statistics() -> TestResult {
    let mut state = state()?;
    run(
        &mut state,
        "collapse (mean) m=x (sum) t=x (count) n=x (max) hi=x (first) f=s, by(g)",
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        state.data.variable_names().collect::<Vec<_>>(),
        ["g", "m", "t", "n", "hi", "f"]
    );
    assert_eq!(numbers(&state, "g")?, [Some(1.0), Some(2.0)]);
    assert_eq!(numbers(&state, "m")?, [Some(3.0), Some(3.0)]);
    assert_eq!(numbers(&state, "t")?, [Some(6.0), Some(6.0)]);
    assert_eq!(numbers(&state, "n")?, [Some(2.0), Some(2.0)]);
    assert_eq!(numbers(&state, "hi")?, [Some(4.0), Some(5.0)]);
    assert_eq!(texts(&state, "f")?, ["a", "b"]);
    assert_eq!(state.data.storage_type("n")?, StorageType::Long);
    assert_eq!(state.data.sorted_by(), ["g"]);
    Ok(())
}

#[test]
fn collapse_without_by_gives_one_row_and_default_mean() -> TestResult {
    let mut state = state()?;
    run(&mut state, "collapse x").map_err(|e| format!("{e:?}"))?;
    assert_eq!(state.data.n_obs(), 1);
    assert_eq!(numbers(&state, "x")?, [Some(3.0)]);
    Ok(())
}

#[test]
fn collapse_percentiles_and_spread() -> TestResult {
    let mut state = state()?;
    run(
        &mut state,
        "collapse (median) med=x (p25) q1=x (sd) sd=x (iqr) r=x",
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(numbers(&state, "med")?, [Some(3.0)]);
    assert_eq!(numbers(&state, "q1")?, [Some(1.5)]);
    let sd = numbers(&state, "sd")?[0].ok_or("missing")?;
    assert!((sd - (10.0f64 / 3.0).sqrt()).abs() < 1e-5);
    assert_eq!(numbers(&state, "r")?, [Some(3.0)]);
    Ok(())
}

#[test]
fn collapse_errors() -> TestResult {
    let mut state = state()?;
    assert_eq!(
        run(&mut state, "collapse (mean) s").err().map(|e| e.0),
        Some(109)
    );
    assert_eq!(
        run(&mut state, "collapse (bogus) x").err().map(|e| e.0),
        Some(198)
    );
    assert_eq!(
        run(&mut state, "collapse x if g > 100").err().map(|e| e.0),
        Some(2000)
    );
    assert_eq!(run(&mut state, "collapse").err().map(|e| e.0), Some(100));
    Ok(())
}

fn numeric_state(
    columns: &[(&str, Vec<Option<f64>>)],
) -> Result<DataState, Box<dyn std::error::Error>> {
    let mut state = DataState::new();
    for (name, values) in columns {
        state.data.add_variable(
            name,
            StorageType::Double,
            Arc::new(Float64Array::from(values.clone())),
        )?;
    }
    Ok(state)
}

fn weighted_state() -> Result<DataState, Box<dyn std::error::Error>> {
    numeric_state(&[
        (
            "g",
            vec![Some(1.0), Some(1.0), Some(1.0), Some(2.0), Some(2.0)],
        ),
        ("x", vec![Some(1.0), Some(2.0), Some(4.0), Some(3.0), None]),
        (
            "w",
            vec![Some(1.0), Some(2.0), Some(3.0), Some(2.0), Some(5.0)],
        ),
    ])
}

fn expanded_state() -> Result<DataState, Box<dyn std::error::Error>> {
    let source = weighted_state()?;
    let (g, x, w) = (
        numbers(&source, "g")?,
        numbers(&source, "x")?,
        numbers(&source, "w")?,
    );
    let mut rows = (Vec::new(), Vec::new());
    for row in 0..g.len() {
        for _ in 0..w[row].unwrap_or_default() as usize {
            rows.0.push(g[row]);
            rows.1.push(x[row]);
        }
    }
    numeric_state(&[("g", rows.0), ("x", rows.1)])
}

const SPEC: &str = "(mean) m=x (sum) t=x (count) n=x (sd) sd=x (median) med=x (rawsum) raw=x";

fn assert_close(actual: Vec<Option<f64>>, expected: &[Option<f64>]) {
    assert_eq!(actual.len(), expected.len());
    for (a, e) in actual.iter().zip(expected) {
        match (a, e) {
            (Some(a), Some(e)) => assert!((a - e).abs() < 1e-9, "{a} vs {e}"),
            _ => assert_eq!(a, e),
        }
    }
}

#[test]
fn collapse_analytic_and_probability_weights_use_weighted_means() -> TestResult {
    for (word, sum, count) in [("aw", 17.0 / 2.0, 3.0), ("pw", 17.0, 6.0)] {
        let mut state = weighted_state()?;
        let line =
            format!("collapse (mean) m=x (sum) t=x (count) n=x (rawsum) raw=x [{word}=w], by(g)");
        run(&mut state, &line).map_err(|e| format!("{e:?}"))?;
        assert_close(numbers(&state, "m")?, &[Some(17.0 / 6.0), Some(3.0)]);
        assert_close(numbers(&state, "t")?[..1].to_vec(), &[Some(sum)]);
        assert_close(numbers(&state, "n")?[..1].to_vec(), &[Some(count)]);
        assert_close(numbers(&state, "raw")?, &[Some(7.0), Some(3.0)]);
    }
    let mut state = weighted_state()?;
    run(&mut state, "collapse (mean) m=x [weight=w], by(g)").map_err(|e| format!("{e:?}"))?;
    assert_close(numbers(&state, "m")?, &[Some(17.0 / 6.0), Some(3.0)]);
    Ok(())
}

#[test]
fn collapse_frequency_weights_match_expanded_data() -> TestResult {
    let mut weighted = weighted_state()?;
    run(&mut weighted, &format!("collapse {SPEC} [fw=w], by(g)")).map_err(|e| format!("{e:?}"))?;
    let mut expanded = expanded_state()?;
    run(&mut expanded, &format!("collapse {SPEC}, by(g)")).map_err(|e| format!("{e:?}"))?;
    for name in ["m", "t", "n", "sd", "med"] {
        assert_close(numbers(&weighted, name)?, &numbers(&expanded, name)?);
    }
    assert_close(numbers(&weighted, "raw")?, &[Some(7.0), Some(3.0)]);
    Ok(())
}

#[test]
fn collapse_rejects_excluded_weighted_statistics_and_bad_weights() -> TestResult {
    let rc = |line: &str| -> Result<Option<i32>, Box<dyn std::error::Error>> {
        let mut state = weighted_state()?;
        Ok(run(&mut state, line).err().map(|e| e.0))
    };
    assert_eq!(rc("collapse (sd) x [pw=w]")?, Some(135));
    assert_eq!(rc("collapse (semean) x [pw=w]")?, Some(135));
    assert_eq!(rc("collapse (semean) x [iw=w]")?, Some(135));
    assert_eq!(rc("collapse (sd) x [iw=w]")?, None);
    assert_eq!(rc("collapse (mean) x [fw=w/2]")?, Some(401));
    assert_eq!(rc("collapse (mean) x [aw=-w]")?, Some(402));
    assert_eq!(rc("collapse (mean) x [iw=-w]")?, None);
    Ok(())
}

#[test]
fn contract_counts_combinations() -> TestResult {
    let mut state = state()?;
    run(&mut state, "contract g, freq(n) percent(p)").map_err(|e| format!("{e:?}"))?;
    assert_eq!(numbers(&state, "g")?, [Some(1.0), Some(2.0)]);
    assert_eq!(numbers(&state, "n")?, [Some(2.0), Some(3.0)]);
    assert_eq!(numbers(&state, "p")?, [Some(40.0), Some(60.0)]);
    assert_eq!(state.data.variable("p")?.format(), "%8.2f");
    Ok(())
}

#[test]
fn contract_defaults_to_freq_name() -> TestResult {
    let mut state = state()?;
    run(&mut state, "contract s").map_err(|e| format!("{e:?}"))?;
    assert_eq!(numbers(&state, "_freq")?, [Some(2.0), Some(2.0), Some(1.0)]);
    Ok(())
}

#[test]
fn duplicates_report_prints_copies_table() -> TestResult {
    let mut state = state()?;
    let lines = run(&mut state, "duplicates report g").map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        lines,
        [
            "Duplicates in terms of g",
            "",
            "--------------------------------------",
            "   Copies | Observations       Surplus",
            "----------+---------------------------",
            "        2 |            2             1",
            "        3 |            3             2",
            "--------------------------------------",
        ]
    );
    Ok(())
}

#[test]
fn duplicates_tag_and_drop() -> TestResult {
    let mut state = state()?;
    run(&mut state, "duplicates tag g, gen(d)").map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        numbers(&state, "d")?,
        [Some(2.0), Some(1.0), Some(2.0), Some(1.0), Some(2.0)]
    );
    assert_eq!(
        run(&mut state, "duplicates drop g").err().map(|e| e.0),
        Some(198)
    );
    let lines = run(&mut state, "duplicates drop g, force").map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        lines.last().map(String::as_str),
        Some("(3 observations deleted)")
    );
    assert_eq!(numbers(&state, "x")?, [Some(1.0), Some(2.0)]);
    Ok(())
}

#[test]
fn encode_assigns_sorted_codes_and_label() -> TestResult {
    let mut state = state()?;
    run(&mut state, "encode s, gen(sn)").map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        numbers(&state, "sn")?,
        [Some(2.0), Some(1.0), Some(2.0), Some(1.0), Some(3.0)]
    );
    assert_eq!(state.data.variable("sn")?.value_label(), Some("sn"));
    assert_eq!(state.data.value_labels()["sn"][&3], "c");
    run(&mut state, "decode sn, gen(back)").map_err(|e| format!("{e:?}"))?;
    assert_eq!(texts(&state, "back")?, ["b", "a", "b", "a", "c"]);
    assert_eq!(
        run(&mut state, "encode x, gen(z)").err().map(|e| e.0),
        Some(109)
    );
    assert_eq!(
        run(&mut state, "decode g, gen(z)").err().map(|e| e.0),
        Some(182)
    );
    Ok(())
}

fn text_state(values: Vec<&str>) -> Result<DataState, Box<dyn std::error::Error>> {
    let mut state = DataState::new();
    let width = values.iter().map(|v| v.len()).max().unwrap_or(1) as u16;
    state.data.add_variable(
        "v",
        StorageType::Str(width),
        Arc::new(StringArray::from(values)),
    )?;
    Ok(state)
}

#[test]
fn destring_picks_smallest_type() -> TestResult {
    let mut state = text_state(vec!["1", " 22", "", "-3"])?;
    let lines = run(&mut state, "destring v, replace").map_err(|e| format!("{e:?}"))?;
    assert_eq!(lines, ["v: all characters numeric; replaced as byte"]);
    assert_eq!(state.data.storage_type("v")?, StorageType::Byte);
    assert_eq!(
        numbers(&state, "v")?,
        [Some(1.0), Some(22.0), None, Some(-3.0)]
    );
    let mut state = text_state(vec!["1.5", "300"])?;
    run(&mut state, "destring v, gen(w)").map_err(|e| format!("{e:?}"))?;
    assert_eq!(state.data.storage_type("w")?, StorageType::Double);
    assert!(state.data.has_variable("v"));
    Ok(())
}

#[test]
fn destring_ignore_and_force() -> TestResult {
    let mut state = text_state(vec!["$1,000", "$25"])?;
    let lines =
        run(&mut state, "destring v, replace ignore(\"$,\")").map_err(|e| format!("{e:?}"))?;
    assert_eq!(lines.len(), 1);
    assert!(lines[0].contains("replaced as int"));
    assert_eq!(numbers(&state, "v")?, [Some(1000.0), Some(25.0)]);

    let mut state = text_state(vec!["1", "abc"])?;
    assert_eq!(
        run(&mut state, "destring v, replace").err().map(|e| e.0),
        Some(7)
    );
    run(&mut state, "destring v, replace force").map_err(|e| format!("{e:?}"))?;
    assert_eq!(numbers(&state, "v")?, [Some(1.0), None]);
    Ok(())
}

#[test]
fn tostring_converts_and_checks_reversibility() -> TestResult {
    let mut state = state()?;
    let lines = run(&mut state, "tostring g, replace").map_err(|e| format!("{e:?}"))?;
    assert_eq!(lines, ["g was byte now str1"]);
    assert_eq!(texts(&state, "g")?, ["2", "1", "2", "1", "2"]);
    run(&mut state, "tostring x, gen(xs)").map_err(|e| format!("{e:?}"))?;
    assert_eq!(texts(&state, "xs")?, ["1", "2", "", "4", "5"]);
    assert_eq!(state.data.storage_type("xs")?, StorageType::Str(1));
    Ok(())
}

#[test]
fn tostring_rejects_lossy_conversion_without_force() -> TestResult {
    let mut state = DataState::new();
    state.data.add_variable(
        "x",
        StorageType::Double,
        Arc::new(Float64Array::from(vec![1.0 / 3.0])),
    )?;
    assert_eq!(
        run(&mut state, "tostring x, replace").err().map(|e| e.0),
        Some(198)
    );
    run(&mut state, "tostring x, replace force").map_err(|e| format!("{e:?}"))?;
    assert!(texts(&state, "x")?[0].starts_with('.'));
    Ok(())
}
