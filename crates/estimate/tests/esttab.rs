use std::error::Error;
use std::sync::Arc;

use arrow_array::Float64Array;
use opendo_commands::{DataState, Registry};
use opendo_data::StorageType;
use opendo_estimate::{register_all, EStore};
use opendo_lang::{Context, StataError};

type TestResult = Result<(), Box<dyn Error>>;

const Y: [f64; 8] = [1.0, 3.0, 2.0, 5.0, 4.0, 7.0, 6.0, 9.0];
const X: [f64; 8] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.5];
const G: [f64; 8] = [1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 2.0, 3.0];

fn setup() -> Result<(Registry<DataState>, DataState), Box<dyn Error>> {
    let mut registry = Registry::new();
    register_all(&mut registry);
    let mut state = DataState::new();
    for (name, values) in [("y", Y), ("x", X), ("g", G)] {
        state.data.add_variable(
            name,
            StorageType::Double,
            Arc::new(Float64Array::from(values.to_vec())),
        )?;
    }
    Ok((registry, state))
}

fn run(
    registry: &Registry<DataState>,
    state: &mut DataState,
    text: &str,
) -> Result<(), StataError> {
    registry.execute(text, state, Context::default())
}

fn printed(
    registry: &Registry<DataState>,
    state: &mut DataState,
    text: &str,
) -> Result<String, Box<dyn Error>> {
    state.output.clear();
    run(registry, state, text)?;
    Ok(state.output.clone())
}

fn models() -> Result<(Registry<DataState>, DataState), Box<dyn Error>> {
    let (registry, mut state) = setup()?;
    run(&registry, &mut state, "label variable x \"Hours worked\"")?;
    run(&registry, &mut state, "label define gl 1 Low 2 Mid 3 High")?;
    run(&registry, &mut state, "label values g gl")?;
    run(&registry, &mut state, "eststo m1: quietly regress y x")?;
    run(&registry, &mut state, "eststo m2: quietly regress y x i.g")?;
    Ok((registry, state))
}

fn stored(state: &DataState, name: &str) -> Result<EStore, Box<dyn Error>> {
    Ok(state
        .stored_estimates
        .get(name)
        .and_then(|boxed| boxed.downcast_ref::<EStore>())
        .ok_or("not stored")?
        .clone())
}

#[test]
fn coefficients_and_standard_errors_match_stored_results() -> TestResult {
    let (registry, mut state) = models()?;
    let store = stored(&state, "m1")?;
    let out = printed(&registry, &mut state, "esttab m1, b(4) se(3) nostar")?;
    let slope = format!("{:.4}", store.b[0]);
    let se = format!("({:.3})", store.v[0][0].sqrt());
    assert!(out
        .lines()
        .any(|l| l.starts_with('x') && l.contains(&slope)));
    assert!(out.lines().any(|l| l.contains(&se)));
    assert!(out.contains("Standard errors in parentheses"));
    assert!(!out.contains("p<"));
    Ok(())
}

#[test]
fn default_cells_show_t_statistics_stars_and_n() -> TestResult {
    let (registry, mut state) = models()?;
    let out = printed(&registry, &mut state, "esttab m1")?;
    assert!(out.contains("t statistics in parentheses"));
    assert!(out.contains("* p<0.05, ** p<0.01, *** p<0.001"));
    assert!(out
        .lines()
        .any(|l| l.starts_with('N') && l.trim_end().ends_with('8')));
    assert!(out.lines().any(|l| l.contains("(1)")));
    assert!(out.lines().any(|l| l.trim() == "y"));
    assert!(out.lines().any(|l| l.starts_with('x') && l.contains("***")));
    Ok(())
}

#[test]
fn star_thresholds_follow_star_option() -> TestResult {
    let (registry, mut state) = models()?;
    let strict = printed(&registry, &mut state, "esttab m1, star(+ 0.0000001)")?;
    assert!(!strict
        .lines()
        .any(|l| l.starts_with('x') && l.contains('+')));
    let loose = printed(&registry, &mut state, "esttab m1, star(# 0.9)")?;
    assert!(loose.lines().any(|l| l.starts_with('x') && l.contains('#')));
    assert!(loose.contains("# p<0.9"));
    Ok(())
}

#[test]
fn label_and_varlabels_change_row_names() -> TestResult {
    let (registry, mut state) = models()?;
    let labelled = printed(&registry, &mut state, "esttab m2, label")?;
    assert!(labelled.contains("Hours worked"));
    assert!(labelled.contains("Mid"));
    assert!(labelled.contains("Constant"));
    let custom = printed(
        &registry,
        &mut state,
        "esttab m2, varlabels(x \"Effort\" _cons \"Intercept\")",
    )?;
    assert!(custom.contains("Effort"));
    assert!(custom.contains("Intercept"));
    Ok(())
}

#[test]
fn drop_and_base_levels() -> TestResult {
    let (registry, mut state) = models()?;
    let all = printed(&registry, &mut state, "esttab m2")?;
    assert!(all
        .lines()
        .any(|l| l.starts_with("1b.g") && l.contains('0')));
    assert!(all.contains("(.)"));
    let no_base = printed(&registry, &mut state, "esttab m2, nobaselevels")?;
    assert!(!no_base.contains("1b.g"));
    assert!(no_base.contains("2.g"));
    let dropped = printed(&registry, &mut state, "esttab m2, drop(*.g)")?;
    assert!(!dropped.contains(".g"));
    let no_constant = printed(&registry, &mut state, "esttab m2, drop(_cons)")?;
    assert!(!no_constant.contains("_cons"));
    Ok(())
}

#[test]
fn header_options_and_statistics_rows() -> TestResult {
    let (registry, mut state) = models()?;
    let out = printed(
        &registry,
        &mut state,
        "esttab m1 m2, mtitles(\"Simple\" \"With groups\") nonumbers r2 title(Results)",
    )?;
    assert!(out.contains("Simple") && out.contains("With groups"));
    assert!(out.contains("Results"));
    assert!(!out.contains("(1)"));
    assert!(out.contains("R-sq"));
    let plain = printed(
        &registry,
        &mut state,
        "esttab m1, noobs nonotes mtitle(\"A\")",
    )?;
    assert!(!plain.lines().any(|l| l.starts_with('N')));
    assert!(!plain.contains("parentheses"));
    assert!(plain.contains(" A"));
    Ok(())
}

#[test]
fn wildcards_expand_in_storage_order() -> TestResult {
    let (registry, mut state) = models()?;
    run(&registry, &mut state, "eststo other: quietly regress x y")?;
    let out = printed(&registry, &mut state, "esttab m*")?;
    assert!(out.contains("(2)"));
    assert!(!out.contains("(3)"));
    let none = run(&registry, &mut state, "esttab zz*")
        .err()
        .ok_or("no error")?;
    assert_eq!(none.rc, 111);
    Ok(())
}

#[test]
fn default_list_is_eststo_models_then_active_estimates() -> TestResult {
    let (registry, mut state) = setup()?;
    run(&registry, &mut state, "quietly regress y x")?;
    let active = printed(&registry, &mut state, "esttab")?;
    assert!(active.contains("(1)"));
    run(&registry, &mut state, "eststo: quietly regress y x")?;
    run(&registry, &mut state, "eststo: quietly regress x y")?;
    let all = printed(&registry, &mut state, "esttab")?;
    assert!(all.contains("(2)"));
    Ok(())
}

#[test]
fn number_formats() -> TestResult {
    let (registry, mut state) = models()?;
    let store = stored(&state, "m1")?;
    let fixed = printed(&registry, &mut state, "esttab m1, b(5) nostar")?;
    assert!(fixed.contains(&format!("{:.5}", store.b[0])));
    let wide = printed(&registry, &mut state, "esttab m1, b(%9.1fc) nostar")?;
    assert!(wide.contains(&format!("{:.1}", store.b[0])));
    let bad = run(&registry, &mut state, "esttab m1, b(zzz)")
        .err()
        .ok_or("no error")?;
    assert_eq!(bad.rc, 198);
    Ok(())
}

#[test]
fn interaction_string_replaces_hash() -> TestResult {
    let (registry, mut state) = models()?;
    run(
        &registry,
        &mut state,
        "eststo m3: quietly regress y c.x#i.g",
    )?;
    let default = printed(&registry, &mut state, "esttab m3, nobaselevels")?;
    assert!(default.contains("c.x # 2.g"));
    let custom = printed(
        &registry,
        &mut state,
        "esttab m3, nobaselevels interaction(\" x \")",
    )?;
    assert!(custom.contains("c.x x 2.g"));
    Ok(())
}

#[test]
fn estpost_results_name_the_missing_option() -> TestResult {
    let (registry, mut state) = setup()?;
    run(&registry, &mut state, "estpost summarize y x")?;
    let error = run(&registry, &mut state, "esttab")
        .err()
        .ok_or("no error")?;
    assert_eq!(error.rc, 198);
    assert!(error.message.contains("cells()"));
    Ok(())
}
