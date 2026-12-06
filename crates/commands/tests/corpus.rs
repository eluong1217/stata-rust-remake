use std::error::Error;
use std::fs;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use opendo_commands::{
    register_describe, register_generation, register_io, register_porting, register_reshape,
    register_sorting, register_statistics, register_structural, DataState, Registry,
};
use opendo_data::{dataset_from_dta, Dataset};
use opendo_dta::read_dta;
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn Error>>;

const PLACEHOLDER: &str = "NEEDS_STATA_OUTPUT";
const RUNNABLE: [&str; 21] = [
    "import",
    "export",
    "count",
    "generate",
    "gen",
    "replace",
    "drop",
    "keep",
    "rename",
    "order",
    "sort",
    "gsort",
    "clear",
    "use",
    "save",
    "describe",
    "list",
    "reshape",
    "summarize",
    "tabulate",
    "tabstat",
];
const NOT_YET: [&str; 4] = ["input", "save", "end", "label"];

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
    register_io(&mut registry);
    register_describe(&mut registry);
    register_reshape(&mut registry);
    register_statistics(&mut registry);
    register_porting(&mut registry);
    registry
}

fn scratch_copy(dir: &Path, name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let scratch = std::env::temp_dir().join(format!("opendo-corpus-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&scratch);
    fs::create_dir_all(&scratch)?;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        fs::copy(entry.path(), scratch.join(entry.file_name()))?;
    }
    Ok(scratch)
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
    state.directory = Some(scratch_copy(&dir, name)?);
    let mut loaded = false;
    for block in blocks(&log) {
        let command_text = block
            .command
            .trim_start_matches("capture noisily ")
            .trim_start_matches("quietly ");
        let word = command_text.split_whitespace().next().unwrap_or("");
        if word == "use" || (RUNNABLE.contains(&word) && loaded) {
            let before = state.output.len();
            let noisily = block.command.strip_prefix("capture noisily ");
            let command = noisily.unwrap_or(&block.command);
            let context = Context {
                quiet: command.starts_with("quietly "),
                ..Context::default()
            };
            let result = registry.execute(command, &mut state, context);
            let mut printed: Vec<String> = state.output[before..]
                .lines()
                .filter(|line| !line.trim().is_empty())
                .map(|line| line.trim_end().to_string())
                .collect();
            match (result, noisily) {
                (Err(e), Some(_)) => {
                    printed.push(e.message);
                }
                (Err(e), None) => {
                    return Err(format!("{}: r({}) {}", block.command, e.rc, e.message).into())
                }
                (Ok(()), _) => {}
            }
            assert_eq!(printed, block.output, "output of `{}`", block.command);
            loaded = loaded || word == "use";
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

#[test]
fn data_use_save_matches_stata() -> TestResult {
    replay("data_use_save")
}

#[test]
fn reshape_long_wide_matches_stata() -> TestResult {
    replay("reshape_long_wide")
}

#[test]
fn descriptive_stats_matches_stata() -> TestResult {
    replay("descriptive_stats")
}

#[test]
fn import_export_delimited_matches_stata() -> TestResult {
    replay("import_export_delimited")
}
