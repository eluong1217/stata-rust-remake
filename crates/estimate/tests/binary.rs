use std::error::Error;
use std::sync::Arc;

use arrow_array::{Array, Float64Array};
use opendo_commands::{DataState, Registry, Value};
use opendo_data::{dataset_from_dta, StorageType};
use opendo_dta::read_dta;
use opendo_estimate::{
    binary_ml, register_binary, register_postestimation, EStore, Link, Vce, WeightKind,
};
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn Error>>;

const Y: [f64; 12] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 1.0, 0.0, 1.0];
const X: [f64; 12] = [0.5, 1.2, 2.0, 2.2, 3.1, 3.3, 4.0, 4.8, 5.5, 6.1, 6.5, 7.0];
const G: [f64; 12] = [1.0, 1.0, 1.0, 2.0, 2.0, 2.0, 3.0, 3.0, 3.0, 4.0, 4.0, 4.0];

fn registry() -> Registry<DataState> {
    let mut registry = Registry::new();
    register_binary(&mut registry);
    register_postestimation(&mut registry);
    registry
}

fn state() -> Result<DataState, Box<dyn Error>> {
    let mut state = DataState::new();
    let mut x: Vec<Option<f64>> = X.iter().copied().map(Some).collect();
    x.push(None);
    let mut y: Vec<Option<f64>> = Y.iter().copied().map(Some).collect();
    y.push(Some(1.0));
    let mut g: Vec<Option<f64>> = G.iter().copied().map(Some).collect();
    g.push(Some(4.0));
    for (name, values) in [("y", y), ("x", x), ("g", g)] {
        state.data.add_variable(
            name,
            StorageType::Double,
            Arc::new(Float64Array::from(values)),
        )?;
    }
    Ok(state)
}

fn run(text: &str, state: &mut DataState) -> Result<(), opendo_lang::StataError> {
    registry().execute(text, state, Context::default())
}

fn store(state: &DataState) -> Result<&EStore, Box<dyn Error>> {
    state
        .estimates
        .as_ref()
        .and_then(|boxed| boxed.downcast_ref::<EStore>())
        .ok_or_else(|| "no estimates".into())
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-10 * b.abs().max(1.0)
}

#[test]
fn logit_command_matches_library_fit_and_stores_results() -> TestResult {
    let mut state = state()?;
    run("logit y x", &mut state)?;
    let fit = binary_ml(&Y, &[X.to_vec()], true, Link::Logit, None, Vce::Ols)?;
    let e = store(&state)?;
    assert_eq!(e.names, ["x", "_cons"]);
    assert!(close(e.b[0], fit.b[0]) && close(e.v[1][1], fit.v[1][1]));
    assert_eq!(e.scalars["N"], 12.0);
    assert!(close(e.scalars["ll"], fit.ll) && close(e.scalars["ll_0"], fit.ll_0));
    assert_eq!(e.macros["cmd"], "logit");
    assert_eq!(e.macros["chi2type"], "LR");
    assert!(!e.scalars.contains_key("df_r"));
    let lines: Vec<&str> = state.output.lines().collect();
    assert!(lines[0].starts_with("Iteration 0:   log likelihood = "));
    assert!(state.output.contains("Logistic regression"));
    assert!(state.output.contains("LR chi2(1)      ="));
    assert!(state.output.contains("P>|z|"));
    Ok(())
}

#[test]
fn probit_robust_and_cluster() -> TestResult {
    let mut state = state()?;
    run("probit y x, vce(robust)", &mut state)?;
    let robust = binary_ml(&Y, &[X.to_vec()], true, Link::Probit, None, Vce::Robust)?;
    let e = store(&state)?;
    assert!(close(e.v[0][0], robust.v[0][0]));
    assert_eq!(e.macros["vce"], "robust");
    assert!(state.output.contains("Probit regression"));
    assert!(state.output.contains("log pseudolikelihood"));
    assert!(state.output.contains("Wald chi2(1)"));
    assert!(state.output.contains("Robust"));
    state.output.clear();
    run("probit y x, cluster(g)", &mut state)?;
    let ids: Vec<i64> = G.iter().map(|&g| g as i64).collect();
    let cluster = binary_ml(
        &Y,
        &[X.to_vec()],
        true,
        Link::Probit,
        None,
        Vce::Cluster(&ids),
    )?;
    let e = store(&state)?;
    assert!(close(e.v[0][0], cluster.v[0][0]));
    assert_eq!(e.scalars["N_clust"], 4.0);
    assert!(state
        .output
        .contains("(Std. Err. adjusted for 4 clusters in g)"));
    Ok(())
}

#[test]
fn logit_weights() -> TestResult {
    let mut state = state()?;
    run("logit y x [fw=g]", &mut state)?;
    let weights = Some((WeightKind::Frequency, &G[..]));
    let fit = binary_ml(&Y, &[X.to_vec()], true, Link::Logit, weights, Vce::Ols)?;
    let e = store(&state)?;
    assert_eq!(e.scalars["N"], 30.0);
    assert!(close(e.v[0][0], fit.v[0][0]) && close(e.scalars["ll"], fit.ll));
    assert_eq!(e.macros["wtype"], "fweight");
    assert!(state.output.contains("log likelihood"));
    state.output.clear();
    run("probit y x [pw=g]", &mut state)?;
    let e = store(&state)?;
    assert_eq!((e.scalars["N"], e.macros["vce"].as_str()), (12.0, "robust"));
    assert!(state.output.contains("log pseudolikelihood"));
    let code = |text: &str, state: &mut DataState| run(text, state).map_err(|e| e.rc);
    assert_eq!(code("logit y x [aw=g]", &mut state), Err(101));
    assert_eq!(code("logit y x [iw=g]", &mut state), Err(101));
    assert_eq!(code("logit y x [fw=x]", &mut state), Err(401));
    Ok(())
}

#[test]
fn postestimation_after_logit() -> TestResult {
    let mut state = state()?;
    run("logit y x", &mut state)?;
    let (b, v) = {
        let e = store(&state)?;
        (e.b.clone(), e.v.clone())
    };
    run("predict p", &mut state)?;
    run("predict idx, xb", &mut state)?;
    let p = state.data.column("p")?;
    let p = p
        .as_any()
        .downcast_ref::<arrow_array::Float32Array>()
        .ok_or("not float")?;
    let expected = 1.0 / (1.0 + (-(b[0] * X[0] + b[1])).exp());
    assert!((f64::from(p.value(0)) - expected).abs() < 1e-6);
    assert!(p.is_null(12));
    state.output.clear();
    run("test x", &mut state)?;
    let chi2 = b[0] * b[0] / v[0][0];
    match state.results.r.scalar("chi2") {
        Some(Value::Number(n)) => assert!(close(n.as_number().ok_or("missing")?, chi2)),
        _ => return Err("no r(chi2)".into()),
    }
    assert!(state.output.contains("[y]x = 0"));
    assert!(state.output.contains("Prob > chi2"));
    state.output.clear();
    run("lincom x", &mut state)?;
    assert!(state.output.contains("P>|z|"));
    assert_eq!(
        run("predict r, residuals", &mut state).map_err(|e| e.rc),
        Err(198)
    );
    Ok(())
}

#[test]
fn noconstant_and_errors() -> TestResult {
    let mut state = state()?;
    run("logit y x, noconstant", &mut state)?;
    assert_eq!(store(&state)?.names, ["x"]);
    let code = |text: &str, state: &mut DataState| run(text, state).map_err(|e| e.rc);
    assert_eq!(code("logit", &mut state), Err(100));
    assert_eq!(code("logit y nope", &mut state), Err(111));
    assert_eq!(code("logit y x if y == 1", &mut state), Err(2000));
    assert_eq!(code("logit y x, vce(bootstrap)", &mut state), Err(198));
    assert_eq!(code("probit y x if x > 100", &mut state), Err(2000));
    Ok(())
}

#[test]
fn logit_probit_corpus_case() -> TestResult {
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/logit_probit");
    let log = std::fs::read_to_string(dir.join("expected.log"))?;
    let mut blocks: Vec<(String, Vec<String>)> = Vec::new();
    let body = log.split_once(" 14. end").map_or("", |(_, rest)| rest);
    for line in body.lines() {
        if let Some(command) = line.strip_prefix(". ") {
            blocks.push((command.to_string(), Vec::new()));
        } else if let Some((_, block)) = blocks.last_mut() {
            if !line.trim().is_empty() {
                block.push(line.trim_end().to_string());
            }
        }
    }
    blocks.retain(|(command, _)| !command.trim().is_empty() && !command.starts_with("save"));
    let input = std::fs::read(dir.join("expected.dta"))?;
    let mut state = DataState::new();
    state.data = dataset_from_dta(&read_dta(&mut std::io::Cursor::new(input))?)?;
    for name in ["p", "idx", "pp"] {
        state.data.drop_variable(name)?;
    }
    let mut mismatches = Vec::new();
    for (command, want) in blocks {
        state.output.clear();
        run(&command, &mut state)?;
        let got: Vec<String> = state
            .output
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.trim_end().to_string())
            .collect();
        if got != want {
            mismatches.push(format!(
                "`{command}`\n got:\n{}\nwant:\n{}",
                got.join("\n"),
                want.join("\n")
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n\n"));
    Ok(())
}

fn add_dummies(state: &mut DataState, base: f64) -> TestResult {
    for level in [1.0, 2.0, 3.0, 4.0].into_iter().filter(|&l| l != base) {
        let mut values: Vec<Option<f64>> = G
            .iter()
            .map(|&g| Some(f64::from(u8::from(g == level))))
            .collect();
        values.push(Some(f64::from(u8::from(level == 4.0))));
        state.data.add_variable(
            &format!("d{level}"),
            StorageType::Double,
            Arc::new(Float64Array::from(values)),
        )?;
    }
    Ok(())
}

#[test]
fn factor_variables_match_manual_dummies() -> TestResult {
    for (command, factor, base) in [
        ("logit", "i.g", 1.0),
        ("probit", "i.g", 1.0),
        ("logit", "ib2.g", 2.0),
    ] {
        let mut state = state()?;
        add_dummies(&mut state, base)?;
        run(&format!("{command} y x {factor}"), &mut state)?;
        let with_factor = store(&state)?.clone();
        assert!(state.output.contains("g |"));
        let dummies: Vec<String> = [1.0, 2.0, 3.0, 4.0]
            .iter()
            .filter(|&&l| l != base)
            .map(|l| format!("d{l}"))
            .collect();
        run(&format!("{command} y x {}", dummies.join(" ")), &mut state)?;
        let manual = store(&state)?;
        assert_eq!(with_factor.b.len(), manual.b.len());
        assert!(with_factor
            .b
            .iter()
            .zip(&manual.b)
            .all(|(a, b)| close(*a, *b)));
    }
    Ok(())
}

#[test]
fn factor_variables_with_cluster_and_interaction() -> TestResult {
    let mut state = state()?;
    run("probit y x i.g, vce(cluster g)", &mut state)?;
    assert_eq!(store(&state)?.scalars["N_clust"], 4.0);
    assert_eq!(store(&state)?.names.len(), 5);
    run("logit y i.g#c.x", &mut state)?;
    assert!(state.output.contains("g#c.x |"));
    Ok(())
}
