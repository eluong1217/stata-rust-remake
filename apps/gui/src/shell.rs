use opendo_estimate::Frontend;
use opendo_lang::{run_source, Context, Session};

pub struct VariableRow {
    pub name: String,
    pub storage_type: String,
    pub format: String,
    pub label: String,
}

#[derive(Default)]
pub struct Shell {
    frontend: Frontend,
    pub results: String,
    pub history: Vec<String>,
    session: Session,
}

impl Shell {
    pub fn run(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        self.history.push(line.to_string());
        self.results.push_str(&format!(". {line}\n"));
        let before = self.frontend.state.output.len();
        let result =
            self.frontend
                .registry
                .execute(line, &mut self.frontend.state, Context::default());
        self.results.push_str(&self.frontend.state.output[before..]);
        if let Err(error) = result {
            self.results
                .push_str(&format!("{}\nr({});\n", error.message, error.rc));
        }
        self.results.push('\n');
    }

    pub fn data(&self) -> &opendo_data::Dataset {
        &self.frontend.state.data
    }

    pub fn is_command(&self, word: &str) -> bool {
        self.frontend.registry.resolve(word).is_some()
    }

    pub fn run_do(&mut self, file: &str, source: &str) {
        let before = self.frontend.state.output.len();
        let result = run_source(&mut self.session, file, source, &mut self.frontend);
        self.results.push_str(&self.frontend.state.output[before..]);
        if let Err(error) = result {
            self.results.push_str(&format!("{error}\n"));
        }
        self.results.push('\n');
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
    }

    #[test]
    fn unknown_command_reports_r199() {
        let mut shell = Shell::default();
        shell.run("frobnicate");
        assert!(shell.results.contains("r(199);"));
    }
}
