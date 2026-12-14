use opendo_commands::{
    parse_bound, register_ado, register_aggregation, register_conversion, register_describe,
    register_egen, register_estout, register_files, register_frames, register_generation,
    register_graph, register_io, register_labels, register_matrix, register_merge,
    register_porting, register_preserve, register_recode, register_reshape, register_results,
    register_sorting, register_statistics, register_structural, DataState, Registry,
};
use opendo_data::Dataset;
use opendo_eval::{evaluate, Column};
use opendo_lang::{resolve_varlist, Context, Host, MacroScope, MacroStore, StataError};

use crate::{
    register_binary, register_eststo, register_esttab, register_panel, register_postestimation,
    register_regress, register_ttest,
};

pub fn register_all(registry: &mut Registry<DataState>) {
    register_structural(registry);
    register_generation(registry);
    register_egen(registry);
    register_estout(registry);
    register_sorting(registry);
    register_io(registry);
    register_files(registry);
    register_graph(registry);
    register_describe(registry);
    register_statistics(registry);
    register_aggregation(registry);
    register_conversion(registry);
    register_labels(registry);
    register_matrix(registry);
    register_merge(registry);
    register_porting(registry);
    register_frames(registry);
    register_preserve(registry);
    register_recode(registry);
    register_reshape(registry);
    register_results(registry);
    register_regress(registry);
    register_binary(registry);
    register_panel(registry);
    register_postestimation(registry);
    register_eststo(registry);
    register_esttab(registry);
    register_ttest(registry);
    register_ado(registry);
}

pub struct Frontend {
    pub registry: Registry<DataState>,
    pub state: DataState,
}

impl Default for Frontend {
    fn default() -> Self {
        let mut registry = Registry::new();
        register_all(&mut registry);
        Frontend {
            registry,
            state: DataState::new(),
        }
    }
}

impl Host for Frontend {
    fn execute(
        &mut self,
        command: &str,
        macros: &mut MacroStore,
        context: Context,
    ) -> Result<(), StataError> {
        let (word, rest) = command
            .split_once(char::is_whitespace)
            .unwrap_or((command, ""));
        let scope = match word {
            "local" => Some(MacroScope::Local),
            "global" => Some(MacroScope::Global),
            _ => None,
        };
        match scope {
            Some(scope) => macros
                .define(scope, rest)
                .map_err(|error| StataError::new(198, error.to_string())),
            None => {
                let result = self.registry.execute(command, &mut self.state, context);
                for (name, value) in std::mem::take(&mut self.state.new_locals) {
                    macros
                        .set(MacroScope::Local, &name, &value)
                        .map_err(|error| StataError::new(198, error.to_string()))?;
                }
                result
            }
        }
    }

    fn echo(&mut self, line: &str) {
        let first_line = line.lines().next().unwrap_or("");
        self.state.print(&format!(". {first_line}"));
    }

    fn report(&mut self, message: &str) {
        self.state.print(message);
    }

    fn read_file(&mut self, path: &str) -> Result<String, StataError> {
        let resolved = match &self.state.directory {
            Some(directory) => directory.join(path),
            None => std::path::PathBuf::from(path),
        };
        std::fs::read_to_string(resolved)
            .map_err(|_| StataError::new(601, format!("file {path} not found")))
    }

    fn enter_do_file(&mut self) {
        self.state.enter_level();
    }

    fn leave_do_file(&mut self) {
        self.state.leave_level();
    }

    fn return_from_rclass(&mut self) {
        let results = &mut self.state.results;
        results.r = std::mem::take(&mut results.returning);
    }

    fn condition(&mut self, expression: &str, _context: Context) -> Result<bool, StataError> {
        let empty = Dataset::with_observations(1);
        let data = if self.state.data.n_obs() == 0 {
            &empty
        } else {
            &self.state.data
        };
        let expr = parse_bound(expression, data, &self.state.results)?;
        let column = evaluate(&expr, data)
            .map_err(|e| StataError::new(i32::from(e.return_code()), e.to_string()))?;
        match column {
            Column::Numeric(values) => Ok(values
                .first()
                .is_some_and(|value| value.as_number() != Some(0.0))),
            Column::Text(_) => Err(StataError::new(109, "type mismatch")),
        }
    }

    fn expand_varlist(&mut self, varlist: &str) -> Result<Vec<String>, StataError> {
        let names: Vec<&str> = self.state.data.variable_names().collect();
        resolve_varlist(varlist, &names)
            .map_err(|error| StataError::new(i32::from(error.return_code()), error.to_string()))
    }
}
