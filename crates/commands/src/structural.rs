use opendo_data::Dataset;
use opendo_lang::{Command, Context, StataError};

use crate::select::{data_error, has_row_selection, resolve_names, selected_rows};
use crate::state::DataState;
use crate::{Registry, StataCommand};

pub fn register_structural(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Clear));
    registry.register(Box::new(Count));
    registry.register(Box::new(Drop));
    registry.register(Box::new(Keep));
    registry.register(Box::new(Rename));
    registry.register(Box::new(Order));
}

fn varlist_required() -> StataError {
    StataError::new(100, "varlist required")
}

fn invalid_syntax() -> StataError {
    StataError::new(198, "invalid syntax")
}

fn has_arguments(command: &Command) -> bool {
    !command.arguments.trim().is_empty()
}

fn option<'a>(command: &'a Command, name: &str) -> Option<&'a Option<String>> {
    command
        .options
        .iter()
        .find(|candidate| candidate.name == name)
        .map(|candidate| &candidate.argument)
}

fn retain_and_report(
    state: &mut DataState,
    keep: &[bool],
    context: Context,
) -> Result<(), StataError> {
    let deleted = keep.iter().filter(|&&kept| !kept).count();
    state.data.retain_rows(keep).map_err(data_error)?;
    if !context.quiet {
        let noun = if deleted == 1 {
            "observation"
        } else {
            "observations"
        };
        state.print(&format!("({deleted} {noun} deleted)"));
    }
    Ok(())
}

struct Clear;

impl StataCommand<DataState> for Clear {
    fn name(&self) -> &'static str {
        "clear"
    }
    fn min_abbrev(&self) -> usize {
        2
    }
    fn syntax(&self) -> &'static str {
        "[all]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        let argument = command.arguments.trim();
        if has_row_selection(command) || !(argument.is_empty() || argument == "all") {
            return Err(invalid_syntax());
        }
        state.data = Dataset::new();
        Ok(())
    }
}

struct Count;

impl StataCommand<DataState> for Count {
    fn name(&self) -> &'static str {
        "count"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "[if] [in]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        if has_arguments(command) {
            return Err(invalid_syntax());
        }
        let rows = selected_rows(command, &state.data)?;
        let total = rows.iter().filter(|&&selected| selected).count();
        if !context.quiet {
            state.print(&format!("    {total}"));
        }
        Ok(())
    }
}

struct Drop;

impl StataCommand<DataState> for Drop {
    fn name(&self) -> &'static str {
        "drop"
    }
    fn min_abbrev(&self) -> usize {
        2
    }
    fn syntax(&self) -> &'static str {
        "varlist | [if] [in]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        match (has_arguments(command), has_row_selection(command)) {
            (false, false) => Err(varlist_required()),
            (true, true) => Err(invalid_syntax()),
            (true, false) => {
                for name in resolve_names(&command.arguments, &state.data)? {
                    state.data.drop_variable(&name).map_err(data_error)?;
                }
                Ok(())
            }
            (false, true) => {
                let drop_rows = selected_rows(command, &state.data)?;
                let keep: Vec<bool> = drop_rows.iter().map(|&dropped| !dropped).collect();
                retain_and_report(state, &keep, context)
            }
        }
    }
}

struct Keep;

impl StataCommand<DataState> for Keep {
    fn name(&self) -> &'static str {
        "keep"
    }
    fn min_abbrev(&self) -> usize {
        1
    }
    fn syntax(&self) -> &'static str {
        "varlist | [if] [in]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        match (has_arguments(command), has_row_selection(command)) {
            (false, false) => Err(varlist_required()),
            (true, true) => Err(invalid_syntax()),
            (true, false) => {
                let kept = resolve_names(&command.arguments, &state.data)?;
                let doomed: Vec<String> = state
                    .data
                    .variable_names()
                    .filter(|name| !kept.iter().any(|keep| keep == name))
                    .map(str::to_string)
                    .collect();
                for name in doomed {
                    state.data.drop_variable(&name).map_err(data_error)?;
                }
                Ok(())
            }
            (false, true) => {
                let keep = selected_rows(command, &state.data)?;
                retain_and_report(state, &keep, context)
            }
        }
    }
}

struct Rename;

impl StataCommand<DataState> for Rename {
    fn name(&self) -> &'static str {
        "rename"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "oldname newname | (oldlist) (newlist)"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        if has_row_selection(command) {
            return Err(invalid_syntax());
        }
        let (old, new) = rename_lists(&command.arguments)?;
        if old.len() != new.len() {
            return Err(StataError::new(198, "number of old and new names differ"));
        }
        let old = resolve_each(&old, &state.data)?;
        let mut renamed = state.data.clone();
        for (from, to) in old.iter().zip(&new) {
            renamed.rename_variable(from, to).map_err(data_error)?;
        }
        state.data = renamed;
        Ok(())
    }
}

fn rename_lists(arguments: &str) -> Result<(Vec<String>, Vec<String>), StataError> {
    let words = |text: &str| text.split_whitespace().map(str::to_string).collect();
    let trimmed = arguments.trim();
    if let Some(rest) = trimmed.strip_prefix('(') {
        let (old, rest) = rest.split_once(')').ok_or_else(invalid_syntax)?;
        let new = rest
            .trim()
            .strip_prefix('(')
            .and_then(|rest| rest.strip_suffix(')'))
            .ok_or_else(invalid_syntax)?;
        return Ok((words(old), words(new)));
    }
    let parts: Vec<String> = words(trimmed);
    match parts.as_slice() {
        [old, new] => Ok((vec![old.clone()], vec![new.clone()])),
        [] => Err(StataError::new(100, "varlist required")),
        _ => Err(invalid_syntax()),
    }
}

fn resolve_each(names: &[String], data: &Dataset) -> Result<Vec<String>, StataError> {
    let mut resolved = Vec::new();
    for name in names {
        resolved.extend(resolve_names(name, data)?);
    }
    Ok(resolved)
}

struct Order;

impl StataCommand<DataState> for Order {
    fn name(&self) -> &'static str {
        "order"
    }
    fn min_abbrev(&self) -> usize {
        2
    }
    fn syntax(&self) -> &'static str {
        "varlist [, first | last | before(varname) | after(varname) | alphabetic]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        if has_row_selection(command) {
            return Err(invalid_syntax());
        }
        if !has_arguments(command) {
            return Err(varlist_required());
        }
        let moved = resolve_names(&command.arguments, &state.data)?;
        let all: Vec<String> = state.data.variable_names().map(str::to_string).collect();
        let order = if option(command, "alphabetic").is_some() {
            alphabetic_order(&all, &moved)
        } else if let Some(anchor) = option(command, "before") {
            anchored_order(&all, &moved, anchor, &state.data, 0)?
        } else if let Some(anchor) = option(command, "after") {
            anchored_order(&all, &moved, anchor, &state.data, 1)?
        } else if option(command, "last").is_some() {
            let rest = without(&all, &moved);
            [rest, moved].concat()
        } else {
            let rest = without(&all, &moved);
            [moved, rest].concat()
        };
        let order: Vec<&str> = order.iter().map(String::as_str).collect();
        state.data.reorder_variables(&order).map_err(data_error)
    }
}

fn without(all: &[String], moved: &[String]) -> Vec<String> {
    all.iter()
        .filter(|name| !moved.contains(name))
        .cloned()
        .collect()
}

fn alphabetic_order(all: &[String], moved: &[String]) -> Vec<String> {
    let mut sorted = moved.to_vec();
    sorted.sort();
    let rest = without(all, moved);
    [sorted, rest].concat()
}

fn anchored_order(
    all: &[String],
    moved: &[String],
    anchor: &Option<String>,
    data: &Dataset,
    offset: usize,
) -> Result<Vec<String>, StataError> {
    let text = anchor.as_deref().ok_or_else(invalid_syntax)?;
    let anchor = resolve_names(text, data)?
        .into_iter()
        .next()
        .ok_or_else(invalid_syntax)?;
    if moved.contains(&anchor) {
        return Err(invalid_syntax());
    }
    let rest = without(all, moved);
    let index = rest
        .iter()
        .position(|name| *name == anchor)
        .ok_or_else(invalid_syntax)?;
    let (front, back) = rest.split_at(index + offset);
    Ok([front, moved, back].concat())
}
