use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use arrow_array::Float64Array;
use opendo_commands::{DataState, Registry};
use opendo_data::StorageType;
use opendo_estimate::register_all;
use opendo_lang::{Context, StataError};

type TestResult = Result<(), Box<dyn Error>>;

const Y: [f64; 8] = [1.0, 3.0, 2.0, 5.0, 4.0, 7.0, 6.0, 9.0];
const X: [f64; 8] = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.5];

fn setup(tag: &str) -> Result<(Registry<DataState>, DataState, PathBuf), Box<dyn Error>> {
    let mut registry = Registry::new();
    register_all(&mut registry);
    let mut state = DataState::new();
    for (name, values) in [("y", Y), ("x", X)] {
        state.data.add_variable(
            name,
            StorageType::Double,
            Arc::new(Float64Array::from(values.to_vec())),
        )?;
    }
    let directory = std::env::temp_dir().join(format!("opendo_esttab_{tag}"));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory)?;
    state.directory = Some(directory.clone());
    Ok((registry, state, directory))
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

#[test]
fn cells_with_brackets_after_estpost() -> TestResult {
    let (registry, mut state, _) = setup("cells")?;
    run(&registry, &mut state, "estpost summarize y x")?;
    let out = printed(
        &registry,
        &mut state,
        "esttab, cells(mean(fmt(2)) sd(fmt(2) par([ ]))) nonumbers",
    )?;
    assert!(out.contains("mean"), "{out}");
    assert!(out.contains("4.62"), "{out}");
    assert!(out.contains("[2.67]") && out.contains("[2.56]"), "{out}");
    assert!(!out.contains("\nN "), "{out}");
    Ok(())
}

#[test]
fn collabels_none_removes_labels() -> TestResult {
    let (registry, mut state, _) = setup("collabels")?;
    run(&registry, &mut state, "estpost summarize y x")?;
    let out = printed(
        &registry,
        &mut state,
        "esttab, cells(mean sd) collabels(none) nonumbers",
    )?;
    assert!(!out.contains("mean"), "{out}");
    let labelled = printed(
        &registry,
        &mut state,
        "esttab, cells(mean sd) collabels(\"Avg\" \"Spread\") nonumbers",
    )?;
    assert!(labelled.contains("Avg") && labelled.contains("Spread"));
    Ok(())
}

#[test]
fn stats_rows_use_labels_and_formats() -> TestResult {
    let (registry, mut state, _) = setup("stats")?;
    run(&registry, &mut state, "eststo m1: quietly regress y x")?;
    let out = printed(
        &registry,
        &mut state,
        "esttab m1, stats(N r2, labels(\"Obs\" \"R2\") fmt(0 3))",
    )?;
    let obs = out.lines().find(|l| l.starts_with("Obs")).ok_or("no Obs")?;
    assert!(obs.trim_end().ends_with('8'), "{obs}");
    let r2 = out.lines().find(|l| l.starts_with("R2")).ok_or("no R2")?;
    let digits = r2.trim_start_matches("R2").trim();
    assert_eq!(digits.split('.').nth(1).map(str::len), Some(3), "{r2}");
    assert!(!out.lines().any(|l| l.starts_with("N ")));
    Ok(())
}

#[test]
fn stacked_cells_in_one_column() -> TestResult {
    let (registry, mut state, _) = setup("stacked")?;
    run(&registry, &mut state, "eststo m1: quietly regress y x")?;
    let out = printed(
        &registry,
        &mut state,
        "esttab m1, cells(\"b(fmt(3)) p(par)\") noobs",
    )?;
    assert!(out.contains("(0.0"), "{out}");
    Ok(())
}

#[test]
fn tex_booktabs_and_fragment() -> TestResult {
    let (registry, mut state, directory) = setup("tex")?;
    run(&registry, &mut state, "eststo m1: quietly regress y x")?;
    run(
        &registry,
        &mut state,
        "esttab m1 using t.tex, booktabs replace",
    )?;
    let text = fs::read_to_string(directory.join("t.tex"))?;
    for needle in [
        "\\toprule",
        "\\midrule",
        "\\bottomrule",
        "\\begin{tabular}",
        "\\end{tabular}",
        "\\_cons",
    ] {
        assert!(text.contains(needle), "{needle} missing in {text}");
    }
    run(
        &registry,
        &mut state,
        "esttab m1 using f.tex, booktabs fragment replace",
    )?;
    let fragment = fs::read_to_string(directory.join("f.tex"))?;
    assert!(fragment.contains("\\toprule") && !fragment.contains("tabular"));
    run(
        &registry,
        &mut state,
        "esttab m1 using n.tex, nofloat replace",
    )?;
    let plain = fs::read_to_string(directory.join("n.tex"))?;
    assert!(plain.contains("\\hline\\hline") && !plain.contains("\\begin{table}"));
    Ok(())
}

#[test]
fn rtf_is_well_formed() -> TestResult {
    let (registry, mut state, directory) = setup("rtf")?;
    run(&registry, &mut state, "eststo m1: quietly regress y x")?;
    run(&registry, &mut state, "esttab m1 using t.rtf, replace")?;
    let text = fs::read_to_string(directory.join("t.rtf"))?;
    assert!(text.starts_with("{\\rtf1"));
    assert!(text.trim_end().ends_with('}'));
    assert_eq!(text.matches('{').count(), text.matches('}').count());
    assert!(text.contains("\\row") && text.contains("\\cell"));
    Ok(())
}

#[test]
fn existing_file_needs_replace_and_append_adds() -> TestResult {
    let (registry, mut state, directory) = setup("replace")?;
    run(&registry, &mut state, "eststo m1: quietly regress y x")?;
    run(&registry, &mut state, "esttab m1 using t.csv")?;
    let error = run(&registry, &mut state, "esttab m1 using t.csv").err();
    assert_eq!(error.map(|e| e.rc), Some(602));
    let before = fs::read_to_string(directory.join("t.csv"))?.lines().count();
    run(&registry, &mut state, "esttab m1 using t.csv, append")?;
    let after = fs::read_to_string(directory.join("t.csv"))?.lines().count();
    assert_eq!(after, before * 2);
    Ok(())
}

#[test]
fn file_and_screen_agree() -> TestResult {
    let (registry, mut state, directory) = setup("agree")?;
    run(&registry, &mut state, "eststo m1: quietly regress y x")?;
    let screen = printed(&registry, &mut state, "esttab m1, nonumbers")?;
    run(&registry, &mut state, "esttab m1 using t.txt, nonumbers")?;
    let text = fs::read_to_string(directory.join("t.txt"))?;
    assert_eq!(format!("\n{text}"), screen);
    run(
        &registry,
        &mut state,
        "esttab m1 using t.csv, nonumbers replace",
    )?;
    let csv = fs::read_to_string(directory.join("t.csv"))?;
    assert!(csv.lines().any(|l| l.starts_with("x,")), "{csv}");
    Ok(())
}

#[test]
fn estpost_without_cells_names_the_option() -> TestResult {
    let (registry, mut state, _) = setup("nocells")?;
    run(&registry, &mut state, "estpost summarize y")?;
    let error = run(&registry, &mut state, "esttab")
        .err()
        .ok_or("no error")?;
    assert_eq!(error.rc, 198);
    assert!(error.message.contains("cells()"));
    Ok(())
}
