use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const MANIFEST_NAME: &str = "MANIFEST.sha256";
pub const PLACEHOLDER: &str = "NEEDS_STATA_OUTPUT";
pub const CASE_FILES: [&str; 4] = ["case.do", "input.dta", "expected.log", "expected.dta"];

#[derive(Debug)]
pub enum CorpusError {
    Io(PathBuf, io::Error),
    BadManifestLine(usize),
}

impl fmt::Display for CorpusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CorpusError::Io(path, err) => write!(f, "{}: {}", path.display(), err),
            CorpusError::BadManifestLine(line) => write!(f, "malformed manifest line {}", line),
        }
    }
}

impl std::error::Error for CorpusError {}

#[derive(Debug, PartialEq, Eq)]
pub enum Problem {
    Tampered(String),
    Missing(String),
    Unlisted(String),
    IncompleteCase(String, String),
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Tampered(path) => write!(f, "hash mismatch: {}", path),
            Problem::Missing(path) => write!(f, "listed in manifest but missing: {}", path),
            Problem::Unlisted(path) => write!(f, "present but not in manifest: {}", path),
            Problem::IncompleteCase(case, file) => {
                write!(f, "case {} lacks required file {}", case, file)
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct Report {
    pub problems: Vec<Problem>,
    pub pending: Vec<String>,
    pub checked: usize,
}

pub fn hash_bytes(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{:02x}", byte))
        .collect()
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> CorpusError + '_ {
    move |err| CorpusError::Io(path.to_path_buf(), err)
}

fn relative_name(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), CorpusError> {
    for entry in fs::read_dir(dir).map_err(io_error(dir))? {
        let path = entry.map_err(io_error(dir))?.path();
        if path.is_dir() {
            collect_files(&path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

fn is_tracked(name: &str) -> bool {
    name.contains('/') && !name.ends_with(".gitkeep")
}

pub fn scan(root: &Path) -> Result<BTreeMap<String, String>, CorpusError> {
    let mut files = Vec::new();
    collect_files(root, &mut files)?;
    let mut hashes = BTreeMap::new();
    for path in files {
        let name = relative_name(root, &path);
        if is_tracked(&name) {
            let bytes = fs::read(&path).map_err(io_error(&path))?;
            hashes.insert(name, hash_bytes(&bytes));
        }
    }
    Ok(hashes)
}

pub fn parse_manifest(text: &str) -> Result<BTreeMap<String, String>, CorpusError> {
    let mut entries = BTreeMap::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let (hash, name) = line
            .split_once("  ")
            .ok_or(CorpusError::BadManifestLine(index + 1))?;
        entries.insert(name.to_string(), hash.to_string());
    }
    Ok(entries)
}

pub fn render_manifest(entries: &BTreeMap<String, String>) -> String {
    entries
        .iter()
        .map(|(name, hash)| format!("{}  {}\n", hash, name))
        .collect()
}

fn case_names(entries: &BTreeMap<String, String>) -> Vec<String> {
    let mut cases: Vec<String> = entries
        .keys()
        .filter_map(|name| name.split_once('/').map(|(case, _)| case.to_string()))
        .collect();
    cases.dedup();
    cases
}

fn is_placeholder(path: &Path) -> bool {
    fs::read(path)
        .map(|bytes| bytes.starts_with(PLACEHOLDER.as_bytes()))
        .unwrap_or(false)
}

pub fn verify(root: &Path) -> Result<Report, CorpusError> {
    let manifest_path = root.join(MANIFEST_NAME);
    let text = fs::read_to_string(&manifest_path).map_err(io_error(&manifest_path))?;
    let listed = parse_manifest(&text)?;
    let actual = scan(root)?;
    let mut report = Report::default();
    for (name, expected_hash) in &listed {
        match actual.get(name) {
            None => report.problems.push(Problem::Missing(name.clone())),
            Some(actual_hash) if actual_hash != expected_hash => {
                report.problems.push(Problem::Tampered(name.clone()))
            }
            Some(_) => {
                report.checked += 1;
                if is_placeholder(&root.join(name)) {
                    report.pending.push(name.clone());
                }
            }
        }
    }
    for name in actual.keys().filter(|name| !listed.contains_key(*name)) {
        report.problems.push(Problem::Unlisted(name.clone()));
    }
    for case in case_names(&actual) {
        for file in CASE_FILES {
            if !actual.contains_key(&format!("{}/{}", case, file)) {
                report
                    .problems
                    .push(Problem::IncompleteCase(case.clone(), file.to_string()));
            }
        }
    }
    Ok(report)
}

pub fn update(root: &Path) -> Result<usize, CorpusError> {
    let entries = scan(root)?;
    let manifest_path = root.join(MANIFEST_NAME);
    fs::write(&manifest_path, render_manifest(&entries)).map_err(io_error(&manifest_path))?;
    Ok(entries.len())
}

pub fn default_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/corpus")
}

pub fn run(args: &[String]) -> i32 {
    let root = default_root();
    match args.first().map(String::as_str) {
        Some("verify") => run_verify(&root),
        Some("update") => run_update(&root),
        _ => {
            eprintln!("usage: cargo xtask corpus <verify|update>");
            2
        }
    }
}

fn run_verify(root: &Path) -> i32 {
    match verify(root) {
        Ok(report) => {
            for problem in &report.problems {
                eprintln!("error: {}", problem);
            }
            for name in &report.pending {
                println!("pending Stata output: {}", name);
            }
            if report.problems.is_empty() {
                println!(
                    "corpus ok: {} files verified, {} pending",
                    report.checked,
                    report.pending.len()
                );
                0
            } else {
                1
            }
        }
        Err(err) => {
            eprintln!("error: {}", err);
            1
        }
    }
}

fn run_update(root: &Path) -> i32 {
    match update(root) {
        Ok(count) => {
            println!("manifest updated: {} files", count);
            0
        }
        Err(err) => {
            eprintln!("error: {}", err);
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_case(root: &Path, case: &str) {
        let dir = root.join(case);
        fs::create_dir_all(&dir).unwrap();
        for file in CASE_FILES {
            fs::write(dir.join(file), format!("{}\n{}", PLACEHOLDER, file)).unwrap();
        }
    }

    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        write_case(dir.path(), "basic");
        update(dir.path()).unwrap();
        dir
    }

    #[test]
    fn hashes_known_vector() {
        assert_eq!(
            hash_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn clean_corpus_verifies_and_reports_pending() {
        let dir = fixture();
        let report = verify(dir.path()).unwrap();
        assert!(report.problems.is_empty());
        assert_eq!(report.checked, 4);
        assert_eq!(report.pending.len(), 4);
    }

    #[test]
    fn detects_tampered_file() {
        let dir = fixture();
        fs::write(dir.path().join("basic/expected.log"), "edited").unwrap();
        let report = verify(dir.path()).unwrap();
        assert_eq!(
            report.problems,
            vec![Problem::Tampered("basic/expected.log".to_string())]
        );
    }

    #[test]
    fn detects_missing_file() {
        let dir = fixture();
        fs::remove_file(dir.path().join("basic/expected.dta")).unwrap();
        let report = verify(dir.path()).unwrap();
        assert!(report
            .problems
            .contains(&Problem::Missing("basic/expected.dta".to_string())));
        assert!(report.problems.contains(&Problem::IncompleteCase(
            "basic".to_string(),
            "expected.dta".to_string()
        )));
    }

    #[test]
    fn detects_unlisted_file() {
        let dir = fixture();
        fs::write(dir.path().join("basic/extra.txt"), "x").unwrap();
        let report = verify(dir.path()).unwrap();
        assert_eq!(
            report.problems,
            vec![Problem::Unlisted("basic/extra.txt".to_string())]
        );
    }

    #[test]
    fn detects_unlisted_case() {
        let dir = fixture();
        write_case(dir.path(), "second");
        let report = verify(dir.path()).unwrap();
        assert_eq!(report.problems.len(), 4);
    }

    #[test]
    fn manifest_round_trips() {
        let dir = fixture();
        let entries = scan(dir.path()).unwrap();
        assert_eq!(parse_manifest(&render_manifest(&entries)).unwrap(), entries);
    }

    #[test]
    fn rejects_malformed_manifest() {
        assert!(matches!(
            parse_manifest("nothashed\n"),
            Err(CorpusError::BadManifestLine(1))
        ));
    }

    #[test]
    fn missing_manifest_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(verify(dir.path()).is_err());
    }

    #[test]
    fn committed_corpus_verifies() {
        let report = verify(&default_root()).unwrap();
        assert!(report.problems.is_empty());
    }
}
