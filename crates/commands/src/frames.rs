use opendo_data::Dataset;
use opendo_lang::{Command, Context, StataError};

use crate::select::{
    data_error, has_arguments, has_row_selection, invalid_syntax, option, reject_options,
    resolve_names, selected_rows, varlist_required,
};
use crate::state::DataState;
use crate::{Registry, StataCommand};

pub fn register_frames(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Frame));
    registry.register(Box::new(FramesDir));
    registry.register(Box::new(Pwf));
}

fn split_word(text: &str) -> (&str, &str) {
    let text = text.trim();
    match text.split_once(char::is_whitespace) {
        Some((word, rest)) => (word, rest.trim()),
        None => (text, ""),
    }
}

fn single_name(text: &str) -> Result<&str, StataError> {
    let mut words = text.split_whitespace();
    match (words.next(), words.next()) {
        (Some(name), None) => Ok(name),
        (None, _) => Err(StataError::new(100, "frame name required")),
        _ => Err(invalid_syntax()),
    }
}

fn two_names(text: &str) -> Result<(&str, &str), StataError> {
    let mut words = text.split_whitespace();
    match (words.next(), words.next(), words.next()) {
        (Some(first), Some(second), None) => Ok((first, second)),
        _ => Err(invalid_syntax()),
    }
}

struct Frame;

impl StataCommand<DataState> for Frame {
    fn name(&self) -> &'static str {
        "frame"
    }
    fn min_abbrev(&self) -> usize {
        5
    }
    fn syntax(&self) -> &'static str {
        "frame [pwf | create | change | put | drop | rename | copy | reset] ..."
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        let (sub, rest) = split_word(&command.arguments);
        let plain = !has_row_selection(command) && command.options.is_empty();
        match sub {
            "" if plain => show_current(state),
            "pwf" if plain && rest.is_empty() => show_current(state),
            "create" if plain => state.frame_create(single_name(rest)?),
            "change" if plain => state.frame_change(single_name(rest)?),
            "drop" if plain => state.frame_drop(single_name(rest)?),
            "rename" if plain => {
                let (old, new) = two_names(rest)?;
                state.frame_rename(old, new)
            }
            "copy" if !has_row_selection(command) => copy(command, rest, state),
            "reset" if plain && rest.is_empty() => {
                state.frames_reset();
                Ok(())
            }
            "put" => put(command, rest, state),
            _ => Err(invalid_syntax()),
        }
    }
}

fn show_current(state: &mut DataState) -> Result<(), StataError> {
    let line = format!("(current frame is {})", state.current_frame());
    state.print(&line);
    Ok(())
}

fn copy(command: &Command, rest: &str, state: &mut DataState) -> Result<(), StataError> {
    reject_options(command, &["replace"])?;
    let (source, target) = two_names(rest)?;
    let replace = option(command, "replace").is_some();
    state.frame_copy(source, target, replace)
}

fn put(command: &Command, rest: &str, state: &mut DataState) -> Result<(), StataError> {
    reject_options(command, &["into", "replace"])?;
    let target = match option(command, "into") {
        Some(Some(name)) if !name.trim().is_empty() => name.trim().to_string(),
        _ => return Err(StataError::new(198, "option into() required")),
    };
    if rest.is_empty() {
        return Err(varlist_required());
    }
    let names = resolve_names(rest, &state.data)?;
    let rows = selected_rows(command, &state.data)?;
    let subset = subset_of(&state.data, &names, &rows)?;
    let replace = option(command, "replace").is_some();
    state.frame_install(&target, subset, replace)
}

fn subset_of(data: &Dataset, names: &[String], rows: &[bool]) -> Result<Dataset, StataError> {
    let mut subset = data.clone();
    let unwanted: Vec<String> = data
        .variable_names()
        .filter(|name| !names.iter().any(|wanted| wanted == name))
        .map(str::to_string)
        .collect();
    for name in unwanted {
        subset.drop_variable(&name).map_err(data_error)?;
    }
    subset.retain_rows(rows).map_err(data_error)?;
    subset.set_label("");
    subset.clear_notes();
    subset.set_estimation_sample(None);
    Ok(subset)
}

struct FramesDir;

impl StataCommand<DataState> for FramesDir {
    fn name(&self) -> &'static str {
        "frames"
    }
    fn min_abbrev(&self) -> usize {
        6
    }
    fn syntax(&self) -> &'static str {
        "frames [dir | reset]"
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
        match command.arguments.trim() {
            "" | "dir" => {
                for line in state.frame_listing() {
                    state.print(&line);
                }
                Ok(())
            }
            "reset" => {
                state.frames_reset();
                Ok(())
            }
            _ => Err(invalid_syntax()),
        }
    }
}

struct Pwf;

impl StataCommand<DataState> for Pwf {
    fn name(&self) -> &'static str {
        "pwf"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "pwf"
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
        show_current(state)
    }
}
