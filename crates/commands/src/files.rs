use std::fs;
use std::path::{Path, PathBuf};

use opendo_lang::{Command, Context, StataError};

use crate::io::resolve;
use crate::state::DataState;
use crate::{Registry, StataCommand};

pub fn register_files(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Pwd));
    registry.register(Box::new(Cd));
    registry.register(Box::new(Dir("dir")));
    registry.register(Box::new(Dir("ls")));
    registry.register(Box::new(Type));
    registry.register(Box::new(Version));
    registry.register(Box::new(Help));
}

fn working_directory(state: &DataState) -> Result<PathBuf, StataError> {
    match &state.directory {
        Some(directory) => Ok(directory.clone()),
        None => std::env::current_dir()
            .map_err(|_| StataError::new(170, "unable to determine current directory")),
    }
}

fn unquote(text: &str) -> &str {
    text.trim().trim_matches('"')
}

fn print_directory(state: &mut DataState) -> Result<(), StataError> {
    let directory = working_directory(state)?;
    state.print(&directory.to_string_lossy());
    Ok(())
}

struct Version;

impl StataCommand<DataState> for Version {
    fn name(&self) -> &'static str {
        "version"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "version"
    }
    fn run(
        &self,
        _command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        state.print(&format!("OpenStata version {}", env!("CARGO_PKG_VERSION")));
        Ok(())
    }
}

struct Help;

impl StataCommand<DataState> for Help {
    fn name(&self) -> &'static str {
        "help"
    }
    fn min_abbrev(&self) -> usize {
        1
    }
    fn syntax(&self) -> &'static str {
        "[topic]"
    }
    fn run(
        &self,
        _command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        state.print("help is not available in this version");
        Ok(())
    }
}

struct Pwd;

impl StataCommand<DataState> for Pwd {
    fn name(&self) -> &'static str {
        "pwd"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "pwd"
    }
    fn run(
        &self,
        _command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        print_directory(state)
    }
}

struct Cd;

impl StataCommand<DataState> for Cd {
    fn name(&self) -> &'static str {
        "cd"
    }
    fn min_abbrev(&self) -> usize {
        2
    }
    fn syntax(&self) -> &'static str {
        "[directory]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        let target = unquote(&command.arguments);
        if target.is_empty() {
            return print_directory(state);
        }
        let changed = fs::canonicalize(resolve(state, target))
            .ok()
            .filter(|path| path.is_dir())
            .ok_or_else(|| StataError::new(170, format!("unable to change to {target}")))?;
        state.directory = Some(changed);
        print_directory(state)
    }
}

struct Dir(&'static str);

impl StataCommand<DataState> for Dir {
    fn name(&self) -> &'static str {
        self.0
    }
    fn min_abbrev(&self) -> usize {
        2
    }
    fn syntax(&self) -> &'static str {
        "[directory]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        let target = unquote(&command.arguments);
        let working = working_directory(state)?;
        let (directory, pattern) = if is_pattern(target) {
            (working, Some(target))
        } else if target.is_empty() {
            (working, None)
        } else {
            (resolve(state, target), None)
        };
        let names = visible_names(&directory, pattern, target)?;
        print_listing(state, &directory, pattern.map(|_| names.as_slice()), &names)
    }
}

fn is_pattern(target: &str) -> bool {
    target.contains('*') || target.contains('?')
}

fn matches_pattern(pattern: &[char], name: &[char]) -> bool {
    match (pattern.first(), name.first()) {
        (None, None) => true,
        (Some('*'), _) => {
            matches_pattern(&pattern[1..], name)
                || (!name.is_empty() && matches_pattern(pattern, &name[1..]))
        }
        (Some('?'), Some(_)) => matches_pattern(&pattern[1..], &name[1..]),
        (Some(p), Some(n)) if p == n => matches_pattern(&pattern[1..], &name[1..]),
        _ => false,
    }
}

fn visible_names(
    directory: &Path,
    pattern: Option<&str>,
    target: &str,
) -> Result<Vec<String>, StataError> {
    let entries = fs::read_dir(directory)
        .map_err(|_| StataError::new(170, format!("unable to read {target}")))?;
    let pattern_chars: Option<Vec<char>> = pattern.map(|text| text.chars().collect());
    let mut names: Vec<String> = entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.'))
        .filter(|name| {
            pattern_chars.as_ref().map_or(true, |chars| {
                matches_pattern(chars, &name.chars().collect::<Vec<_>>())
            })
        })
        .collect();
    names.sort();
    if pattern.is_some() && names.is_empty() {
        return Err(StataError::new(601, format!("file {target} not found")));
    }
    Ok(names)
}

#[cfg(unix)]
fn print_listing(
    state: &mut DataState,
    directory: &Path,
    matched: Option<&[String]>,
    _names: &[String],
) -> Result<(), StataError> {
    let mut command = std::process::Command::new("ls");
    command.arg("-l").arg("--");
    match matched {
        Some(files) => command.args(files).current_dir(directory),
        None => command.arg(directory),
    };
    let output = command
        .output()
        .map_err(|_| StataError::new(170, "unable to run ls"))?;
    if !output.status.success() {
        return Err(StataError::new(170, "unable to read directory"));
    }
    state.print("");
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        state.print(line);
    }
    Ok(())
}

#[cfg(not(unix))]
fn print_listing(
    state: &mut DataState,
    _directory: &Path,
    _matched: Option<&[String]>,
    names: &[String],
) -> Result<(), StataError> {
    for name in names {
        state.print(name);
    }
    Ok(())
}

struct Type;

impl StataCommand<DataState> for Type {
    fn name(&self) -> &'static str {
        "type"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "filename"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        let name = unquote(&command.arguments);
        if name.is_empty() {
            return Err(StataError::new(100, "filename required"));
        }
        let bytes = fs::read(resolve(state, name))
            .map_err(|_| StataError::new(601, format!("file {name} not found")))?;
        for line in String::from_utf8_lossy(&bytes).lines() {
            state.print(line);
        }
        Ok(())
    }
}
