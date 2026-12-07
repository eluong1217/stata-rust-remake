use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use thiserror::Error;

use crate::control::{
    parse_program, run_program, split_word, tokenize, ControlError, ControlHost, Node, RunError,
};
use crate::macros::MacroStore;
use crate::parser::{prefix_kind, Prefix, PrefixKind};
use crate::scanner::logical_lines;

mod programs;
pub use programs::Program;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("{message}")]
pub struct StataError {
    pub rc: i32,
    pub message: String,
}

impl StataError {
    pub fn new(rc: i32, message: impl Into<String>) -> Self {
        StataError {
            rc,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub struct DoError {
    pub file: String,
    pub line: usize,
    pub rc: i32,
    pub message: String,
}

impl fmt::Display for DoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}, line {}", self.file, self.line)?;
        if !self.message.is_empty() {
            write!(f, ": {}", self.message)?;
        }
        write!(f, "\nr({});", self.rc)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Context {
    pub quiet: bool,
    pub rc: i32,
}

pub trait Host {
    fn execute(
        &mut self,
        command: &str,
        macros: &mut MacroStore,
        context: Context,
    ) -> Result<(), StataError>;
    fn condition(&mut self, expression: &str, context: Context) -> Result<bool, StataError>;
    fn expand_varlist(&mut self, varlist: &str) -> Result<Vec<String>, StataError>;
    fn return_from_rclass(&mut self) {}
    fn echo(&mut self, _line: &str) {}
    fn report(&mut self, _message: &str) {}
    fn enter_do_file(&mut self) {}
    fn leave_do_file(&mut self) {}
    fn read_file(&mut self, path: &str) -> Result<String, StataError> {
        std::fs::read_to_string(path)
            .map_err(|_| StataError::new(601, format!("file {path} not found")))
    }
}

#[derive(Debug, Default, Clone)]
pub struct Session {
    pub macros: MacroStore,
    pub rc: i32,
    pub programs: HashMap<String, Arc<Program>>,
    pub ado_path: Vec<String>,
    pub temp_counter: u32,
}

pub fn run_source<H: Host>(
    session: &mut Session,
    file: &str,
    source: &str,
    host: &mut H,
) -> Result<(), DoError> {
    let mut runner = Runner {
        host,
        rc: session.rc,
        quiet: false,
        line: None,
        file: file.to_string(),
        programs: std::mem::take(&mut session.programs),
        ado_path: session.ado_path.clone(),
        temp_counter: session.temp_counter,
        frames: Vec::new(),
    };
    let result = runner.source(file, source, &mut session.macros);
    session.rc = runner.rc;
    session.programs = runner.programs;
    session.temp_counter = runner.temp_counter;
    result
}

pub fn run_command<H: Host>(
    session: &mut Session,
    command: &str,
    host: &mut H,
) -> Result<(), CommandError> {
    let mut runner = Runner {
        host,
        rc: session.rc,
        quiet: false,
        line: None,
        file: String::new(),
        programs: std::mem::take(&mut session.programs),
        ado_path: session.ado_path.clone(),
        temp_counter: session.temp_counter,
        frames: Vec::new(),
    };
    let result = runner.command(command, &mut session.macros, false);
    session.rc = runner.rc;
    session.programs = runner.programs;
    session.temp_counter = runner.temp_counter;
    match result {
        Ok(()) | Err(Failure::Exit) => Ok(()),
        Err(Failure::Command(error)) => Err(CommandError::Command(error)),
        Err(Failure::Located(error)) => Err(CommandError::Located(error)),
    }
}

pub fn is_file_command(line: &str) -> bool {
    matches!(split_word(line).0, "do" | "run" | "include")
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CommandError {
    #[error("{0}")]
    Command(StataError),
    #[error("{0}")]
    Located(DoError),
}

impl CommandError {
    pub fn rc(&self) -> i32 {
        match self {
            CommandError::Command(error) => error.rc,
            CommandError::Located(error) => error.rc,
        }
    }
}

enum Failure {
    Command(StataError),
    Located(DoError),
    Exit,
}

#[derive(Default)]
struct TempFrame {
    variables: Vec<String>,
    files: Vec<PathBuf>,
}

struct Runner<'h, H> {
    host: &'h mut H,
    rc: i32,
    quiet: bool,
    line: Option<String>,
    file: String,
    programs: HashMap<String, Arc<Program>>,
    ado_path: Vec<String>,
    temp_counter: u32,
    frames: Vec<TempFrame>,
}

fn located(file: &str, line: usize, rc: i32, message: String) -> DoError {
    DoError {
        file: file.to_string(),
        line,
        rc,
        message,
    }
}

fn control_failure(file: &str, error: ControlError) -> DoError {
    located(file, error.line(), error.rc(), error.to_string())
}

impl<H: Host> Runner<'_, H> {
    fn context(&self, quiet: bool) -> Context {
        Context { quiet, rc: self.rc }
    }

    fn source(&mut self, file: &str, source: &str, macros: &mut MacroStore) -> Result<(), DoError> {
        let lines = logical_lines(source)
            .map_err(|e| located(file, source.lines().count(), 198, e.to_string()))?;
        let nodes = parse_program(&lines).map_err(|e| control_failure(file, e))?;
        let saved_file = std::mem::replace(&mut self.file, file.to_string());
        let outcome = run_program(&nodes, macros, self);
        self.file = saved_file;
        match outcome {
            Ok(()) => Ok(()),
            Err(RunError::Control(error)) => Err(control_failure(file, error)),
            Err(RunError::Host { line, error }) => match error {
                Failure::Exit => Ok(()),
                Failure::Located(error) => Err(error),
                Failure::Command(error) => Err(located(file, line, error.rc, error.message)),
            },
        }
    }

    fn statement(
        &mut self,
        text: &str,
        macros: &mut MacroStore,
        quiet: bool,
    ) -> Result<(), Failure> {
        self.line = Some(text.to_string());
        let mut quiet = quiet;
        let mut capture = false;
        let mut rest = text.trim();
        loop {
            let (word, tail) = split_word(rest);
            let word = word.strip_suffix(':').unwrap_or(word);
            match prefix_kind(word) {
                Some(PrefixKind::Simple(Prefix::Capture)) => {
                    capture = true;
                    quiet = true;
                }
                Some(PrefixKind::Simple(Prefix::Quietly)) => quiet = true,
                Some(PrefixKind::Simple(Prefix::Noisily)) => quiet = false,
                _ => break,
            }
            rest = tail.strip_prefix(':').unwrap_or(tail).trim_start();
        }
        let noisy = !quiet;
        let result = self.command(rest, macros, quiet);
        if !capture {
            return result;
        }
        if let (true, Err(Failure::Command(error))) = (noisy, &result) {
            if !error.message.is_empty() {
                self.host.report(&error.message);
            }
        }
        self.rc = match result {
            Ok(()) => 0,
            Err(Failure::Command(error)) => error.rc,
            Err(Failure::Located(error)) => error.rc,
            Err(Failure::Exit) => return Err(Failure::Exit),
        };
        Ok(())
    }

    fn command(&mut self, text: &str, macros: &mut MacroStore, quiet: bool) -> Result<(), Failure> {
        let (word, args) = split_word(text);
        match word {
            "do" => self.do_file(args, macros, quiet, true),
            "run" => self.do_file(args, macros, true, true),
            "include" => self.do_file(args, macros, quiet, false),
            "exit" => exit(args),
            "error" => raise(args),
            "program" => self.program_command(args),
            "version" => Ok(()),
            "args" => self.args_command(args, macros),
            "tempvar" | "tempname" | "tempfile" => self.temp_command(word, args, macros),
            "syntax" => self.syntax_command(args, macros),
            "marksample" => self.marksample_command(args, macros),
            _ => self.dispatch(text, macros, quiet),
        }
    }

    fn dispatch(
        &mut self,
        text: &str,
        macros: &mut MacroStore,
        quiet: bool,
    ) -> Result<(), Failure> {
        let (word, _) = split_word(text);
        let name = word.split(',').next().unwrap_or(word);
        let args = text.trim_start()[name.len()..].trim();
        if let Some(program) = self.programs.get(name).cloned() {
            return self.call_program(&program, args, macros);
        }
        if !self.quiet {
            let line = self.line.take();
            self.host.echo(line.as_deref().unwrap_or(text));
        }
        let result = self.host.execute(text, macros, self.context(quiet));
        match result {
            Err(error)
                if error.rc == 199
                    && error.message == format!("command {name} not implemented") =>
            {
                if self.call_ado(name, args, macros)? {
                    return Ok(());
                }
                Err(Failure::Command(error))
            }
            other => other.map_err(Failure::Command),
        }
    }

    fn do_file(
        &mut self,
        args: &str,
        macros: &mut MacroStore,
        quiet: bool,
        own_locals: bool,
    ) -> Result<(), Failure> {
        let spec = args.split(',').next().unwrap_or("");
        let mut words = tokenize(spec).into_iter();
        let path = words
            .next()
            .ok_or_else(|| Failure::Command(StataError::new(198, "invalid syntax")))?;
        let path = with_do_extension(&path);
        let source = self.host.read_file(&path).map_err(Failure::Command)?;
        let saved_quiet = std::mem::replace(&mut self.quiet, quiet);
        let result = if own_locals {
            let saved = macros.swap_locals(positional_locals(words.collect()));
            self.host.enter_do_file();
            let result = self.source(&path, &source, macros);
            self.host.leave_do_file();
            macros.swap_locals(saved);
            result
        } else {
            self.source(&path, &source, macros)
        };
        self.quiet = saved_quiet;
        result.map_err(Failure::Located)
    }
}

impl<H: Host> ControlHost for Runner<'_, H> {
    type Error = Failure;

    fn execute(&mut self, command: &str, macros: &mut MacroStore) -> Result<(), Failure> {
        self.statement(command, macros, self.quiet)
    }

    fn condition(&mut self, expression: &str) -> Result<bool, Failure> {
        let context = self.context(self.quiet);
        self.host
            .condition(expression, context)
            .map_err(Failure::Command)
    }

    fn expand_varlist(&mut self, varlist: &str) -> Result<Vec<String>, Failure> {
        self.host.expand_varlist(varlist).map_err(Failure::Command)
    }

    fn define_program(&mut self, _line: usize, header: &str, body: &[Node]) -> Result<(), Failure> {
        let file = self.file.clone();
        self.store_program(&file, header, body)
    }
}

fn with_do_extension(path: &str) -> String {
    if Path::new(path).extension().is_some() {
        path.to_string()
    } else {
        format!("{path}.do")
    }
}

fn positional_locals(args: Vec<String>) -> HashMap<String, String> {
    let mut locals: HashMap<String, String> = args
        .iter()
        .enumerate()
        .map(|(index, arg)| ((index + 1).to_string(), arg.clone()))
        .collect();
    if !args.is_empty() {
        locals.insert("0".to_string(), args.join(" "));
    }
    locals
}

fn return_code(args: &str) -> Result<i32, Failure> {
    let code = args.split(',').next().unwrap_or("").trim();
    if code.is_empty() {
        return Ok(0);
    }
    code.parse()
        .map_err(|_| Failure::Command(StataError::new(198, "invalid syntax")))
}

fn exit(args: &str) -> Result<(), Failure> {
    match return_code(args)? {
        0 => Err(Failure::Exit),
        rc => Err(Failure::Command(StataError::new(rc, ""))),
    }
}

fn raise(args: &str) -> Result<(), Failure> {
    match return_code(args)? {
        0 => Ok(()),
        rc => Err(Failure::Command(StataError::new(rc, ""))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::macros::MacroScope;

    #[derive(Default)]
    struct Recorder {
        files: HashMap<String, String>,
        seen: Vec<String>,
    }

    impl Recorder {
        fn with(files: &[(&str, &str)]) -> Self {
            Recorder {
                files: files
                    .iter()
                    .map(|(name, body)| (name.to_string(), body.to_string()))
                    .collect(),
                seen: Vec::new(),
            }
        }
    }

    impl Host for Recorder {
        fn execute(
            &mut self,
            command: &str,
            macros: &mut MacroStore,
            context: Context,
        ) -> Result<(), StataError> {
            if let Some(body) = command.strip_prefix("local ") {
                return macros
                    .define(MacroScope::Local, body)
                    .map_err(|e| StataError::new(198, e.to_string()));
            }
            if let Some(body) = command.strip_prefix("global ") {
                return macros
                    .define(MacroScope::Global, body)
                    .map_err(|e| StataError::new(198, e.to_string()));
            }
            if command.starts_with("bogus") {
                return Err(StataError::new(199, "unrecognized command: bogus"));
            }
            let quiet = if context.quiet { "quiet " } else { "" };
            self.seen.push(format!("{quiet}{command} [{}]", context.rc));
            Ok(())
        }

        fn condition(&mut self, expression: &str, context: Context) -> Result<bool, StataError> {
            let expression = expression.replace("_rc", &context.rc.to_string());
            let (left, right) = expression.split_once("==").unwrap_or(("1", "1"));
            Ok(left.trim() == right.trim())
        }

        fn expand_varlist(&mut self, varlist: &str) -> Result<Vec<String>, StataError> {
            Ok(varlist.split_whitespace().map(str::to_string).collect())
        }

        fn read_file(&mut self, path: &str) -> Result<String, StataError> {
            self.files
                .get(path)
                .cloned()
                .ok_or_else(|| StataError::new(601, format!("file {path} not found")))
        }
    }

    fn run(files: &[(&str, &str)], main: &str) -> (Vec<String>, Result<(), DoError>) {
        let mut host = Recorder::with(files);
        let mut session = Session::default();
        let result = run_source(&mut session, "main.do", main, &mut host);
        (host.seen, result)
    }

    #[test]
    fn error_in_nested_do_reports_inner_file_line_and_rc() {
        let child = "display c\n\nbogus\ndisplay never";
        let (seen, result) = run(&[("child.do", child)], "display a\ndo child\ndisplay never");
        assert_eq!(seen, ["display a [0]", "display c [0]"]);
        let error = result.unwrap_err();
        assert_eq!(
            error,
            located("child.do", 3, 199, "unrecognized command: bogus".into())
        );
        assert_eq!(
            error.to_string(),
            "child.do, line 3: unrecognized command: bogus\nr(199);"
        );
    }

    #[test]
    fn capture_sets_rc_and_continues() {
        let main = "capture bogus\ndisplay x\ncap noisily error 459\ndisplay y\ncapture display z\nif _rc == 0 {\ndisplay ok\n}";
        let (seen, result) = run(&[], main);
        assert!(result.is_ok());
        assert_eq!(
            seen,
            [
                "display x [199]",
                "display y [459]",
                "quiet display z [459]",
                "display ok [0]"
            ]
        );
    }

    #[test]
    fn capture_catches_failing_do_file() {
        let (seen, result) = run(
            &[("child.do", "bogus")],
            "capture do child\ndisplay rc\ncapture do missing\ndisplay rc",
        );
        assert!(result.is_ok());
        assert_eq!(seen, ["display rc [199]", "display rc [601]"]);
    }

    #[test]
    fn exit_leaves_only_the_current_file() {
        let child = "display c\nexit\ndisplay never";
        let (seen, result) = run(&[("child.do", child)], "do child\ndisplay after\nexit");
        assert!(result.is_ok());
        assert_eq!(seen, ["display c [0]", "display after [0]"]);
        let (_, result) = run(&[], "display a\nexit 459");
        assert_eq!(
            result.unwrap_err(),
            located("main.do", 2, 459, String::new())
        );
        let (_, result) = run(&[], "error 0\nerror 198");
        assert_eq!(result.unwrap_err().line, 2);
    }

    #[test]
    fn run_is_quiet_and_locals_follow_scope() {
        let child = "display `1' `2' [`x'] $g\nlocal x child";
        let main =
            "local x main\nglobal g G\nrun child.do p q\ndisplay `x'\ninclude child\ndisplay `x'";
        let (seen, result) = run(&[("child.do", child)], main);
        assert!(result.is_ok());
        assert_eq!(
            seen,
            [
                "quiet display p q [] G [0]",
                "display main [0]",
                "display   [main] G [0]",
                "display child [0]"
            ]
        );
    }

    #[test]
    fn structural_errors_are_located() {
        let (_, result) = run(&[], "display a\nforvalues i = 1/2 {\ndisplay b");
        assert_eq!(result.unwrap_err().rc, 198);
        let (_, result) = run(&[], "do");
        assert_eq!(result.unwrap_err().rc, 198);
    }

    #[test]
    fn corpus_case_stops_at_first_uncaptured_error() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
        let read = |name: &str| std::fs::read_to_string(root.join(name)).unwrap_or_default();
        let child = read("do_runtime_child.do");
        let main = read("do_runtime.do");
        let (seen, result) = run(&[("do_runtime_child.do", &child)], &main);
        let error = result.unwrap_err();
        assert_eq!(
            (error.file.as_str(), error.rc),
            ("do_runtime_child.do", 459)
        );
        assert!(!seen.iter().any(|line| line.contains("not reached")));
    }
}
