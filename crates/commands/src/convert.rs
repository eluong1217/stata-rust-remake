use std::collections::{BTreeMap, BTreeSet};

use opendo_data::{MissingCode, NumericValue, StorageType};
use opendo_eval::Column;
use opendo_lang::{Command, Context, StataError};

use crate::display::format_number;
use crate::select::{
    data_error, has_arguments, invalid_syntax, resolve_names, selected_rows, varlist_required,
};
use crate::state::DataState;
use crate::support::{
    add_column, already_defined, check_options, column, find_option, option_text, required_option,
};
use crate::{Registry, StataCommand};

pub fn register_conversion(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Encode));
    registry.register(Box::new(Decode));
    registry.register(Box::new(Destring));
    registry.register(Box::new(Tostring));
}

fn type_mismatch() -> StataError {
    StataError::new(109, "type mismatch")
}

fn system_missing() -> NumericValue {
    NumericValue::missing(MissingCode::SYSTEM)
}

fn single_name(command: &Command, state: &DataState) -> Result<String, StataError> {
    if !has_arguments(command) {
        return Err(varlist_required());
    }
    let mut names = resolve_names(&command.arguments, &state.data)?;
    match (names.pop(), names.is_empty()) {
        (Some(name), true) => Ok(name),
        _ => Err(invalid_syntax()),
    }
}

fn copy_variable_label(state: &mut DataState, from: &str, to: &str) -> Result<(), StataError> {
    let label = state
        .data
        .variable(from)
        .map_err(data_error)?
        .label()
        .to_string();
    state
        .data
        .variable_mut(to)
        .map_err(data_error)?
        .set_label(label);
    Ok(())
}

struct Encode;

impl StataCommand<DataState> for Encode {
    fn name(&self) -> &'static str {
        "encode"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "varname [if] [in], generate(newvar) [label(name)]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        check_options(command, &[("generate", 1), ("label", 3)])?;
        let source = single_name(command, state)?;
        let target = required_option(command, "generate", 1)?;
        if state.data.has_variable(&target) {
            return Err(already_defined(&target));
        }
        let Column::Text(values) = column(&state.data, &source)? else {
            return Err(type_mismatch());
        };
        let selected = selected_rows(command, &state.data)?;
        let label_name = option_text(command, "label", 3)
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| target.clone());
        let mut table = state
            .data
            .value_labels()
            .get(&label_name)
            .cloned()
            .unwrap_or_default();
        let mut codes: BTreeMap<String, i32> = table
            .iter()
            .map(|(code, text)| (text.clone(), *code))
            .collect();
        let fresh: BTreeSet<&String> = values
            .iter()
            .zip(&selected)
            .filter(|(text, &chosen)| chosen && !text.is_empty() && !codes.contains_key(*text))
            .map(|(text, _)| text)
            .collect();
        let first_code = table.keys().next_back().map_or(1, |last| last + 1);
        for (code, text) in (first_code..).zip(fresh) {
            codes.insert(text.clone(), code);
            table.insert(code, text.clone());
        }
        let encoded: Vec<NumericValue> = values
            .iter()
            .zip(&selected)
            .map(|(text, &chosen)| match codes.get(text) {
                Some(code) if chosen && !text.is_empty() => {
                    NumericValue::from_f64(f64::from(*code))
                }
                _ => system_missing(),
            })
            .collect();
        add_column(
            &mut state.data,
            &target,
            StorageType::Long,
            Column::Numeric(encoded),
        )?;
        copy_variable_label(state, &source, &target)?;
        state
            .data
            .variable_mut(&target)
            .map_err(data_error)?
            .set_value_label(Some(label_name.clone()));
        state.data.set_value_label_table(label_name, table);
        state.changed = true;
        Ok(())
    }
}

struct Decode;

impl StataCommand<DataState> for Decode {
    fn name(&self) -> &'static str {
        "decode"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "varname [if] [in], generate(newvar)"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        check_options(command, &[("generate", 1)])?;
        let source = single_name(command, state)?;
        let target = required_option(command, "generate", 1)?;
        if state.data.has_variable(&target) {
            return Err(already_defined(&target));
        }
        let Column::Numeric(values) = column(&state.data, &source)? else {
            return Err(type_mismatch());
        };
        let table = state
            .data
            .variable(&source)
            .map_err(data_error)?
            .value_label()
            .and_then(|name| state.data.value_labels().get(name))
            .ok_or_else(|| StataError::new(182, format!("variable {source} has no value label")))?;
        let selected = selected_rows(command, &state.data)?;
        let decoded: Vec<String> = values
            .iter()
            .zip(&selected)
            .map(|(value, &chosen)| {
                let label = value
                    .as_number()
                    .filter(|number| chosen && number.fract() == 0.0)
                    .and_then(|number| table.get(&(number as i32)));
                label.cloned().unwrap_or_default()
            })
            .collect();
        let column = Column::Text(decoded);
        let storage = column.default_storage();
        add_column(&mut state.data, &target, storage, column)?;
        copy_variable_label(state, &source, &target)?;
        state.changed = true;
        Ok(())
    }
}

enum Parsed {
    Missing,
    Number(f64),
    Invalid,
}

fn parse_number(text: &str) -> Parsed {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed == "." {
        return Parsed::Missing;
    }
    let plain = trimmed
        .chars()
        .all(|c| c.is_ascii_digit() || "+-.eE".contains(c));
    match trimmed.parse::<f64>() {
        Ok(number) if plain && number.is_finite() => Parsed::Number(number),
        _ => Parsed::Invalid,
    }
}

fn smallest_storage(numbers: &[f64], float: bool) -> StorageType {
    let integers = numbers.iter().all(|number| number.fract() == 0.0);
    let within = |low: f64, high: f64| numbers.iter().all(|n| (low..=high).contains(n));
    if !integers {
        if float {
            StorageType::Float
        } else {
            StorageType::Double
        }
    } else if within(-127.0, 100.0) {
        StorageType::Byte
    } else if within(-32_767.0, 32_740.0) {
        StorageType::Int
    } else if within(-2_147_483_647.0, 2_147_483_620.0) {
        StorageType::Long
    } else {
        StorageType::Double
    }
}

struct Conversion {
    source: String,
    target: String,
    column: Column,
    storage: StorageType,
    message: String,
}

fn conversion_targets(
    command: &Command,
    state: &DataState,
    sources: &[String],
) -> Result<(bool, Vec<String>), StataError> {
    let generate = option_text(command, "generate", 3).filter(|text| !text.is_empty());
    let replace = find_option(command, "replace", 3).is_some();
    match (generate, replace) {
        (Some(_), true) | (None, false) => Err(StataError::new(
            198,
            "must specify either generate() or replace",
        )),
        (None, true) => Ok((true, sources.to_vec())),
        (Some(text), false) => {
            let names: Vec<String> = text.split_whitespace().map(str::to_string).collect();
            if names.len() != sources.len() {
                return Err(StataError::new(
                    198,
                    "number of new variables must match number of variables",
                ));
            }
            if let Some(existing) = names.iter().find(|name| state.data.has_variable(name)) {
                return Err(already_defined(existing));
            }
            Ok((false, names))
        }
    }
}

fn apply(
    state: &mut DataState,
    replacing: bool,
    conversions: Vec<Conversion>,
    context: Context,
) -> Result<(), StataError> {
    for conversion in conversions {
        if replacing {
            let array = conversion
                .column
                .into_array(conversion.storage)
                .map_err(crate::select::eval_error)?;
            state
                .data
                .replace_column(&conversion.target, conversion.storage, array)
                .map_err(data_error)?;
            let variable = state
                .data
                .variable_mut(&conversion.target)
                .map_err(data_error)?;
            variable.set_format(conversion.storage.default_format());
            variable.set_value_label(None);
        } else {
            add_column(
                &mut state.data,
                &conversion.target,
                conversion.storage,
                conversion.column,
            )?;
            copy_variable_label(state, &conversion.source, &conversion.target)?;
        }
        if !conversion.message.is_empty() && !context.quiet {
            state.print(&conversion.message);
        }
        state.changed = true;
    }
    Ok(())
}

struct Destring;

impl StataCommand<DataState> for Destring {
    fn name(&self) -> &'static str {
        "destring"
    }
    fn min_abbrev(&self) -> usize {
        4
    }
    fn syntax(&self) -> &'static str {
        "varlist, {generate(newvarlist)|replace} [ignore(\"chars\") force float]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        check_options(
            command,
            &[
                ("generate", 3),
                ("replace", 3),
                ("ignore", 2),
                ("force", 5),
                ("float", 5),
            ],
        )?;
        if !has_arguments(command) {
            return Err(varlist_required());
        }
        let sources = resolve_names(&command.arguments, &state.data)?;
        let (replacing, targets) = conversion_targets(command, state, &sources)?;
        let ignore = option_text(command, "ignore", 2).unwrap_or_default();
        let force = find_option(command, "force", 5).is_some();
        let float = find_option(command, "float", 5).is_some();
        let verb = if replacing { "replaced" } else { "generated" };
        let mut conversions = Vec::new();
        for (source, target) in sources.iter().zip(targets) {
            let Column::Text(values) = column(&state.data, source)? else {
                if context.quiet {
                    continue;
                }
                state.print(&format!("{source}: already numeric; no {verb}"));
                continue;
            };
            conversions.push(destring_one(
                source, target, &values, &ignore, force, float, replacing,
            )?);
        }
        apply(state, replacing, conversions, context)
    }
}

fn destring_one(
    source: &str,
    target: String,
    values: &[String],
    ignore: &str,
    force: bool,
    float: bool,
    replacing: bool,
) -> Result<Conversion, StataError> {
    let mut removed: Vec<char> = Vec::new();
    let mut numbers = Vec::new();
    let mut invalid = 0;
    let mut cells = Vec::with_capacity(values.len());
    for text in values {
        let cleaned: String = text
            .chars()
            .filter(|c| {
                let drop = ignore.contains(*c);
                if drop && !removed.contains(c) {
                    removed.push(*c);
                }
                !drop
            })
            .collect();
        cells.push(match parse_number(&cleaned) {
            Parsed::Number(number) => {
                numbers.push(number);
                NumericValue::from_f64(number)
            }
            Parsed::Missing => system_missing(),
            Parsed::Invalid => {
                invalid += 1;
                system_missing()
            }
        });
    }
    let verb = if replacing { "replaced" } else { "generated" };
    if invalid > 0 && !force {
        let action = if replacing { "replace" } else { "generate" };
        return Err(StataError::new(
            7,
            format!("{source}: contains nonnumeric characters; no {action}"),
        ));
    }
    let storage = smallest_storage(&numbers, float);
    let message = if invalid > 0 {
        let noun = if invalid == 1 {
            "missing value"
        } else {
            "missing values"
        };
        format!(
            "{source}: contains nonnumeric characters; {verb} as {storage} ({invalid} {noun} generated)"
        )
    } else if removed.is_empty() {
        format!("{source}: all characters numeric; {verb} as {storage}")
    } else {
        let list: Vec<String> = removed.iter().map(char::to_string).collect();
        format!(
            "{source}: characters {} removed; {verb} as {storage}",
            list.join(" ")
        )
    };
    Ok(Conversion {
        source: source.to_string(),
        target,
        column: Column::Numeric(cells),
        storage,
        message,
    })
}

struct Tostring;

impl StataCommand<DataState> for Tostring {
    fn name(&self) -> &'static str {
        "tostring"
    }
    fn min_abbrev(&self) -> usize {
        5
    }
    fn syntax(&self) -> &'static str {
        "varlist, {generate(newvarlist)|replace} [format(%fmt) force]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        check_options(
            command,
            &[("generate", 3), ("replace", 3), ("format", 3), ("force", 5)],
        )?;
        if !has_arguments(command) {
            return Err(varlist_required());
        }
        let sources = resolve_names(&command.arguments, &state.data)?;
        let (replacing, targets) = conversion_targets(command, state, &sources)?;
        let format = option_text(command, "format", 3).filter(|text| !text.is_empty());
        let force = find_option(command, "force", 5).is_some();
        let mut conversions = Vec::new();
        for (source, target) in sources.iter().zip(targets) {
            let Column::Numeric(values) = column(&state.data, source)? else {
                if !context.quiet {
                    let action = if replacing { "replace" } else { "generate" };
                    state.print(&format!("{source}: already string; no {action}"));
                }
                continue;
            };
            let old = state.data.storage_type(source).map_err(data_error)?;
            conversions.push(tostring_one(
                source,
                target,
                &values,
                old,
                format.as_deref(),
                force,
                replacing,
            )?);
        }
        apply(state, replacing, conversions, context)
    }
}

fn reversible(text: &str, value: NumericValue, storage: StorageType) -> bool {
    let Some(original) = value.as_number() else {
        return true;
    };
    match text.parse::<f64>() {
        Ok(parsed) if storage == StorageType::Float => parsed as f32 == original as f32,
        Ok(parsed) => parsed == original,
        Err(_) => false,
    }
}

fn tostring_one(
    source: &str,
    target: String,
    values: &[NumericValue],
    old: StorageType,
    format: Option<&str>,
    force: bool,
    replacing: bool,
) -> Result<Conversion, StataError> {
    let used = format.unwrap_or("%12.0g");
    let texts: Vec<String> = values
        .iter()
        .map(|value| match value.as_number() {
            Some(_) => format_number(*value, used).trim().to_string(),
            None => String::new(),
        })
        .collect();
    let exact = values
        .iter()
        .zip(&texts)
        .all(|(value, text)| reversible(text, *value, old));
    if !exact && !force && format.is_none() {
        let action = if replacing { "replace" } else { "generate" };
        return Err(StataError::new(
            198,
            format!("{source} cannot be converted reversibly; no {action}"),
        ));
    }
    let column = Column::Text(texts);
    let storage = column.default_storage();
    let message = if replacing {
        format!("{source} was {old} now {storage}")
    } else {
        format!("{target} generated as {storage}")
    };
    Ok(Conversion {
        source: source.to_string(),
        target,
        column,
        storage,
        message,
    })
}
