use std::error::Error;
use std::io::BufReader;
use std::path::Path;
use std::sync::Arc;

use arrow_array::Float64Array;
use opendo_commands::{DataState, Registry};
use opendo_data::{dataset_from_dta, StorageType};
use opendo_dta::read_dta;
use opendo_estimate::{fixed_effects, random_effects, register_panel, EStore, PanelOptions, Vce};
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn Error>>;

const ID: [f64; 18] = [
    1., 1., 1., 2., 2., 2., 2., 3., 3., 4., 4., 4., 4., 4., 5., 5., 5., 5.,
];
const Y: [f64; 18] = [
    3., 5., 6., 13., 12., 15., 14., 4., 7., 21., 19., 24., 22., 25., 9., 8., 12., 10.,
];
const X: [f64; 18] = [
    1., 2., 4., 2., 4., 3., 5., 6., 5., 8., 7., 9., 6., 10., 3., 2., 5., 4.,
];
const Z: [f64; 18] = [
    0.5, 1., 0., 2., 1., 1., 0., 3., 4., 2., 1., 3., 2., 4., 1., 2., 0., 3.,
];

fn registry() -> Registry<DataState> {
    let mut registry = Registry::new();
    register_panel(&mut registry);
    registry
}

fn state() -> Result<DataState, Box<dyn Error>> {
    let mut state = DataState::new();
    for (name, values) in [("id", ID), ("y", Y), ("x", X), ("z", Z)] {
        state.data.add_variable(
            name,
            StorageType::Double,
            Arc::new(Float64Array::from(values.to_vec())),
        )?;
    }
    Ok(state)
}

fn store(state: &DataState) -> Result<&EStore, Box<dyn Error>> {
    state
        .estimates
        .as_ref()
        .and_then(|boxed| boxed.downcast_ref::<EStore>())
        .ok_or_else(|| "no estimates".into())
}

fn run(text: &str, state: &mut DataState) -> Result<(), opendo_lang::StataError> {
    registry().execute(text, state, Context::default())
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * b.abs().max(1.0)
}

#[test]
fn xtreg_fe_stores_fixed_effects_fit() -> TestResult {
    let mut state = state()?;
    run("xtset id", &mut state)?;
    run("xtreg y x z, fe", &mut state)?;
    let fit = fixed_effects(&Y, &[X.to_vec(), Z.to_vec()], &ID, &PanelOptions::default())?;
    let e = store(&state)?;
    assert_eq!(e.names, ["x", "z", "_cons"]);
    assert!(e.b.iter().zip(&fit.b).all(|(a, b)| close(*a, *b)));
    assert_eq!(e.scalars["N"], 18.0);
    assert_eq!(e.scalars["N_g"], 5.0);
    assert_eq!(e.scalars["df_r"], 11.0);
    assert_eq!((e.scalars["g_min"], e.scalars["g_max"]), (2.0, 5.0));
    assert_eq!(e.macros["model"], "fe");
    assert_eq!(e.macros["ivar"], "id");
    assert!(state.output.contains("Fixed-effects (within) regression"));
    assert!(state.output.contains("F test that all u_i=0"));
    assert!(state.output.contains("sigma_u"));
    Ok(())
}

#[test]
fn xtreg_defaults_to_random_effects() -> TestResult {
    let mut state = state()?;
    run("xtset id", &mut state)?;
    run("xtreg y x z", &mut state)?;
    let fit = random_effects(&Y, &[X.to_vec(), Z.to_vec()], &ID, Vce::Ols)?;
    let e = store(&state)?;
    assert!(e.b.iter().zip(&fit.b).all(|(a, b)| close(*a, *b)));
    assert_eq!(e.macros["model"], "re");
    assert!(close(e.scalars["chi2"], fit.wald));
    assert!(state.output.contains("Random-effects GLS regression"));
    assert!(state.output.contains("P>|z|"));
    state.output.clear();
    run("xtreg y x z, re level(90)", &mut state)?;
    assert!(state.output.contains("[90% Conf. Interval]"));
    Ok(())
}

#[test]
fn areg_matches_fe_slopes_and_lsdv_r2() -> TestResult {
    let mut state = state()?;
    run("areg y x z, absorb(id)", &mut state)?;
    let fit = fixed_effects(&Y, &[X.to_vec(), Z.to_vec()], &ID, &PanelOptions::default())?;
    let e = store(&state)?;
    assert!(e.b.iter().zip(&fit.b).all(|(a, b)| close(*a, *b)));
    assert_eq!(e.macros["cmd"], "areg");
    assert_eq!(e.macros["absvar"], "id");
    assert_eq!(e.scalars["df_a"], 4.0);
    assert!(close(e.scalars["r2"], 1.0 - fit.rss / fit.tss));
    assert!(state.output.contains("(5 categories)"));
    Ok(())
}

#[test]
fn robust_xtreg_clusters_on_panel_and_areg_drops_absorbed_test() -> TestResult {
    let mut state = state()?;
    run("xtset id", &mut state)?;
    let pairs = [
        ("xtreg y x z, fe vce(cluster id)", "xtreg y x z, fe robust"),
        (
            "xtreg y x z [aw=id], fe vce(cluster id)",
            "xtreg y x z [pw=id], fe",
        ),
    ];
    for (reference, command) in pairs {
        run(reference, &mut state)?;
        let cluster = store(&state)?.v.clone();
        state.output.clear();
        run(command, &mut state)?;
        let e = store(&state)?;
        assert!(e
            .v
            .iter()
            .flatten()
            .zip(cluster.iter().flatten())
            .all(|(a, b)| close(*a, *b)));
        assert_eq!((e.scalars["N_clust"], e.scalars["df_r"]), (5.0, 4.0));
        assert_eq!(e.macros["clustvar"], "id");
    }
    assert!(state
        .output
        .contains("(Std. Err. adjusted for 5 clusters in id)"));
    assert!(state.output.contains("F(2,4)"));
    assert!(!state.output.contains("F test that all u_i=0"));
    run("xtreg y x z, re vce(robust)", &mut state)?;
    assert_eq!(store(&state)?.scalars["N_clust"], 5.0);
    state.output.clear();
    run("areg y x z [aw=x], absorb(id) vce(robust)", &mut state)?;
    let e = store(&state)?;
    assert_eq!(
        (e.macros["vce"].as_str(), e.macros["wtype"].as_str()),
        ("robust", "aweight")
    );
    assert!(state.output.contains("Robust"));
    assert!(!state.output.contains("categories"));
    Ok(())
}

#[test]
fn quiet_and_if_restrict_sample() -> TestResult {
    let mut state = state()?;
    run("xtset id", &mut state)?;
    state.output.clear();
    let context = Context {
        quiet: true,
        ..Context::default()
    };
    registry().execute("xtreg y x if id != 3, fe", &mut state, context)?;
    assert!(state.output.is_empty());
    assert_eq!(store(&state)?.scalars["N"], 16.0);
    Ok(())
}

#[test]
fn errors_use_stata_codes() -> TestResult {
    let mut state = state()?;
    let code = |text: &str, state: &mut DataState| run(text, state).map_err(|e| e.rc);
    assert_eq!(code("xtreg y x, fe", &mut state), Err(459));
    assert_eq!(code("xtset", &mut state), Err(459));
    assert_eq!(code("areg y x", &mut state), Err(198));
    assert_eq!(code("xtset id t", &mut state), Err(111));
    run("xtset id", &mut state)?;
    assert_eq!(code("xtreg", &mut state), Err(100));
    assert_eq!(code("xtreg y x, fe bogus", &mut state), Err(198));
    assert_eq!(code("xtreg y x [fw=id], re", &mut state), Err(101));
    assert_eq!(code("xtreg y x [iw=id], fe", &mut state), Err(101));
    assert_eq!(code("xtreg y x [fw=x], fe", &mut state), Err(199));
    assert_eq!(code("xtreg y x, fe vce(cluster x)", &mut state), Err(498));
    assert_eq!(code("xtreg y nope, fe", &mut state), Err(111));
    assert_eq!(code("xtreg y x if id > 9, fe", &mut state), Err(2000));
    assert_eq!(code("areg y x in 1/3, absorb(x)", &mut state), Err(2001));
    Ok(())
}

#[test]
fn panel_models_corpus_case() -> TestResult {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/panel_models");
    let log = std::fs::read_to_string(dir.join("expected.log"))?;
    if log.starts_with("NEEDS_STATA_OUTPUT") {
        return Ok(());
    }
    let mut reader = BufReader::new(std::fs::File::open(dir.join("input.dta"))?);
    let mut state = DataState::new();
    state.data = dataset_from_dta(&read_dta(&mut reader)?)?;
    run("xtset id t", &mut state)?;
    let xtset_lines: Vec<&str> = state.output.lines().collect();
    let want_xtset: Vec<&str> = log
        .lines()
        .skip_while(|l| !l.starts_with(". xtset"))
        .skip(1)
        .take(3)
        .collect();
    assert_eq!(xtset_lines, want_xtset);
    let commands = [
        "xtreg y x z, fe",
        "xtreg y x z, re",
        "xtreg y x z",
        "areg y x z, absorb(id)",
    ];
    let mut expected: Vec<Vec<String>> = Vec::new();
    let mut active = false;
    for line in log.lines() {
        if line.starts_with(". ") {
            active = line.starts_with(". xtreg") || line.starts_with(". areg");
            if active {
                expected.push(Vec::new());
            }
        } else if let (true, Some(block)) = (active, expected.last_mut()) {
            if !line.trim().is_empty() {
                block.push(line.trim_end().to_string());
            }
        }
    }
    for (command, want) in commands.iter().zip(expected) {
        state.output.clear();
        run(command, &mut state)?;
        let got: Vec<String> = state
            .output
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.trim_end().to_string())
            .collect();
        assert_eq!(got, want, "output of `{command}`");
    }
    Ok(())
}
