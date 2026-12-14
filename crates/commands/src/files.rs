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
        change_directory(state, unquote(&command.arguments), home_directory())
    }
}

fn home_directory() -> Option<PathBuf> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(name).map(PathBuf::from)
}

fn expand_home(target: &str, home: Option<&Path>) -> Option<String> {
    let rest = target.strip_prefix('~')?;
    if !(rest.is_empty() || rest.starts_with('/') || rest.starts_with(std::path::MAIN_SEPARATOR)) {
        return None;
    }
    let home = home?;
    Some(format!("{}{rest}", home.display()))
}

fn change_directory(
    state: &mut DataState,
    target: &str,
    home: Option<PathBuf>,
) -> Result<(), StataError> {
    if target.is_empty() {
        return print_directory(state);
    }
    let expanded = expand_home(target, home.as_deref());
    let changed = fs::canonicalize(resolve(state, expanded.as_deref().unwrap_or(target)))
        .ok()
        .filter(|path| path.is_dir())
        .ok_or_else(|| StataError::new(170, format!("unable to change to {target}")))?;
    state.directory = Some(changed);
    print_directory(state)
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

fn expand_tabs(line: &str) -> String {
    let mut text = String::new();
    for c in line.chars() {
        if c == '\t' {
            let pad = 8 - text.chars().count() % 8;
            text.push_str(&" ".repeat(pad));
        } else {
            text.push(c);
        }
    }
    text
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
            state.print(&expand_tabs(line));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home_fixture(name: &str) -> Result<PathBuf, std::io::Error> {
        let home = fs::canonicalize(std::env::temp_dir())?.join(name);
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("sub"))?;
        Ok(home)
    }

    #[test]
    fn cd_tilde_goes_home_and_prints_it() -> Result<(), Box<dyn std::error::Error>> {
        let home = home_fixture("opendo-cd-home-a")?;
        let mut state = DataState::new();
        change_directory(&mut state, "~", Some(home.clone()))?;
        assert_eq!(state.directory, Some(home.clone()));
        assert_eq!(state.output, format!("{}\n", home.display()));
        Ok(())
    }

    #[test]
    fn cd_tilde_subdirectory_and_missing() -> Result<(), Box<dyn std::error::Error>> {
        let home = home_fixture("opendo-cd-home-b")?;
        let mut state = DataState::new();
        change_directory(&mut state, "~/sub", Some(home.clone()))?;
        assert_eq!(state.directory, Some(home.join("sub")));
        let error = change_directory(&mut state, "~/missing", Some(home.clone())).err();
        assert_eq!(error.map(|e| e.rc), Some(170));
        Ok(())
    }

    #[test]
    fn tilde_elsewhere_or_without_home_is_not_expanded() {
        let home = Path::new("/h");
        assert_eq!(expand_home("a/~", Some(home)), None);
        assert_eq!(expand_home("~user", Some(home)), None);
        assert_eq!(expand_home("~/x", None), None);
        assert_eq!(expand_home("~/x", Some(home)), Some("/h/x".to_string()));
    }

    #[test]
    fn cd_tilde_without_home_fails_170() {
        let mut state = DataState::new();
        let error = change_directory(&mut state, "~", None).err();
        assert_eq!(error.map(|e| e.rc), Some(170));
    }
}
