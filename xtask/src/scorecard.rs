use crate::corpus::{default_root, PLACEHOLDER};
use opendo_lang::{logical_lines, parse_command};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const LANGUAGE_WORDS: [&str; 14] = [
    "local",
    "global",
    "foreach",
    "forvalues",
    "while",
    "if",
    "else",
    "capture",
    "quietly",
    "noisily",
    "set",
    "end",
    "program",
    "version",
];

#[derive(Debug, PartialEq, Eq)]
pub enum CaseStatus {
    Pending,
    Unsupported(Vec<String>),
    Ready,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CaseScore {
    pub name: String,
    pub status: CaseStatus,
    pub commands: BTreeSet<String>,
}

pub fn implemented_names(source: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for line in source.lines().filter(|line| line.contains("name")) {
        for literal in line.split('"').skip(1).step_by(2) {
            let is_word = !literal.is_empty() && literal.chars().all(|c| c.is_ascii_lowercase());
            if is_word {
                names.insert(literal.to_string());
            }
        }
    }
    names
}

fn is_supported(word: &str, implemented: &BTreeSet<String>) -> bool {
    LANGUAGE_WORDS.contains(&word)
        || implemented
            .iter()
            .any(|name| name == word || (word.len() >= 2 && name.starts_with(word)))
}

pub fn commands_in(source: &str) -> BTreeSet<String> {
    let Ok(lines) = logical_lines(source) else {
        return BTreeSet::new();
    };
    lines
        .iter()
        .filter_map(|line| parse_command(&line.text, line.start_line).ok())
        .map(|command| command.name)
        .map(|name| name.trim_end_matches(':').to_string())
        .filter(|name| name.starts_with(|c: char| c.is_ascii_alphabetic()))
        .collect()
}

pub fn score_case(
    name: &str,
    case_do: &str,
    expected_log: &[u8],
    implemented: &BTreeSet<String>,
) -> CaseScore {
    let commands = commands_in(case_do);
    let missing: Vec<String> = commands
        .iter()
        .filter(|word| !is_supported(word, implemented))
        .cloned()
        .collect();
    let status = if expected_log.starts_with(PLACEHOLDER.as_bytes()) {
        CaseStatus::Pending
    } else if missing.is_empty() {
        CaseStatus::Ready
    } else {
        CaseStatus::Unsupported(missing)
    };
    CaseScore {
        name: name.to_string(),
        status,
        commands,
    }
}

fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            rust_sources(&path, out)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

fn implemented_in(dir: &Path) -> io::Result<BTreeSet<String>> {
    let mut paths = Vec::new();
    rust_sources(dir, &mut paths)?;
    let mut names = BTreeSet::new();
    for path in paths {
        names.extend(implemented_names(&fs::read_to_string(path)?));
    }
    Ok(names)
}

pub fn score_corpus(corpus: &Path, implemented: &BTreeSet<String>) -> io::Result<Vec<CaseScore>> {
    let mut scores = Vec::new();
    for entry in fs::read_dir(corpus)? {
        let dir = entry?.path();
        let Ok(case_do) = fs::read_to_string(dir.join("case.do")) else {
            continue;
        };
        let log = fs::read(dir.join("expected.log")).unwrap_or_default();
        let name = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        scores.push(score_case(&name, &case_do, &log, implemented));
    }
    scores.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(scores)
}

fn status_label(status: &CaseStatus) -> String {
    match status {
        CaseStatus::Pending => "pending".to_string(),
        CaseStatus::Ready => "ready".to_string(),
        CaseStatus::Unsupported(words) => format!("unsupported: {}", words.join(", ")),
    }
}

pub fn render_markdown(scores: &[CaseScore], implemented: &BTreeSet<String>) -> String {
    let count = |want: fn(&CaseStatus) -> bool| scores.iter().filter(|s| want(&s.status)).count();
    let mut out = String::from("# Compatibility scorecard\n\n");
    let _ = writeln!(
        out,
        "{} cases: {} ready, {} unsupported, {} pending Stata output.\n",
        scores.len(),
        count(|s| *s == CaseStatus::Ready),
        count(|s| matches!(s, CaseStatus::Unsupported(_))),
        count(|s| *s == CaseStatus::Pending),
    );
    out.push_str("## Cases\n\n| Case | Status |\n|---|---|\n");
    for score in scores {
        let _ = writeln!(
            out,
            "| `{}` | {} |",
            score.name,
            status_label(&score.status)
        );
    }
    let mut usage: BTreeMap<&str, usize> = BTreeMap::new();
    for score in scores {
        for command in &score.commands {
            *usage.entry(command).or_default() += 1;
        }
    }
    out.push_str("\n## Community packages\n\n| Package | Status |\n|---|---|\n");
    for score in scores.iter().filter(|s| s.name.starts_with("pkg_")) {
        let _ = writeln!(
            out,
            "| `{}` | {} |",
            score.name.trim_start_matches("pkg_"),
            status_label(&score.status)
        );
    }
    out.push_str("\n## Commands\n\n| Command | Cases | Implemented |\n|---|---|---|\n");
    for (command, cases) in usage {
        let mark = if is_supported(command, implemented) {
            "yes"
        } else {
            "no"
        };
        let _ = writeln!(out, "| `{command}` | {cases} | {mark} |");
    }
    out
}

fn write_report(root: &Path) -> io::Result<()> {
    let implemented = implemented_in(&root.join("../../crates/commands/src"))?;
    let scores = score_corpus(root, &implemented)?;
    let text = render_markdown(&scores, &implemented);
    let dir = root.join("../../scorecard");
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("SCORECARD.md"), &text)?;
    print!("{text}");
    Ok(())
}

pub fn run(_args: &[String]) -> i32 {
    match write_report(&default_root()) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("error: {error}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn implemented() -> BTreeSet<String> {
        implemented_names("fn name(&self) -> &'static str {\n    name: \"summarize\",\n}\n")
    }

    #[test]
    fn finds_names_and_abbreviations() {
        let names = implemented();
        assert!(is_supported("sum", &names));
        assert!(is_supported("summarize", &names));
        assert!(is_supported("local", &names));
        assert!(!is_supported("regress", &names));
    }

    #[test]
    fn classifies_cases() {
        let names = implemented();
        let case = |log: &[u8], source: &str| score_case("c", source, log, &names).status;
        assert_eq!(case(b"log", "summarize x\n"), CaseStatus::Ready);
        assert_eq!(
            case(b"NEEDS_STATA_OUTPUT", "regress y x\n"),
            CaseStatus::Pending
        );
        assert_eq!(
            case(b"log", "regress y x\n"),
            CaseStatus::Unsupported(vec!["regress".into()])
        );
    }

    #[test]
    fn ignores_data_lines() {
        let commands = commands_in("input x\n 1.5\n .a\nend\n");
        assert!(commands.contains("input") && !commands.contains(".a"));
    }
}
