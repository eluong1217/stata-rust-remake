mod ado;
mod aggregate;
mod convert;
mod delimited;
mod describe;
mod display;
mod egen;
mod estout;
mod export_excel;
mod files;
mod frames;
mod generate;
mod graph;
mod io;
mod labels;
mod matrix;
mod merge;
mod moments;
mod porting;
mod preserve;
mod recode;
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
mod tabsum;
mod tabulate;

pub use ado::register_ado;
pub use aggregate::register_aggregation;
pub use convert::register_conversion;
pub use describe::register_describe;
pub use display::format_number;
pub use egen::register_egen;
pub use estout::register_estout;
pub use files::register_files;
pub use frames::register_frames;
pub use generate::register_generation;
pub use graph::register_graph;
pub use io::register_io;
pub use labels::register_labels;
pub use matrix::register_matrix;
pub use merge::register_merge;
pub use porting::register_porting;
pub use preserve::register_preserve;
pub use recode::register_recode;
pub use reshape::register_reshape;
pub use results::{parse_bound, Matrix, Results, ReturnStore, Value};
pub use scalar::register_results;
pub use select::{eval_error, resolve_names, selected_rows};
pub use sorting::register_sorting;
pub use state::DataState;
pub use structural::register_structural;
pub use summarize::register_statistics;

use opendo_lang::{parse_command, Command, Context, Prefix, StataError};

pub trait StataCommand<S> {
    fn name(&self) -> &'static str;
    fn min_abbrev(&self) -> usize;
    fn syntax(&self) -> &'static str;
    fn takes_colon_prefix(&self) -> bool {
        false
    }
    fn run(&self, command: &Command, state: &mut S, context: Context) -> Result<(), StataError>;
}

fn colon_split(text: &str) -> Option<(&str, &str)> {
    let mut depth = 0usize;
    let mut quoted = false;
    for (index, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth = depth.saturating_sub(1),
            ':' if !quoted && depth == 0 => return Some((&text[..index], &text[index + 1..])),
            _ => {}
        }
    }
    None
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
        let first = text
            .trim_start()
            .split(|c: char| c.is_whitespace() || c == ',' || c == ':')
            .next()
            .unwrap_or("");
        if self.resolve(first).is_some_and(|c| c.takes_colon_prefix()) {
            if let Some((head, inner)) = colon_split(text) {
                self.execute(inner, state, context)?;
                return self.execute(head, state, context);
            }
        }
        let parsed =
            parse_command(text, 0).map_err(|e| StataError::new(198, e.kind.to_string()))?;
        let command = self.resolve(&parsed.name).ok_or_else(|| {
            StataError::new(199, format!("command {} not implemented", parsed.name))
        })?;
        let quiet = parsed
            .prefixes
            .iter()
            .fold(context.quiet, |quiet, prefix| match prefix {
                Prefix::Quietly => true,
                Prefix::Noisily => false,
                _ => quiet,
            });
        command.run(&parsed, state, Context { quiet, ..context })
    }
}
