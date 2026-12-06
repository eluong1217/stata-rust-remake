use std::error::Error;
use std::fs;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use opendo_commands::{
    register_generation, register_sorting, register_structural, DataState, Registry,
};
use opendo_data::{dataset_from_dta, Dataset};
use opendo_dta::read_dta;
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn Error>>;

const PLACEHOLDER: &str = "NEEDS_STATA_OUTPUT";
const RUNNABLE: [&str; 11] = [
    "count", "generate", "gen", "replace", "drop", "keep", "rename", "order", "sort", "gsort",
    "clear",
];
const NOT_YET: [&str; 6] = ["input", "save", "use", "describe", "list", "end"];

fn case_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus")
        .join(name)
}

fn registry() -> Registry<DataState> {
    let mut registry = Registry::new();
    register_structural(&mut registry);
    register_generation(&mut registry);
    register_sorting(&mut registry);
    registry
}

fn load(path: &Path) -> Result<Dataset, Box<dyn Error>> {
    let mut reader = BufReader::new(fs::File::open(path)?);
    Ok(dataset_from_dta(&read_dta(&mut reader)?)?)
}

struct Block {
    command: String,
    output: Vec<String>,
}

fn blocks(log: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    for line in log.lines() {
        if let Some(command) = line.strip_prefix(". ") {
            blocks.push(Block {
                command: command.trim().to_string(),
                output: Vec::new(),
            });
        } else if let Some(block) = blocks.last_mut() {
            if !line.trim().is_empty() {
                block.output.push(line.trim_end().to_string());
            }
        }
    }
    blocks
}

fn replay(name: &str) -> TestResult {
    let dir = case_dir(name);
    let log = fs::read_to_string(dir.join("expected.log"))?;
    if log.starts_with(PLACEHOLDER) {
        return Ok(());
    }
    let registry = registry();
    let mut state = DataState::new();
    let mut loaded = false;
    for block in blocks(&log) {
        let word = block.command.split_whitespace().next().unwrap_or("");
        if word == "use" {
            state.data = load(&dir.join("input.dta"))?;
            loaded = true;
        } else if RUNNABLE.contains(&word) && loaded {
            let before = state.output.len();
            registry
                .execute(&block.command, &mut state, Context::default())
                .map_err(|e| format!("{}: r({}) {}", block.command, e.rc, e.message))?;
            let printed: Vec<String> = state.output[before..].lines().map(str::to_string).collect();
            assert_eq!(printed, block.output, "output of `{}`", block.command);
        } else {
            assert!(
                NOT_YET.contains(&word) || word == "clear" || word.is_empty(),
                "unexpected command in case: {}",
                block.command
            );
        }
    }
    let expected = load(&dir.join("expected.dta"))?;
    assert_eq!(
        state.data.variable_names().collect::<Vec<_>>(),
        expected.variable_names().collect::<Vec<_>>()
    );
    assert_eq!(state.data.n_obs(), expected.n_obs());
    for name in expected.variable_names() {
        assert_eq!(
            state.data.storage_type(name)?,
            expected.storage_type(name)?,
            "storage type of {name}"
        );
        assert_eq!(
            state.data.variable(name)?.format(),
            expected.variable(name)?.format(),
            "format of {name}"
        );
        assert_eq!(
            state.data.column(name)?.to_data(),
            expected.column(name)?.to_data(),
            "values of {name}"
        );
    }
    assert_eq!(state.data.sorted_by(), expected.sorted_by());
    Ok(())
}

#[test]
fn data_structural_matches_stata() -> TestResult {
    replay("data_structural")
}

#[test]
fn data_generate_sort_matches_stata() -> TestResult {
    replay("data_generate_sort")
}
