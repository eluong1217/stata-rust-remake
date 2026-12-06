use opendo_commands::{
    register_aggregation, register_conversion, register_describe, register_egen,
    register_generation, register_io, register_labels, register_matrix, register_merge,
    register_porting, register_reshape, register_results, register_sorting, register_statistics,
    register_structural, DataState, Registry,
};
use opendo_data::Dataset;
use opendo_eval::{evaluate, Column};
use opendo_lang::{
    parse_expression, resolve_varlist, Context, Host, MacroScope, MacroStore, StataError,
};

use crate::{register_binary, register_panel, register_postestimation, register_regress};

pub fn register_all(registry: &mut Registry<DataState>) {
    register_structural(registry);
    register_generation(registry);
    register_egen(registry);
    register_sorting(registry);
    register_io(registry);
    register_describe(registry);
    register_statistics(registry);
    register_aggregation(registry);
    register_conversion(registry);
    register_labels(registry);
    register_matrix(registry);
    register_merge(registry);
    register_porting(registry);
    register_reshape(registry);
    register_results(registry);
    register_regress(registry);
    register_binary(registry);
    register_panel(registry);
    register_postestimation(registry);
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
        if !context.quiet {
            self.state.print(&format!(". {command}"));
        }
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
            None => self.registry.execute(command, &mut self.state, context),
        }
    }

    fn condition(&mut self, expression: &str, _context: Context) -> Result<bool, StataError> {
        let expr = parse_expression(expression)
            .map_err(|error| StataError::new(198, error.to_string()))?;
        let empty = Dataset::with_observations(1);
        let data = if self.state.data.n_obs() == 0 {
            &empty
        } else {
            &self.state.data
        };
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
