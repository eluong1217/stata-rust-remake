mod display;
mod error;
mod format;
mod log;
mod logged;

use std::path::PathBuf;

use opendo_data::Dataset;

pub use error::OutputError;
pub use format::{default_number, format_number, format_text};
pub use logged::LoggedFrontend;

use display::{render, Scope};
use log::{Log, LogOptions};

#[derive(Default)]
pub struct Output {
    console: String,
    column: usize,
    log: Option<Log>,
    directory: Option<PathBuf>,
}

impl Output {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn take_console(&mut self) -> String {
        std::mem::take(&mut self.console)
    }

    pub fn write(&mut self, text: &str) -> Result<(), OutputError> {
        self.console.push_str(text);
        self.column = match text.rfind('\n') {
            Some(index) => text[index + 1..].chars().count(),
            None => self.column + text.chars().count(),
        };
        match self.log.as_mut() {
            Some(log) => log.write(text),
            None => Ok(()),
        }
    }

    pub fn display(&mut self, args: &str, data: &Dataset, rc: i32) -> Result<(), OutputError> {
        let text = render(args, &Scope { data, rc }, self.column)?;
        self.write(&text)
    }

    pub fn log_using(&mut self, args: &str, opened_on: &str) -> Result<(), OutputError> {
        if self.log.is_some() {
            return Err(OutputError::LogOpen);
        }
        let (path, options) = parse_log_using(args)?;
        self.log = Some(Log::open(
            &path,
            &options,
            opened_on,
            self.directory.as_deref(),
        )?);
        Ok(())
    }

    pub fn log_close(&mut self, closed_on: &str) -> Result<(), OutputError> {
        self.log.take().ok_or(OutputError::NoLog)?.close(closed_on)
    }

    pub fn run_command(
        &mut self,
        command: &str,
        data: &Dataset,
        rc: i32,
        now: &str,
        quiet: bool,
    ) -> Option<Result<(), OutputError>> {
        let (word, args) = split_word(command);
        match word {
            "di" | "dis" | "disp" | "displ" | "displa" | "display" if quiet => {
                Some(render(args, &Scope { data, rc }, self.column).map(drop))
            }
            "di" | "dis" | "disp" | "displ" | "displa" | "display" => {
                Some(self.display(args, data, rc))
            }
            "log" => Some(self.log_command(args, now)),
            _ => None,
        }
    }

    pub fn set_directory(&mut self, directory: Option<PathBuf>) {
        self.directory = directory;
    }

    pub fn log_is_open(&self) -> bool {
        self.log.is_some()
    }

    pub fn log_command(&mut self, args: &str, now: &str) -> Result<(), OutputError> {
        match split_word(args) {
            ("using", rest) => self.log_using(rest, now),
            ("close", "") => self.log_close(now),
            _ => Err(OutputError::Syntax),
        }
    }
}

pub(crate) fn split_word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    let (word, rest) = text.split_at(end);
    (word, rest.trim())
}

fn parse_log_using(args: &str) -> Result<(String, LogOptions), OutputError> {
    let (file, options) = args.split_once(',').unwrap_or((args, ""));
    let file = file.trim();
    let path = file
        .strip_prefix('"')
        .and_then(|quoted| quoted.strip_suffix('"'))
        .unwrap_or(file);
    if path.is_empty() {
        return Err(OutputError::Syntax);
    }
    let mut parsed = LogOptions::default();
    for word in options.split_whitespace() {
        match word {
            "text" | "smcl" => {}
            "replace" => parsed.replace = true,
            "append" => parsed.append = true,
            _ => return Err(OutputError::Syntax),
        }
    }
    if parsed.replace && parsed.append {
        return Err(OutputError::Syntax);
    }
    Ok((path.to_string(), parsed))
}
