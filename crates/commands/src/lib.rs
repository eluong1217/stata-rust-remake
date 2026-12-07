mod ado;
mod aggregate;
mod convert;
mod describe;
mod display;
mod egen;
mod files;
mod generate;
mod io;
mod labels;
mod matrix;
mod merge;
mod moments;
mod porting;
mod preserve;
mod reshape;
mod results;
mod scalar;
mod select;
mod sorting;
mod state;
mod structural;
mod summarize;
mod support;
mod tabstat;
mod tabulate;

pub use ado::register_ado;
pub use aggregate::register_aggregation;
pub use convert::register_conversion;
pub use describe::register_describe;
pub use egen::register_egen;
pub use files::register_files;
pub use generate::register_generation;
pub use io::register_io;
pub use labels::register_labels;
pub use matrix::register_matrix;
pub use merge::register_merge;
pub use porting::register_porting;
pub use preserve::register_preserve;
pub use reshape::register_reshape;
pub use results::{parse_bound, Matrix, Results, ReturnStore, Value};
pub use scalar::register_results;
pub use select::{eval_error, resolve_names, selected_rows};
pub use sorting::register_sorting;
pub use state::DataState;
pub use structural::register_structural;
pub use summarize::register_statistics;

use opendo_lang::{parse_command, Command, Context, StataError};

pub trait StataCommand<S> {
    fn name(&self) -> &'static str;
    fn min_abbrev(&self) -> usize;
    fn syntax(&self) -> &'static str;
    fn run(&self, command: &Command, state: &mut S, context: Context) -> Result<(), StataError>;
}

pub struct Registry<S> {
    commands: Vec<Box<dyn StataCommand<S>>>,
}

impl<S> Default for Registry<S> {
    fn default() -> Self {
        Registry {
            commands: Vec::new(),
        }
    }
}

impl<S> Registry<S> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, command: Box<dyn StataCommand<S>>) {
        self.commands.push(command);
    }

    pub fn resolve(&self, word: &str) -> Option<&dyn StataCommand<S>> {
        let exact = self.commands.iter().find(|c| c.name() == word);
        exact
            .or_else(|| {
                self.commands
                    .iter()
                    .find(|c| word.len() >= c.min_abbrev().max(1) && c.name().starts_with(word))
            })
            .map(|c| c.as_ref())
    }

    pub fn execute(&self, text: &str, state: &mut S, context: Context) -> Result<(), StataError> {
        let parsed =
            parse_command(text, 0).map_err(|e| StataError::new(198, e.kind.to_string()))?;
        let command = self.resolve(&parsed.name).ok_or_else(|| {
            StataError::new(199, format!("command {} not implemented", parsed.name))
        })?;
        command.run(&parsed, state, context)
    }
}
