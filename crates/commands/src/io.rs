use std::fs;
use std::io::{BufReader, ErrorKind};
use std::path::{Path, PathBuf};

use opendo_data::{read_dataset_dta, write_dataset_dta, Dataset};
use opendo_dta::Release;
use opendo_lang::{parse_command, Command, Context, StataError};

use crate::select::{
    data_error, has_arguments, has_row_selection, invalid_syntax, reject_options, resolve_names,
    selected_rows,
};
use crate::state::DataState;
use crate::{Registry, StataCommand};

pub fn register_io(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Use));
    registry.register(Box::new(Save));
}

pub(crate) fn file_name(text: &str) -> Result<String, StataError> {
    let name = text.trim().trim_matches('"');
    if name.is_empty() {
        return Err(StataError::new(100, "filename required"));
    }
    let mut path = PathBuf::from(name);
    if path.extension().is_none() {
        path.set_extension("dta");
    }
    Ok(path.to_string_lossy().into_owned())
}

pub(crate) fn resolve(state: &DataState, name: &str) -> PathBuf {
    match &state.directory {
        Some(directory) => directory.join(name),
        None => Path::new(name).to_path_buf(),
    }
}

pub(crate) fn read_dataset(path: &Path, name: &str) -> Result<(Dataset, String), StataError> {
    let file = fs::File::open(path).map_err(|error| match error.kind() {
        ErrorKind::NotFound => StataError::new(601, format!("file {name} not found")),
        _ => StataError::new(603, format!("file {name} could not be opened")),
    })?;
    let not_stata = || StataError::new(610, format!("file {name} not Stata format"));
    read_dataset_dta(&mut BufReader::with_capacity(1 << 20, file)).map_err(|_| not_stata())
}

pub(crate) fn top_level_comma(text: &str) -> Option<usize> {
    let (mut depth, mut quoted) = (0usize, false);
    for (index, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth = depth.saturating_sub(1),
            ',' if !quoted && depth == 0 => return Some(index),
            _ => {}
        }
    }
    None
}

pub(crate) fn options_text(command: &Command) -> &str {
    if command.options.is_empty() {
        return &command.raw;
    }
    match top_level_comma(&command.raw) {
        Some(index) => &command.raw[..index],
        None => &command.raw,
    }
}

pub(crate) fn split_using(head: &str) -> (Option<&str>, &str) {
    let head = head.trim();
    if let Some(file) = head.strip_prefix("using ") {
        return (Some(""), file);
    }
    match head.split_once(" using ") {
        Some((spec, file)) => (Some(spec), file),
        None => (None, head),
    }
}

fn narrow(data: &mut Dataset, spec: &str) -> Result<(), StataError> {
    let selection = parse_command(&format!("keep {spec}"), 0)
        .map_err(|error| StataError::new(198, error.kind.to_string()))?;
    if has_row_selection(&selection) {
        let rows = selected_rows(&selection, data)?;
        data.retain_rows(&rows).map_err(data_error)?;
    }
    if has_arguments(&selection) {
        let kept = resolve_names(&selection.arguments, data)?;
        let doomed: Vec<String> = data
            .variable_names()
            .filter(|name| !kept.iter().any(|keep| keep == name))
            .map(str::to_string)
            .collect();
        for name in doomed {
            data.drop_variable(&name).map_err(data_error)?;
        }
    }
    Ok(())
}

pub(crate) fn split_selection(file: &str) -> (&str, &str) {
    let file = file.trim();
    let cut = [" if ", " in "]
        .iter()
        .filter_map(|word| file.find(word))
        .min();
    match cut {
        Some(at) => (file[..at].trim(), file[at..].trim()),
        None => (file, ""),
    }
}

struct Use;

impl StataCommand<DataState> for Use {
    fn name(&self) -> &'static str {
        "use"
    }
    fn min_abbrev(&self) -> usize {
        2
    }
    fn syntax(&self) -> &'static str {
        "[varlist] [if] [in] using filename [, clear] | filename [, clear]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        reject_options(command, &["clear"])?;
        let clear = command.options.iter().any(|o| o.name == "clear");
        let (spec, file) = split_using(options_text(command));
        let plain_selection = spec.is_none() && has_row_selection(command);
        let (file, tail) = split_selection(file);
        let name = file_name(if plain_selection {
            &command.arguments
        } else {
            file
        })?;
        if state.changed && !clear {
            return Err(StataError::new(4, "no; data in memory would be lost"));
        }
        let (mut data, timestamp) = read_dataset(&resolve(state, &name), &name)?;
        if !tail.is_empty() {
            narrow(&mut data, tail)?;
        }
        if let Some(spec) = spec {
            narrow(&mut data, spec)?;
        }
        if plain_selection {
            let rows = selected_rows(command, &data)?;
            data.retain_rows(&rows).map_err(data_error)?;
        }
        state.data = data;
        state.changed = false;
        state.source = Some(name);
        state.timestamp = timestamp;
        Ok(())
    }
}

struct Save;

impl StataCommand<DataState> for Save {
    fn name(&self) -> &'static str {
        "save"
    }
    fn min_abbrev(&self) -> usize {
        2
    }
    fn syntax(&self) -> &'static str {
        "filename [, replace]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        reject_options(command, &["replace"])?;
        if has_row_selection(command) {
            return Err(invalid_syntax());
        }
        let name = file_name(&command.arguments)?;
        let path = resolve(state, &name);
        let replace = command.options.iter().any(|o| o.name == "replace");
        if path.exists() && !replace {
            return Err(StataError::new(602, format!("file {name} already exists")));
        }
        let not_opened = || StataError::new(603, format!("file {name} could not be opened"));
        let partial = path.with_extension("dta.partial");
        let mut file = fs::File::create(&partial).map_err(|_| not_opened())?;
        let written = write_dataset_dta(&mut file, &state.data, Release::V117);
        drop(file);
        let finished = written
            .map_err(data_error_io)
            .and_then(|()| fs::rename(&partial, &path).map_err(|_| not_opened()));
        if finished.is_err() {
            let _ = fs::remove_file(&partial);
        }
        finished?;
        state.changed = false;
        state.source = Some(name.clone());
        state.timestamp.clear();
        if !context.quiet {
            state.print(&format!("file {name} saved"));
        }
        Ok(())
    }
}

pub(crate) fn data_error_io(error: opendo_data::IoError) -> StataError {
    StataError::new(198, error.to_string())
}
