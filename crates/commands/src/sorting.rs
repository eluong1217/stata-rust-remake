use opendo_data::{gsort_order, sort_order, SortKeySpec};
use opendo_lang::{Command, Context, StataError};

use crate::select::{
    data_error, has_arguments, has_row_selection, invalid_syntax, reject_options, resolve_names,
    varlist_required,
};
use crate::state::DataState;
use crate::{Registry, StataCommand};

pub fn register_sorting(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Sort));
    registry.register(Box::new(Gsort));
}

struct Sort;

impl StataCommand<DataState> for Sort {
    fn name(&self) -> &'static str {
        "sort"
    }
    fn min_abbrev(&self) -> usize {
        2
    }
    fn syntax(&self) -> &'static str {
        "varlist"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        if has_row_selection(command) || !command.options.is_empty() {
            return Err(invalid_syntax());
        }
        if !has_arguments(command) {
            return Err(varlist_required());
        }
        let keys = resolve_names(&command.arguments, &state.data)?;
        let key_names: Vec<&str> = keys.iter().map(String::as_str).collect();
        let order = sort_order(&state.data, &key_names).map_err(data_error)?;
        state.data.permute_rows(&order).map_err(data_error)?;
        state.changed = true;
        state.data.set_sorted_by(&key_names).map_err(data_error)
    }
}

struct Gsort;

impl StataCommand<DataState> for Gsort {
    fn name(&self) -> &'static str {
        "gsort"
    }
    fn min_abbrev(&self) -> usize {
        2
    }
    fn syntax(&self) -> &'static str {
        "[+|-]varname [[+|-]varname ...] [, mfirst]"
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
        reject_options(command, &["mfirst"])?;
        if !has_arguments(command) {
            return Err(varlist_required());
        }
        let mut keys = Vec::new();
        for word in command.arguments.split_whitespace() {
            let (descending, text) = match word.strip_prefix('-') {
                Some(rest) => (true, rest),
                None => (false, word.strip_prefix('+').unwrap_or(word)),
            };
            for name in resolve_names(text, &state.data)? {
                keys.push((name, descending));
            }
        }
        let specs: Vec<SortKeySpec> = keys
            .iter()
            .map(|(name, descending)| SortKeySpec {
                name,
                descending: *descending,
            })
            .collect();
        let missing_first = command.options.iter().any(|o| o.name == "mfirst");
        let order = gsort_order(&state.data, &specs, missing_first).map_err(data_error)?;
        state.data.permute_rows(&order).map_err(data_error)?;
        state.changed = true;
        let leading: Vec<&str> = specs
            .iter()
            .take_while(|spec| !spec.descending)
            .map(|spec| spec.name)
            .collect();
        state.data.set_sorted_by(&leading).map_err(data_error)
    }
}
