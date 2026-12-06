use opendo_data::{NumericValue, StorageType};
use opendo_eval::{evaluate, Column};
use opendo_lang::{Command, Context, Expr, StataError};

use crate::results::parse_bound;
use crate::select::{
    data_error, eval_error, invalid_syntax, plural, reject_options, resolve_names, selected_rows,
};
use crate::state::DataState;
use crate::{Registry, StataCommand};

pub fn register_generation(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Generate));
    registry.register(Box::new(Replace));
}

fn expression(command: &Command, state: &DataState) -> Result<Expr, StataError> {
    let text = command
        .exp
        .as_deref()
        .ok_or_else(|| StataError::new(100, "= required"))?;
    parse_bound(text, &state.data, &state.results)
}

fn type_mismatch() -> StataError {
    StataError::new(109, "type mismatch")
}

fn blank_like(column: &Column) -> Column {
    match column {
        Column::Numeric(_) => Column::Numeric(vec![NumericValue::missing(
            opendo_data::MissingCode::SYSTEM,
        )]),
        Column::Text(_) => Column::Text(vec![String::new()]),
    }
}

fn merge(selected: &[bool], new: Column, old: Column) -> Result<Column, StataError> {
    match (new, old) {
        (Column::Numeric(new), Column::Numeric(old)) => {
            Ok(Column::Numeric(pick(selected, new, old)))
        }
        (Column::Text(new), Column::Text(old)) => Ok(Column::Text(pick(selected, new, old))),
        _ => Err(type_mismatch()),
    }
}

fn pick<T>(selected: &[bool], new: Vec<T>, old: Vec<T>) -> Vec<T> {
    selected
        .iter()
        .zip(new.into_iter().zip(old))
        .map(|(&chosen, (new, old))| if chosen { new } else { old })
        .collect()
}

fn all_selected(selected: &[bool]) -> bool {
    selected.iter().all(|&row| row)
}

struct Generate;

impl StataCommand<DataState> for Generate {
    fn name(&self) -> &'static str {
        "generate"
    }
    fn min_abbrev(&self) -> usize {
        1
    }
    fn syntax(&self) -> &'static str {
        "[type] newvar = exp [if] [in]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        reject_options(command, &[])?;
        let words: Vec<&str> = command.arguments.split_whitespace().collect();
        let (declared, name) = match words.as_slice() {
            [name] => (None, *name),
            [storage, name] => (
                Some(
                    storage
                        .parse::<StorageType>()
                        .map_err(|_| invalid_syntax())?,
                ),
                *name,
            ),
            _ => return Err(invalid_syntax()),
        };
        if state.data.has_variable(name) {
            return Err(StataError::new(
                110,
                format!("variable {name} already defined"),
            ));
        }
        let expr = expression(command, state)?;
        let selected = selected_rows(command, &state.data)?;
        let column = evaluate(&expr, &state.data).map_err(eval_error)?;
        let column = blank_unselected(column, &selected);
        let storage = declared.unwrap_or_else(|| column.default_storage());
        if declared.is_some_and(|ty| ty.is_string() != matches!(column, Column::Text(_))) {
            return Err(type_mismatch());
        }
        let missing = match &column {
            Column::Numeric(values) => values.iter().filter(|value| value.is_missing()).count(),
            Column::Text(values) => values.iter().filter(|value| value.is_empty()).count(),
        };
        let array = column.into_array(storage).map_err(eval_error)?;
        state
            .data
            .add_variable(name, storage, array)
            .map_err(data_error)?;
        state.changed = true;
        if missing > 0 && !context.quiet {
            let count = plural(missing, "missing value", "missing values");
            state.print(&format!("({count} generated)"));
        }
        Ok(())
    }
}

fn blank_unselected(column: Column, selected: &[bool]) -> Column {
    if all_selected(selected) {
        return column;
    }
    let blank = blank_like(&column);
    match (column, blank) {
        (Column::Numeric(values), Column::Numeric(blank)) => Column::Numeric(
            values
                .into_iter()
                .zip(selected)
                .map(|(value, &chosen)| if chosen { value } else { blank[0] })
                .collect(),
        ),
        (Column::Text(values), _) => Column::Text(
            values
                .into_iter()
                .zip(selected)
                .map(|(value, &chosen)| if chosen { value } else { String::new() })
                .collect(),
        ),
        (column, _) => column,
    }
}

struct Replace;

impl StataCommand<DataState> for Replace {
    fn name(&self) -> &'static str {
        "replace"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "oldvar = exp [if] [in] [, nopromote]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        reject_options(command, &["nopromote"])?;
        let name = single_variable(command, state)?;
        let expr = expression(command, state)?;
        let selected = selected_rows(command, &state.data)?;
        let new = evaluate(&expr, &state.data).map_err(eval_error)?;
        let old = evaluate(&Expr::Variable(name.clone()), &state.data).map_err(eval_error)?;
        let changes = count_changes(&selected, &new, &old)?;
        let merged = merge(&selected, new, old)?;
        let current = state.data.storage_type(&name).map_err(data_error)?;
        let nopromote = command.options.iter().any(|o| o.name == "nopromote");
        let storage = if nopromote {
            current
        } else {
            merged.storage_to_hold(current)
        };
        let array = merged.into_array(storage).map_err(eval_error)?;
        if storage != current && !context.quiet {
            state.print(&format!("{name} was {current} now {storage}"));
        }
        state
            .data
            .replace_column(&name, storage, array)
            .map_err(data_error)?;
        state.changed = true;
        if !context.quiet {
            state.print(&changes.message());
        }
        Ok(())
    }
}

fn single_variable(command: &Command, state: &DataState) -> Result<String, StataError> {
    let mut names = resolve_names(&command.arguments, &state.data)?;
    match (names.pop(), names.is_empty()) {
        (Some(name), true) => Ok(name),
        _ => Err(invalid_syntax()),
    }
}

struct Changes {
    total: usize,
    to_missing: usize,
}

impl Changes {
    fn message(&self) -> String {
        let count = plural(self.total, "real change", "real changes");
        if self.to_missing > 0 {
            format!("({count} made, {} to missing)", self.to_missing)
        } else {
            format!("({count} made)")
        }
    }
}

fn count_changes(selected: &[bool], new: &Column, old: &Column) -> Result<Changes, StataError> {
    match (new, old) {
        (Column::Numeric(new), Column::Numeric(old)) => {
            let changed: Vec<(&NumericValue, &NumericValue)> = new
                .iter()
                .zip(old)
                .zip(selected)
                .filter(|((new, old), &chosen)| chosen && new != old)
                .map(|((new, old), _)| (new, old))
                .collect();
            Ok(Changes {
                total: changed.len(),
                to_missing: changed
                    .iter()
                    .filter(|(new, old)| new.is_missing() && !old.is_missing())
                    .count(),
            })
        }
        (Column::Text(new), Column::Text(old)) => Ok(Changes {
            total: new
                .iter()
                .zip(old)
                .zip(selected)
                .filter(|((new, old), &chosen)| chosen && new != old)
                .count(),
            to_missing: 0,
        }),
        _ => Err(type_mismatch()),
    }
}
