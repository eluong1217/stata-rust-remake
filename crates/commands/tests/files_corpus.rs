use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use opendo_commands::{register_files, DataState, Registry};
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn Error>>;

const CASE: &str = "files_directory";
const SKIPPED_COMMANDS: [&str; 3] = ["", "do case.do", "log close"];

fn normalize_path(line: &str) -> String {
    match line.find(CASE) {
        Some(at) => {
            let start = line[..at].rfind(char::is_whitespace).map_or(0, |p| p + 1);
            format!("{}<CASEDIR>{}", &line[..start], &line[at + CASE.len()..])
        }
        None => line.to_string(),
    }
}

fn normalize_listing(line: &str) -> String {
    if line.starts_with("total ") {
        return "total N".to_string();
    }
    let fields: Vec<&str> = line.split_whitespace().collect();
    let is_entry = fields.len() >= 9
        && fields[0].len() >= 10
        && fields[0].starts_with(['-', 'd', 'l'])
        && fields[1].chars().all(|c| c.is_ascii_digit());
    if !is_entry {
        return line.to_string();
    }
    let permissions = fields[0].trim_end_matches(['@', '+']);
    format!(
        "{permissions} N O G {} T T T {}",
        fields[4],
        fields[8..].join(" ")
    )
}

fn normalize(line: &str) -> String {
    normalize_listing(&normalize_path(line.trim_end()))
}

struct Block {
    command: String,
    output: Vec<String>,
}

fn blocks(log: &str) -> Vec<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    for line in log.lines() {
        if let Some(command) = line.strip_prefix(". ").or(line.strip_prefix('.')) {
            blocks.push(Block {
                command: command.trim().to_string(),
                output: Vec::new(),
            });
        } else if let Some(block) = blocks.last_mut() {
            if !line.trim().is_empty() {
                block.output.push(normalize(line));
            }
        }
    }
    blocks
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn case_source() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus")
        .join(CASE)
}

fn scratch_case(tag: &str) -> Result<PathBuf, Box<dyn Error>> {
    let root =
        std::env::temp_dir().join(format!("opendo-files-corpus-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let scratch = root.join(CASE);
    copy_tree(&case_source(), &scratch)?;
    Ok(fs::canonicalize(scratch)?)
}

fn replay_log(log: &str, directory: PathBuf) -> TestResult {
    let mut registry = Registry::new();
    register_files(&mut registry);
    let mut state = DataState::new();
    state.directory = Some(directory);
    for block in blocks(log) {
        if SKIPPED_COMMANDS.contains(&block.command.as_str()) {
            continue;
        }
        let noisily = block.command.strip_prefix("capture noisily ");
        let command = noisily.unwrap_or(&block.command);
        let before = state.output.len();
        let result = registry.execute(command, &mut state, Context::default());
        let mut printed: Vec<String> = state.output[before..]
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(normalize)
            .collect();
        match (result, noisily) {
            (Err(e), Some(_)) => printed.push(e.message),
            (Err(e), None) => {
                return Err(format!("{}: r({}) {}", block.command, e.rc, e.message).into())
            }
            (Ok(()), _) => {}
        }
        assert_eq!(printed, block.output, "output of `{}`", block.command);
    }
    Ok(())
}

#[test]
fn files_directory_replays_against_stata_log() -> TestResult {
    let log = fs::read_to_string(case_source().join("expected.log"))?;
    if log.starts_with("NEEDS_STATA_OUTPUT") {
        return Ok(());
    }
    replay_log(&log, scratch_case("real")?)
}

#[test]
fn replay_harness_handles_cd_and_noisy_failure() -> TestResult {
    let log = "header\n opened on: x\n\n. do case.do\n\n. cd fixture\n/Users/x/files_directory/fixture\n\n. pwd\n/Users/x/files_directory/fixture\n\n. capture noisily cd no_such_directory\nunable to change to no_such_directory\n\n. \nend of do-file\n\n. log close\n closed on: y\n";
    replay_log(log, scratch_case("unit")?)
}

#[test]
fn masks_absolute_paths_ending_in_the_case_directory() {
    assert_eq!(normalize("/Users/a/x/files_directory"), "<CASEDIR>");
    assert_eq!(
        normalize("/home/b/tests/corpus/files_directory/fixture"),
        "<CASEDIR>/fixture"
    );
    assert_eq!(
        normalize("unable to change to nowhere"),
        "unable to change to nowhere"
    );
}

#[test]
fn masks_listing_owner_group_time_links_and_total_but_keeps_name_and_size() {
    assert_eq!(normalize("total 32"), "total N");
    assert_eq!(
        normalize("-rw-r--r--  1 ericluong  staff   11 Dec  6 23:50 a.txt"),
        "-rw-r--r-- N O G 11 T T T a.txt"
    );
    assert_eq!(
        normalize("-rw-r--r--@ 2 root wheel 11 Jan 12  2025 b.txt"),
        "-rw-r--r-- N O G 11 T T T b.txt"
    );
    assert_ne!(
        normalize("-rw-r--r--  1 u  g   12 Dec  6 23:50 a.txt"),
        normalize("-rw-r--r--  1 u  g   11 Dec  6 23:50 a.txt")
    );
    assert_eq!(normalize("beta gamma delta"), "beta gamma delta");
}

#[test]
fn log_header_footer_and_wrapper_blocks_are_skipped() {
    let log = "      name:  <unnamed>\n opened on:   7 Dec 2026, 00:09:38\n\n. do case.do\n\n. pwd\n/x/files_directory\n\n. \nend of do-file\n\n. log close\n closed on:   7 Dec 2026, 00:09:48\n";
    let commands: Vec<String> = blocks(log).into_iter().map(|b| b.command).collect();
    assert_eq!(commands, ["do case.do", "pwd", "", "log close"]);
    assert!(blocks(log)
        .iter()
        .all(|b| SKIPPED_COMMANDS.contains(&b.command.as_str()) || b.command == "pwd"));
}
