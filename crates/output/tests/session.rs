use std::fs;
use std::path::{Path, PathBuf};

use opendo_data::Dataset;
use opendo_lang::{run_source, Context, Host, MacroScope, MacroStore, Session, StataError};
use opendo_output::Output;

const NOW: &str = "6 Dec 2026, 04:07:01";

struct Terminal {
    output: Output,
    data: Dataset,
    root: PathBuf,
}

impl Terminal {
    fn new(root: &Path) -> Self {
        Terminal {
            output: Output::new(),
            data: Dataset::new(),
            root: root.to_path_buf(),
        }
    }
}

impl Host for Terminal {
    fn execute(
        &mut self,
        command: &str,
        macros: &mut MacroStore,
        context: Context,
    ) -> Result<(), StataError> {
        for (prefix, scope) in [
            ("local ", MacroScope::Local),
            ("global ", MacroScope::Global),
        ] {
            if let Some(body) = command.strip_prefix(prefix) {
                return macros
                    .define(scope, body)
                    .map_err(|e| StataError::new(198, e.to_string()));
            }
        }
        let ran = self
            .output
            .run_command(command, &self.data, context.rc, NOW, context.quiet);
        match ran {
            Some(result) => result.map_err(|e| StataError::new(e.return_code(), e.to_string())),
            None => Err(StataError::new(
                199,
                format!("unrecognized command: {command}"),
            )),
        }
    }

    fn condition(&mut self, _expression: &str, _context: Context) -> Result<bool, StataError> {
        Err(StataError::new(198, "unsupported"))
    }

    fn expand_varlist(&mut self, _varlist: &str) -> Result<Vec<String>, StataError> {
        Err(StataError::new(198, "unsupported"))
    }

    fn read_file(&mut self, path: &str) -> Result<String, StataError> {
        fs::read_to_string(self.root.join(path))
            .map_err(|_| StataError::new(601, format!("file {path} not found")))
    }
}

fn run(root: &Path, source: &str) -> (Terminal, Result<(), opendo_lang::DoError>) {
    let mut terminal = Terminal::new(root);
    let mut session = Session::default();
    let result = run_source(&mut session, "main.do", source, &mut terminal);
    (terminal, result)
}

fn displayed_lines(log: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut in_display = false;
    for line in log.lines() {
        if let Some(command) = line.strip_prefix(". ") {
            let command = command.trim_start();
            in_display =
                command.starts_with("display ") || command.starts_with("capture noisily display ");
        } else if in_display && !line.is_empty() {
            lines.push(line.to_string());
        } else if line.is_empty() {
            in_display = false;
        }
    }
    lines
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("opendo_output_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let _ = fs::create_dir_all(&dir);
    dir
}

#[test]
fn display_matches_stata_do_runtime_log() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../lang/tests/corpus");
    let oracle =
        String::from_utf8_lossy(&fs::read(corpus.join("do_runtime.out")).unwrap_or_default())
            .into_owned();
    let main = fs::read_to_string(corpus.join("do_runtime.do")).unwrap_or_default();
    let (mut terminal, result) = run(&corpus, &main);
    assert_eq!(result.err().map(|e| e.rc), Some(459));
    let actual: Vec<String> = terminal
        .output
        .take_console()
        .lines()
        .map(str::to_string)
        .collect();
    let expected = displayed_lines(&oracle);
    assert_eq!(expected.len(), 6);
    assert_eq!(actual, expected);
}

#[test]
fn quietly_suppresses_display_but_not_log_commands() {
    let dir = temp_dir("quiet");
    let log = dir.join("q.log");
    let source = format!(
        "quietly log using \"{}\"\nquietly display \"hidden\"\ndisplay \"shown\"\nquietly log close",
        log.display()
    );
    let (mut terminal, result) = run(&dir, &source);
    assert!(result.is_ok());
    assert_eq!(terminal.output.take_console(), "shown\n");
    let written = fs::read(&log).unwrap_or_default();
    let text = String::from_utf8_lossy(&written);
    assert!(text.contains("shown\n"));
    assert!(!text.contains("hidden"));
    assert!(text.contains(" closed on:"));
}

#[test]
fn log_errors_carry_stata_return_codes() {
    let dir = temp_dir("errors");
    let log = dir.join("e.log");
    let using = format!("log using \"{}\"", log.display());
    let rc_of = |source: &str| run(&dir, source).1.err().map(|e| e.rc);
    assert_eq!(rc_of("log close"), Some(606));
    assert_eq!(rc_of(&format!("{using}\n{using}")), Some(604));
    assert_eq!(rc_of(&using), Some(602));
    assert_eq!(rc_of(&format!("{using}, replace\nlog close")), None);
    assert_eq!(rc_of(&format!("{using}, append\nlog close")), None);
    assert_eq!(rc_of(&format!("{using}, replace append")), Some(198));
    assert_eq!(rc_of(&format!("{using}, bogus")), Some(198));
}

#[test]
fn log_file_is_latin1_text_with_header() {
    let dir = temp_dir("latin1");
    let log = dir.join("l");
    let source = format!(
        "log using \"{}\", text\ndisplay \"caf\u{e9} \u{2603}\"\nlog close",
        log.display()
    );
    let (_, result) = run(&dir, &source);
    assert!(result.is_ok());
    let bytes = fs::read(dir.join("l.log")).unwrap_or_default();
    assert!(bytes.windows(5).any(|w| w == b"caf\xe9 "));
    assert!(bytes.windows(2).any(|w| w == b" ?"));
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.starts_with(&"-".repeat(115)));
    assert!(text.contains("  log type:  text\n opened on:   6 Dec 2026, 04:07:01\n\n"));
}
