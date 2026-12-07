use std::ops::{Deref, DerefMut};

use opendo_estimate::Frontend;
use opendo_lang::{Context, Host, MacroStore, StataError};

use crate::{split_word, Output, OutputError};

#[derive(Default)]
pub struct LoggedFrontend {
    frontend: Frontend,
    output: Output,
    logged: usize,
}

impl Deref for LoggedFrontend {
    type Target = Frontend;

    fn deref(&self) -> &Frontend {
        &self.frontend
    }
}

impl DerefMut for LoggedFrontend {
    fn deref_mut(&mut self) -> &mut Frontend {
        &mut self.frontend
    }
}

fn now() -> String {
    chrono::Local::now()
        .format("%-d %b %Y, %H:%M:%S")
        .to_string()
}

fn stata_error(error: OutputError) -> StataError {
    StataError::new(error.return_code(), error.to_string())
}

impl LoggedFrontend {
    pub fn run_typed(&mut self, line: &str) -> Result<(), StataError> {
        let result = match split_word(line) {
            ("log", args) => self.log_command(args),
            _ => self
                .frontend
                .registry
                .execute(line, &mut self.frontend.state, Context::default()),
        };
        self.flush();
        result
    }

    fn flush(&mut self) {
        let text = &self.frontend.state.output;
        if self.output.log_is_open() {
            let _ = self.output.write(&text[self.logged..]);
            self.output.take_console();
        }
        self.logged = text.len();
    }

    fn log_command(&mut self, args: &str) -> Result<(), StataError> {
        self.flush();
        self.output
            .set_directory(self.frontend.state.directory.clone());
        self.output.log_command(args, &now()).map_err(stata_error)
    }
}

impl Host for LoggedFrontend {
    fn execute(
        &mut self,
        command: &str,
        macros: &mut MacroStore,
        context: Context,
    ) -> Result<(), StataError> {
        let result = match split_word(command) {
            ("log", args) => {
                if !context.quiet {
                    let first_line = command.lines().next().unwrap_or("");
                    self.frontend.state.print(&format!(". {first_line}"));
                }
                self.log_command(args)
            }
            _ => self.frontend.execute(command, macros, context),
        };
        self.flush();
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

    fn read_file(&mut self, path: &str) -> Result<String, StataError> {
        self.frontend.read_file(path)
    }
}
