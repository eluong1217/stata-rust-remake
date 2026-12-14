use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use opendo_commands::{DataState, Registry};
use opendo_estimate::Frontend;
use opendo_lang::{Context, Host, MacroStore, StataError};

use crate::CliError;

pub const REFUSED: i32 = 603;
pub const BREAK: i32 = 1;

#[derive(Debug, Clone)]
pub struct McpConfig {
    pub root: Option<PathBuf>,
    pub read_only: bool,
    pub time_limit: Option<Duration>,
    pub max_snapshots: usize,
}

impl Default for McpConfig {
    fn default() -> Self {
        McpConfig {
            root: None,
            read_only: false,
            time_limit: None,
            max_snapshots: 20,
        }
    }
}

fn usage(message: &str) -> CliError {
    CliError::Usage(message.to_string())
}

impl McpConfig {
    pub fn from_args(args: &[String]) -> Result<McpConfig, CliError> {
        let mut config = McpConfig::default();
        let mut args = args.iter();
        while let Some(flag) = args.next() {
            match flag.as_str() {
                "--read-only" => config.read_only = true,
                "--root" => {
                    let value = args
                        .next()
                        .ok_or_else(|| usage("--root needs a directory"))?;
                    let root = std::fs::canonicalize(value)
                        .ok()
                        .filter(|path| path.is_dir())
                        .ok_or_else(|| usage(&format!("--root {value} is not a directory")))?;
                    config.root = Some(root);
                }
                "--time-limit" => {
                    let value = args
                        .next()
                        .ok_or_else(|| usage("--time-limit needs seconds"))?;
                    let seconds = value
                        .parse::<f64>()
                        .ok()
                        .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
                        .ok_or_else(|| usage("--time-limit needs a positive number of seconds"))?;
                    config.time_limit = Some(Duration::from_secs_f64(seconds));
                }
                "--max-snapshots" => {
                    let value = args
                        .next()
                        .ok_or_else(|| usage("--max-snapshots needs a count"))?;
                    config.max_snapshots =
                        value
                            .parse::<usize>()
                            .ok()
                            .filter(|count| *count > 0)
                            .ok_or_else(|| usage("--max-snapshots needs a positive integer"))?;
                }
                other => return Err(usage(&format!("unknown mcp option: {other}"))),
            }
        }
        Ok(config)
    }

    pub fn guarded(&self) -> bool {
        self.root.is_some() || self.read_only
    }
}

#[derive(Debug, PartialEq)]
enum Action {
    Free,
    Write(Vec<String>),
    ChangeDirectory(Option<String>),
    Unconfinable,
}

fn tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut started = false;
    for character in text.chars() {
        match character {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            ',' if !quoted => {
                if started {
                    tokens.push(std::mem::take(&mut current));
                    started = false;
                }
                tokens.push(",".to_string());
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    tokens.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            c => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        tokens.push(current);
    }
    tokens
}

fn strip_prefixes(command: &str) -> &str {
    let mut rest = command.trim_start();
    loop {
        let (word, tail) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let by = word == "by" || word == "bysort" || word == "bys";
        if matches!(
            word,
            "quietly" | "qui" | "noisily" | "noi" | "capture" | "cap" | "n"
        ) {
            rest = tail.trim_start();
        } else if by || word.starts_with("by(") {
            match tail.split_once(':') {
                Some((_, after)) => rest = after.trim_start(),
                None => return rest,
            }
        } else {
            return rest;
        }
    }
}

fn positional(words: &[String]) -> &[String] {
    let end = words.iter().position(|w| w == ",").unwrap_or(words.len());
    &words[..end]
}

fn after_using(words: &[String]) -> Option<String> {
    let words = positional(words);
    let at = words.iter().position(|w| w == "using")?;
    words.get(at + 1).cloned()
}

fn paths(path: Option<String>) -> Action {
    Action::Write(path.into_iter().collect())
}

fn file_open_writes(words: &[String]) -> bool {
    let options = words.iter().skip_while(|w| *w != ",").skip(1);
    options.clone().any(|w| {
        !matches!(
            w.as_str(),
            "read" | "r" | "re" | "rea" | "text" | "t" | "binary" | "b"
        )
    })
}

fn classify(registry: &Registry<DataState>, command: &str, source: Option<&str>) -> Action {
    let command = strip_prefixes(command);
    if command.starts_with('!') {
        return Action::Unconfinable;
    }
    let end = command
        .find(|c: char| c.is_whitespace() || c == ',')
        .unwrap_or(command.len());
    let (word, rest) = command.split_at(end);
    let name = registry.resolve(word).map_or(word, |c| c.name());
    let words = tokens(rest);
    let first = positional(&words).first().cloned();
    match name {
        "save" | "saveold" => match first.or_else(|| source.map(str::to_string)) {
            Some(path) => paths(Some(path)),
            None => Action::Free,
        },
        "export" | "esttab" | "estout" | "outsheet" | "outfile" | "log" | "cmdlog" | "postfile"
        | "sjlog" => match after_using(&words) {
            Some(path) => paths(Some(path)),
            None if matches!(name, "esttab" | "estout" | "export") => Action::Write(Vec::new()),
            None => Action::Free,
        },
        "file" => match (
            positional(&words).first().map(String::as_str),
            after_using(&words),
        ) {
            (Some("open"), Some(path)) if file_open_writes(&words) => paths(Some(path)),
            _ => Action::Free,
        },
        "erase" | "rm" | "mkdir" | "rmdir" => paths(first),
        "copy" | "translate" => paths(positional(&words).last().cloned()),
        "estimates" => match positional(&words) {
            [sub, path, ..] if sub == "save" => paths(Some(path.clone())),
            _ => Action::Free,
        },
        "graph" => match positional(&words) {
            [sub, path, ..] if sub == "export" => paths(Some(path.clone())),
            _ => Action::Free,
        },
        "putexcel" => match positional(&words) {
            [sub, path, ..] if sub == "set" => paths(Some(path.clone())),
            _ => Action::Free,
        },
        "cd" | "chdir" => Action::ChangeDirectory(first),
        "shell" | "winexec" | "xshell" | "ssc" | "net" | "adopath" => Action::Unconfinable,
        _ => Action::Free,
    }
}

fn expand_home(raw: &str) -> String {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    match (raw.strip_prefix('~'), home) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with(['/', '\\']) => {
            format!("{}{rest}", PathBuf::from(home).display())
        }
        _ => raw.to_string(),
    }
}

pub fn resolve_path(base: Option<&Path>, raw: &str) -> PathBuf {
    let expanded = expand_home(raw);
    let joined = match base {
        Some(base) => base.join(&expanded),
        None => PathBuf::from(&expanded),
    };
    let start = if joined.is_absolute() {
        PathBuf::new()
    } else {
        std::env::current_dir().unwrap_or_default()
    };
    let mut resolved = start;
    for component in joined.components() {
        match component {
            Component::ParentDir => {
                resolved.pop();
            }
            Component::CurDir => {}
            other => {
                resolved.push(other.as_os_str());
                if let Ok(real) = std::fs::canonicalize(&resolved) {
                    resolved = real;
                }
            }
        }
    }
    resolved
}

pub struct Guard<'a> {
    pub config: &'a McpConfig,
}

fn refusal(message: String) -> StataError {
    StataError::new(REFUSED, message)
}

impl Guard<'_> {
    pub fn check_write(&self, base: Option<&Path>, raw: &str) -> Result<(), StataError> {
        if self.config.read_only {
            return Err(refusal(format!(
                "file {raw} could not be opened: write refused, server is read-only"
            )));
        }
        self.check_inside(base, raw)
    }

    fn check_inside(&self, base: Option<&Path>, raw: &str) -> Result<(), StataError> {
        let Some(root) = &self.config.root else {
            return Ok(());
        };
        if resolve_path(base, raw).starts_with(root) {
            Ok(())
        } else {
            Err(refusal(format!(
                "file {raw} could not be opened: outside the workspace root {}",
                root.display()
            )))
        }
    }

    pub fn check_command(
        &self,
        registry: &Registry<DataState>,
        state: &DataState,
        command: &str,
    ) -> Result<(), StataError> {
        if !self.config.guarded() {
            return Ok(());
        }
        let base = state.directory.as_deref();
        match classify(registry, command, state.source.as_deref()) {
            Action::Free => Ok(()),
            Action::Write(targets) => {
                if self.config.read_only {
                    return Err(refusal(
                        "file could not be opened: write refused, server is read-only".to_string(),
                    ));
                }
                if targets.is_empty() && self.config.root.is_some() {
                    return Err(refusal(
                        "file could not be opened: write refused, cannot tell where it writes"
                            .to_string(),
                    ));
                }
                targets
                    .iter()
                    .try_for_each(|target| self.check_write(base, target))
            }
            Action::ChangeDirectory(Some(target)) => self.check_inside(base, &target),
            Action::ChangeDirectory(None) => Ok(()),
            Action::Unconfinable => Err(refusal(
                "command refused: it cannot be confined by the server guardrails".to_string(),
            )),
        }
    }
}

pub struct GuardedHost<'a> {
    pub frontend: &'a mut Frontend,
    pub config: &'a McpConfig,
    pub deadline: Option<Instant>,
}

impl GuardedHost<'_> {
    fn check_time(&self) -> Result<(), StataError> {
        match self.deadline {
            Some(deadline) if Instant::now() >= deadline => {
                Err(StataError::new(BREAK, "--Break--"))
            }
            _ => Ok(()),
        }
    }
}

impl Host for GuardedHost<'_> {
    fn execute(
        &mut self,
        command: &str,
        macros: &mut MacroStore,
        context: Context,
    ) -> Result<(), StataError> {
        self.check_time()?;
        Guard {
            config: self.config,
        }
        .check_command(&self.frontend.registry, &self.frontend.state, command)?;
        self.frontend.execute(command, macros, context)
    }

    fn condition(&mut self, expression: &str, context: Context) -> Result<bool, StataError> {
        self.check_time()?;
        self.frontend.condition(expression, context)
    }

    fn expand_varlist(&mut self, varlist: &str) -> Result<Vec<String>, StataError> {
        self.frontend.expand_varlist(varlist)
    }

    fn return_from_rclass(&mut self) {
        self.frontend.return_from_rclass();
    }

    fn echo(&mut self, line: &str) {
        self.frontend.echo(line);
    }

    fn report(&mut self, message: &str) {
        self.frontend.report(message);
    }

    fn enter_do_file(&mut self) {
        self.frontend.enter_do_file();
    }

    fn leave_do_file(&mut self) {
        self.frontend.leave_do_file();
    }

    fn read_file(&mut self, path: &str) -> Result<String, StataError> {
        self.frontend.read_file(path)
    }
}
