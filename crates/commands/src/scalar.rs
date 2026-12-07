use opendo_eval::{evaluate, Column};
use opendo_lang::{Command, Context, StataError};

use crate::results::{evaluate_scalar, parse_bound, Matrix, ReturnStore, Value};
use crate::select::{
    eval_error, has_arguments, invalid_syntax, plural, reject_options, selected_rows,
};
use crate::state::DataState;
use crate::{Registry, StataCommand};

pub fn register_results(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Scalar));
    registry.register(Box::new(Return { extended: false }));
    registry.register(Box::new(Return { extended: true }));
    registry.register(Box::new(Assert));
}

pub(crate) fn valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
        && name.len() <= 32
}

struct Scalar;

impl StataCommand<DataState> for Scalar {
    fn name(&self) -> &'static str {
        "scalar"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "[define] name = exp | list [names] | drop names"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        reject_options(command, &[])?;
        let words: Vec<&str> = command.arguments.split_whitespace().collect();
        match words.as_slice() {
            ["list", names @ ..] => list(state, names),
            ["drop", names @ ..] => drop_scalars(state, names),
            ["define", name] => define(command, state, name),
            [name] => define(command, state, name),
            _ => Err(invalid_syntax()),
        }
    }
}

fn define(command: &Command, state: &mut DataState, name: &str) -> Result<(), StataError> {
    if !valid_name(name) {
        return Err(StataError::new(198, format!("invalid name {name}")));
    }
    let text = command
        .exp
        .as_deref()
        .ok_or_else(|| StataError::new(100, "= required"))?;
    let value = evaluate_scalar(text, &state.results)?;
    state.results.scalars.insert(name.to_string(), value);
    Ok(())
}

fn list(state: &mut DataState, names: &[&str]) -> Result<(), StataError> {
    let chosen: Vec<String> = if names.is_empty() {
        state.results.scalars.keys().cloned().collect()
    } else {
        names.iter().map(|name| name.to_string()).collect()
    };
    for name in chosen {
        let value = state
            .results
            .scalars
            .get(&name)
            .ok_or_else(|| StataError::new(111, format!("scalar {name} not found")))?;
        let line = match value {
            Value::Number(_) => format!("{name:>9} = {:>10}", value.display()),
            Value::Text(text) => format!("{name:>9} = {text}"),
        };
        state.print(&line);
    }
    Ok(())
}

fn drop_scalars(state: &mut DataState, names: &[&str]) -> Result<(), StataError> {
    if names == ["_all"] {
        state.results.scalars.clear();
        return Ok(());
    }
    for name in names {
        state
            .results
            .scalars
            .remove(*name)
            .ok_or_else(|| StataError::new(111, format!("scalar {name} not found")))?;
    }
    Ok(())
}

struct Return {
    extended: bool,
}

impl StataCommand<DataState> for Return {
    fn name(&self) -> &'static str {
        if self.extended {
            "ereturn"
        } else {
            "return"
        }
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "list | clear"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        reject_options(command, &[])?;
        let prefix = if self.extended { 'e' } else { 'r' };
        if !self.extended {
            if let Some(result) = return_value(command, state) {
                return result;
            }
        }
        match command.arguments.trim() {
            "list" => {
                let lines = return_lines(prefix, store(state, self.extended));
                for line in lines {
                    state.print(&line);
                }
                Ok(())
            }
            "clear" => {
                if self.extended {
                    state.results.e.clear();
                    state.data.set_estimation_sample(None);
                } else {
                    state.results.r.clear();
                }
                Ok(())
            }
            _ => Err(invalid_syntax()),
        }
    }
}

fn return_value(command: &Command, state: &mut DataState) -> Option<Result<(), StataError>> {
    let words: Vec<&str> = command.arguments.split_whitespace().collect();
    match words.as_slice() {
        ["scalar", name] => Some(return_scalar(command, state, name)),
        ["local", name, ..] => {
            let text = command.raw.trim_start();
            let text = text
                .splitn(3, char::is_whitespace)
                .nth(2)
                .unwrap_or("")
                .trim();
            let text = text
                .strip_prefix('"')
                .and_then(|inner| inner.strip_suffix('"'))
                .unwrap_or(text);
            let macros = &mut state.results.returning.macros;
            macros.retain(|(candidate, _)| candidate != name);
            macros.insert(0, (name.to_string(), text.to_string()));
            Some(Ok(()))
        }
        _ => None,
    }
}

fn return_scalar(command: &Command, state: &mut DataState, name: &str) -> Result<(), StataError> {
    if !valid_name(name) {
        return Err(StataError::new(198, format!("invalid name {name}")));
    }
    let text = command
        .exp
        .as_deref()
        .ok_or_else(|| StataError::new(100, "= required"))?;
    let value = evaluate_scalar(text, &state.results)?;
    let scalars = &mut state.results.returning.scalars;
    scalars.retain(|(candidate, _)| candidate != name);
    scalars.insert(0, (name.to_string(), value));
    Ok(())
}

fn store(state: &DataState, extended: bool) -> &ReturnStore {
    if extended {
        &state.results.e
    } else {
        &state.results.r
    }
}

fn return_lines(prefix: char, store: &ReturnStore) -> Vec<String> {
    let mut lines = Vec::new();
    if !store.scalars.is_empty() {
        lines.push("scalars:".to_string());
        for (name, value) in &store.scalars {
            lines.push(format!(
                "{:>22} =  {}",
                format!("{prefix}({name})"),
                value.display()
            ));
        }
    }
    if !store.macros.is_empty() {
        lines.push("macros:".to_string());
        for (name, text) in &store.macros {
            lines.push(format!("{:>22} : \"{text}\"", format!("{prefix}({name})")));
        }
    }
    if !store.matrices.is_empty() {
        lines.push("matrices:".to_string());
        for (name, matrix) in &store.matrices {
            lines.push(shape_line(prefix, name, matrix));
        }
    }
    lines
}

fn shape_line(prefix: char, name: &str, matrix: &Matrix) -> String {
    format!(
        "{:>22} : {} x {}",
        format!("{prefix}({name})"),
        matrix.rows,
        matrix.cols
    )
}

struct Assert;

impl StataCommand<DataState> for Assert {
    fn name(&self) -> &'static str {
        "assert"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "exp [if] [in] [, rc0]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        reject_options(command, &["rc0"])?;
        if !has_arguments(command) {
            return Err(StataError::new(100, "exp required"));
        }
        assert_expression(command, state)
    }
}

fn assert_expression(command: &Command, state: &mut DataState) -> Result<(), StataError> {
    let selected = selected_rows(command, &state.data)?;
    let expr = parse_bound(&command.arguments, &state.data, &state.results)?;
    let truth = match evaluate(&expr, &state.data).map_err(eval_error)? {
        Column::Numeric(values) => values,
        Column::Text(_) => return Err(StataError::new(109, "type mismatch")),
    };
    let observed = selected.iter().filter(|&&row| row).count();
    let contradictions = truth
        .iter()
        .zip(&selected)
        .filter(|(value, &row)| row && value.as_number() == Some(0.0))
        .count();
    if contradictions == 0 {
        return Ok(());
    }
    let counts = format!(
        "  {} in {}",
        plural(contradictions, "contradiction", "contradictions"),
        plural(observed, "observation", "observations")
    );
    state.print(&counts);
    if command.options.iter().any(|option| option.name == "rc0") {
        return Ok(());
    }
    Err(StataError::new(9, "assertion is false"))
}
