mod describe;
mod display;
mod generate;
mod io;
mod matrix;
mod results;
mod scalar;
mod select;
mod sorting;
mod state;
mod structural;

pub use describe::register_describe;
pub use generate::register_generation;
pub use io::register_io;
pub use matrix::register_matrix;
pub use results::{Matrix, Results, ReturnStore, Value};
pub use scalar::register_results;
pub use sorting::register_sorting;
pub use state::DataState;
pub use structural::register_structural;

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
