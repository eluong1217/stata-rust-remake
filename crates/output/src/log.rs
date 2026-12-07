use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::Path;

use crate::OutputError;

const RULE_WIDTH: usize = 115;
const WHEN_WIDTH: usize = 21;

pub struct Log {
    file: File,
    path: String,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct LogOptions {
    pub replace: bool,
    pub append: bool,
}

impl Log {
    pub fn open(
        path: &str,
        options: &LogOptions,
        opened_on: &str,
        directory: Option<&Path>,
    ) -> Result<Log, OutputError> {
        let path = with_extension(path);
        let path = match directory {
            Some(directory) if Path::new(&path).is_relative() => {
                directory.join(&path).to_string_lossy().into_owned()
            }
            _ => path,
        };
        let io_error = |source| OutputError::Io {
            path: path.clone(),
            source,
        };
        if Path::new(&path).exists() && !options.replace && !options.append {
            return Err(OutputError::LogExists(path));
        }
        let file = OpenOptions::new()
            .write(true)
            .create(true)
            .append(options.append)
            .truncate(!options.append)
            .open(&path)
            .map_err(io_error)?;
        let shown = std::env::current_dir().map_err(io_error)?.join(&path);
        let mut log = Log {
            file,
            path: shown.to_string_lossy().into_owned(),
        };
        let header = opening(&log.path, opened_on);
        log.write(&header)?;
        Ok(log)
    }

    pub fn write(&mut self, text: &str) -> Result<(), OutputError> {
        self.file
            .write_all(&latin1(text))
            .map_err(|source| OutputError::Io {
                path: self.path.clone(),
                source,
            })
    }

    pub fn close(mut self, closed_on: &str) -> Result<(), OutputError> {
        let footer = closing(&self.path, closed_on);
        self.write(&footer)
    }
}

fn details(label: &str, path: &str, when: &str) -> String {
    let log_line = wrap(&format!("       log:  {path}"));
    let when = format!("{when:>WHEN_WIDTH$}");
    format!("      name:  <unnamed>\n{log_line}\n  log type:  text\n{label:>10}:  {when}")
}

fn rule() -> String {
    "-".repeat(RULE_WIDTH)
}

pub fn opening(path: &str, opened_on: &str) -> String {
    format!("{}\n{}\n\n", rule(), details("opened on", path, opened_on))
}

fn closing(path: &str, closed_on: &str) -> String {
    format!("{}\n{}\n", details("closed on", path, closed_on), rule())
}

fn wrap(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut pieces = vec![chars[..chars.len().min(RULE_WIDTH)]
        .iter()
        .collect::<String>()];
    let mut rest = chars.get(RULE_WIDTH..).unwrap_or(&[]);
    while !rest.is_empty() {
        let take = rest.len().min(RULE_WIDTH - 2);
        pieces.push(format!("> {}", rest[..take].iter().collect::<String>()));
        rest = &rest[take..];
    }
    pieces.join("\n")
}

fn with_extension(path: &str) -> String {
    if Path::new(path).extension().is_some() {
        path.to_string()
    } else {
        format!("{path}.log")
    }
}

fn latin1(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| u8::try_from(u32::from(c)).unwrap_or(b'?'))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_matches_stata_header_with_wrapped_path() {
        let oracle = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/corpus/example_summarize/expected.log");
        let bytes = std::fs::read(oracle).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let lines: Vec<&str> = text.lines().take(7).collect();
        let path = format!(
            "{}{}",
            lines[2].trim_start_matches("       log:  "),
            lines[3].trim_start_matches("> ")
        );
        let expected: String = lines.iter().map(|line| format!("{line}\n")).collect();
        assert_eq!(opening(&path, "6 Dec 2026, 04:13:08"), expected);
    }
}
