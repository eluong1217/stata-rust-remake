use opendo_lang::{Command, Context, StataError};

use crate::select::{has_arguments, has_row_selection, invalid_syntax};
use crate::state::DataState;
use crate::{Registry, StataCommand};

pub fn register_preserve(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Preserve));
    registry.register(Box::new(Restore));
}

struct Preserve;

impl StataCommand<DataState> for Preserve {
    fn name(&self) -> &'static str {
        "preserve"
    }
    fn min_abbrev(&self) -> usize {
        8
    }
    fn syntax(&self) -> &'static str {
        "preserve"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        if has_arguments(command) || has_row_selection(command) || !command.options.is_empty() {
            return Err(invalid_syntax());
        }
        state.preserve()
    }
}

struct Restore;

impl StataCommand<DataState> for Restore {
    fn name(&self) -> &'static str {
        "restore"
    }
    fn min_abbrev(&self) -> usize {
        7
    }
    fn syntax(&self) -> &'static str {
        "restore [, not preserve]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        if has_arguments(command) || has_row_selection(command) {
            return Err(invalid_syntax());
        }
        let mut keep_snapshot = false;
        let mut discard = false;
        for option in &command.options {
            match (option.name.as_str(), &option.argument) {
                ("preserve", None) => keep_snapshot = true,
                ("not", None) => discard = true,
                _ => return Err(invalid_syntax()),
            }
        }
        state.restore(keep_snapshot, discard)
    }
}
