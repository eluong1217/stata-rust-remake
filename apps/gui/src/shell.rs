use std::{io, path::PathBuf};

use opendo_lang::{
    is_file_command, run_command, run_source, CommandError, Context, Host, MacroStore, Session,
    StataError,
};
use opendo_output::LoggedFrontend;

pub struct VariableRow {
    pub name: String,
    pub storage_type: String,
    pub format: String,
    pub label: String,
}

pub struct HistoryEntry {
    pub command: String,
    pub time: String,
    pub rc: i32,
    pub message: String,
}

impl HistoryEntry {
    fn new(command: &str, rc: i32, message: String) -> Self {
        Self {
            command: command.to_string(),
            time: now_text(),
            rc,
            message,
        }
    }
}

fn now_text() -> String {
    chrono::Local::now().format("%I:%M:%S %p").to_string()
}

pub fn window_title(dataset: Option<&str>) -> String {
    format!(
        "OpenStata (v{}) - [{}]",
        env!("CARGO_PKG_VERSION"),
        dataset.unwrap_or("untitled")
    )
}

#[derive(Default)]
pub struct Shell {
    frontend: LoggedFrontend,
    pub results: String,
    pub history: Vec<HistoryEntry>,
    pub last_error: Option<String>,
    session: Session,
}

impl Shell {
    pub fn run(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        let before = self.frontend.state.output.len();
        self.frontend.state.print(&format!(". {line}"));
        let result = if is_file_command(line) {
            run_command(&mut self.session, line, &mut self.frontend)
        } else {
            self.frontend.run_typed(line).map_err(CommandError::Command)
        };
        self.results.push_str(&self.frontend.state.output[before..]);
        let mut rc = 0;
        let mut message = String::new();
        self.last_error = None;
        if let Err(error) = result {
            rc = error.rc();
            message = error.to_string();
            match &error {
                CommandError::Command(error) => {
                    self.last_error = Some(format!("{} r({})", error.message, error.rc));
                    self.results
                        .push_str(&format!("{}\nr({});\n", error.message, error.rc));
                }
                CommandError::Located(error) => {
                    self.last_error = Some(error.to_string());
                    self.results.push_str(&format!("{error}\n"));
                }
            }
        }
        self.results.push('\n');
        self.history.push(HistoryEntry::new(line, rc, message));
    }

    pub(crate) fn working_directory(&self) -> io::Result<PathBuf> {
        match &self.frontend.state.directory {
            Some(directory) => Ok(directory.clone()),
            None => std::env::current_dir(),
        }
    }

    pub fn dataset_name(&self) -> Option<&str> {
        self.frontend
            .state
            .source
            .as_deref()?
            .rsplit(['/', '\\'])
            .next()
    }

    pub fn data(&self) -> &opendo_data::Dataset {
        &self.frontend.state.data
    }

    pub fn is_command(&self, word: &str) -> bool {
        self.frontend.registry.resolve(word).is_some()
    }

    pub fn run_do(&mut self, file: &str, source: &str) {
        let before = self.frontend.state.output.len();
        let mut host = HistoryHost {
            frontend: &mut self.frontend,
            history: &mut self.history,
        };
        let result = run_source(&mut self.session, file, source, &mut host);
        self.results.push_str(&self.frontend.state.output[before..]);
        self.last_error = None;
        if let Err(error) = result {
            self.results.push_str(&format!("{error}\n"));
            self.last_error = Some(error.to_string());
        }
        self.results.push('\n');
    }

    pub fn report_error(&mut self, message: &str) {
        self.results.push_str(&format!("{message}\n\n"));
        self.last_error = Some(message.to_string());
    }

    pub fn variables(&self) -> Vec<VariableRow> {
        self.frontend
            .state
            .data
            .variables()
            .iter()
            .map(|v| VariableRow {
                name: v.name().to_string(),
                storage_type: v.storage_type().to_string(),
                format: v.format().to_string(),
                label: v.label().to_string(),
            })
            .collect()
    }
}

struct HistoryHost<'a> {
    frontend: &'a mut LoggedFrontend,
    history: &'a mut Vec<HistoryEntry>,
}

impl Host for HistoryHost<'_> {
    fn execute(
        &mut self,
        command: &str,
        macros: &mut MacroStore,
        context: Context,
    ) -> Result<(), StataError> {
        let result = self.frontend.execute(command, macros, context);
        let (rc, message) = match &result {
            Ok(()) => (0, String::new()),
            Err(error) => (error.rc, error.message.clone()),
        };
        self.history.push(HistoryEntry::new(command, rc, message));
        result
    }

    fn condition(&mut self, expression: &str, context: Context) -> Result<bool, StataError> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_output_and_variables_appear() {
        let mut shell = Shell::default();
        shell.run("clear");
        shell.run("set obs 3");
        shell.run("generate x = 1");
        shell.run("count");
        assert!(shell.results.contains(". count\n"));
        assert_eq!(shell.history.len(), 4);
        let names: Vec<_> = shell.variables().into_iter().map(|v| v.name).collect();
        assert_eq!(names, ["x"]);
    }

    #[test]
    fn do_source_runs_through_the_registry_with_control_flow() {
        let mut shell = Shell::default();
        shell.run_do(
            "t.do",
            "clear\nlocal n 2\nif `n' == 2 {\ngenerate x = 1\n}\ncount\n",
        );
        assert!(shell.results.contains(". count\n"), "{}", shell.results);
        let names: Vec<_> = shell.variables().into_iter().map(|v| v.name).collect();
        assert_eq!(names, ["x"]);
    }

    #[test]
    fn do_source_error_reports_file_line_and_rc() {
        let mut shell = Shell::default();
        shell.run_do("t.do", "clear\nfrobnicate\n");
        assert!(shell.results.contains("t.do, line 2"));
        assert!(shell.results.contains("r(199);"));
    }

    #[test]
    fn run_do_matches_the_cli_recorded_output() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/run_basic");
        let dta = std::env::temp_dir().join("opendo_run_basic_gui.dta");
        let csv = dir.join("data.csv");
        let source = std::fs::read_to_string(dir.join("input.do"))
            .unwrap()
            .replace("{DTA}", &dta.display().to_string())
            .replace("{CSV}", &csv.display().to_string());
        let mut shell = Shell::default();
        shell.run_do("run_basic.do", &source);
        let output = shell
            .results
            .strip_suffix('\n')
            .unwrap()
            .replace(&dta.display().to_string(), "{DTA}")
            .replace(&csv.display().to_string(), "{CSV}");
        let expected = std::fs::read_to_string(dir.join("expected.txt")).unwrap();
        assert_eq!(output, expected);
        assert_eq!(shell.dataset_name(), Some("opendo_run_basic_gui.dta"));

        shell.run("clear all");
        assert_eq!(shell.dataset_name(), None);
    }

    #[test]
    fn typed_do_matches_run_do_and_resolves_against_cd() {
        let dir = std::env::temp_dir().join("opendo_typed_do");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("t.do"), "clear\nset obs 3\ncount\n").unwrap();
        std::fs::write(dir.join("bad.do"), "clear\nfrobnicate\n").unwrap();
        let mut shell = Shell::default();
        shell.run(&format!("cd \"{}\"", dir.display()));
        shell.run("do t");
        shell.run("run t.do");
        shell.run("include t.do");
        shell.run("do bad");
        shell.run("do missing");
        let mut direct = Shell::default();
        direct.run_do("t.do", "clear\nset obs 3\ncount\n");
        assert!(shell.results.contains(&direct.results), "{}", shell.results);
        assert_eq!(shell.history[1].rc, 0);
        assert_eq!(shell.history[4].rc, 199);
        assert!(shell.history[4].message.contains("bad.do, line 2"));
        assert_eq!(shell.history[5].rc, 601);
    }

    #[test]
    fn version_and_help_are_commands() {
        let mut shell = Shell::default();
        shell.run("version");
        shell.run("help");
        assert_eq!(shell.history[0].rc, 0);
        assert_eq!(shell.history[1].rc, 0);
        assert!(shell.results.contains("OpenStata version"));
    }

    #[test]
    fn history_records_rc_and_time() {
        let mut shell = Shell::default();
        shell.run("clear");
        shell.run("frobnicate");
        assert_eq!(shell.history[0].rc, 0);
        assert_eq!(shell.history[1].rc, 199);
        assert_eq!(shell.history[1].command, "frobnicate");
        assert!(chrono::NaiveTime::parse_from_str(&shell.history[1].time, "%I:%M:%S %p").is_ok());
    }

    #[test]
    fn failing_command_exposes_message_and_rc() {
        let mut shell = Shell::default();
        shell.run("frobnicate");
        assert_eq!(shell.history[0].rc, 199);
        assert!(!shell.history[0].message.is_empty());
        assert_eq!(
            shell.last_error,
            Some(format!("{} r(199)", shell.history[0].message))
        );
        shell.run("clear");
        assert_eq!(shell.last_error, None);
    }

    #[test]
    fn failing_do_file_sets_last_error() {
        let mut shell = Shell::default();
        shell.run_do("t.do", "clear\nfrobnicate\n");
        assert!(shell.last_error.is_some_and(|e| e.contains("t.do, line 2")));
    }

    #[test]
    fn report_error_lands_in_results() {
        let mut shell = Shell::default();
        shell.report_error("cannot open x.do: gone");
        assert!(shell.results.contains("cannot open x.do: gone"));
        assert!(shell.last_error.is_some());
    }

    #[test]
    fn window_title_names_dataset_or_untitled() {
        assert_eq!(
            window_title(None),
            concat!("OpenStata (v", env!("CARGO_PKG_VERSION"), ") - [untitled]")
        );
        assert_eq!(
            window_title(Some("auto.dta")),
            concat!("OpenStata (v", env!("CARGO_PKG_VERSION"), ") - [auto.dta]")
        );
    }

    #[test]
    fn unknown_command_reports_r199() {
        let mut shell = Shell::default();
        shell.run("frobnicate");
        assert!(shell.results.contains("r(199);"));
    }

    #[test]
    fn typed_log_writes_echo_and_output() {
        let dir = std::env::temp_dir().join(format!("opendo_gui_log_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut shell = Shell::default();
        shell.run(&format!("cd \"{}\"", dir.display()));
        shell.run("log using g.log, replace text");
        shell.run("display \"hi\"");
        shell.run("log close");
        shell.run("display \"later\"");
        let log = std::fs::read_to_string(dir.join("g.log")).unwrap();
        assert!(log.contains(". display \"hi\"\nhi\n"), "{log}");
        assert!(log.contains(". log close\n"), "{log}");
        assert!(
            !log.contains("later") && !log.contains("log using"),
            "{log}"
        );
    }
}
