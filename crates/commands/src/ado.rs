use opendo_data::{Dataset, NumericValue, StorageType};
use opendo_eval::{evaluate, Column};
use opendo_lang::{Command, Context, StataError};

use crate::display::format_number;
use crate::results::{evaluate_scalar, parse_bound, Value};
use crate::select::{data_error, eval_error, invalid_syntax, reject_options, selected_rows};
use crate::state::DataState;
use crate::{Registry, StataCommand};

pub fn register_ado(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Display));
    registry.register(Box::new(Levelsof));
    registry.register(Box::new(Input));
    registry.register(Box::new(SetObs));
}

struct Display;

impl StataCommand<DataState> for Display {
    fn name(&self) -> &'static str {
        "display"
    }
    fn min_abbrev(&self) -> usize {
        2
    }
    fn syntax(&self) -> &'static str {
        "[\"text\" | %fmt | exp] ..."
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        let saved_rc = state
            .results
            .scalars
            .insert("_rc".to_string(), Value::number(f64::from(context.rc)));
        let line = render(&command.raw, state);
        match saved_rc {
            Some(value) => state.results.scalars.insert("_rc".to_string(), value),
            None => state.results.scalars.remove("_rc"),
        };
        let line = line?;
        if !context.quiet {
            state.print(&line);
        }
        Ok(())
    }
}

fn render(mut rest: &str, state: &DataState) -> Result<String, StataError> {
    let mut out = String::new();
    let mut format: Option<&str> = None;
    loop {
        rest = rest.trim_start();
        if rest.is_empty() {
            return Ok(out);
        }
        if let Some(tail) = rest.strip_prefix("`\"") {
            let (text, tail) = tail.split_once("\"'").ok_or_else(invalid_syntax)?;
            out.push_str(text);
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix('"') {
            let (text, tail) = tail.split_once('"').ok_or_else(invalid_syntax)?;
            out.push_str(text);
            rest = tail;
        } else if rest.starts_with('%') {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            format = Some(&rest[..end]);
            rest = &rest[end..];
        } else {
            let end = expression_end(rest);
            out.push_str(&show(&rest[..end], format.take(), state)?);
            rest = &rest[end..];
        }
    }
}

fn expression_end(text: &str) -> usize {
    let mut depth = 0usize;
    let mut previous = ' ';
    for (index, c) in text.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            '"' | '`' if depth == 0 => return index,
            '%' if depth == 0 && previous.is_whitespace() => return index,
            _ => {}
        }
        previous = c;
    }
    text.len()
}

fn show(text: &str, format: Option<&str>, state: &DataState) -> Result<String, StataError> {
    let scratch = Dataset::with_observations(1);
    let data = if state.data.n_obs() == 0 {
        &scratch
    } else {
        &state.data
    };
    let expr = parse_bound(text.trim(), data, &state.results)?;
    match evaluate(&expr, data).map_err(eval_error)? {
        Column::Numeric(values) => {
            let value = values
                .first()
                .copied()
                .unwrap_or_else(|| NumericValue::from_f64(f64::NAN));
            Ok(match (format, value.as_number()) {
                (Some(spec), _) => format_number(value, spec),
                (None, Some(number)) if number.fract() == 0.0 && number.abs() < 1e15 => {
                    format!("{number:.0}")
                }
                (None, _) => format_number(value, "%9.0g").trim().to_string(),
            })
        }
        Column::Text(values) => Ok(values.into_iter().next().unwrap_or_default()),
    }
}

struct Levelsof;

impl StataCommand<DataState> for Levelsof {
    fn name(&self) -> &'static str {
        "levelsof"
    }
    fn min_abbrev(&self) -> usize {
        8
    }
    fn syntax(&self) -> &'static str {
        "varname [if] [in] [, local(macname) clean missing]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        reject_options(command, &["local", "clean", "missing"])?;
        let option = |name: &str| command.options.iter().find(|o| o.name == name);
        let names = crate::select::resolve_names(&command.arguments, &state.data)?;
        let [name] = names.as_slice() else {
            return Err(invalid_syntax());
        };
        let selected = selected_rows(command, &state.data)?;
        let expr = opendo_lang::Expr::Variable(name.clone());
        let column = evaluate(&expr, &state.data).map_err(eval_error)?;
        let levels = match column {
            Column::Numeric(values) => {
                numeric_levels(&values, &selected, option("missing").is_some())
            }
            Column::Text(values) => text_levels(values, &selected, option("clean").is_some()),
        };
        let levels = levels.join(" ");
        if !context.quiet {
            state.print(&levels);
        }
        state.results.r.clear();
        state
            .results
            .r
            .macros
            .push(("levels".to_string(), levels.clone()));
        if let Some(local) = option("local").and_then(|o| o.argument.clone()) {
            state.new_locals.push((local.trim().to_string(), levels));
        }
        Ok(())
    }
}

fn numeric_levels(values: &[NumericValue], selected: &[bool], missing: bool) -> Vec<String> {
    let mut chosen: Vec<NumericValue> = values
        .iter()
        .zip(selected)
        .filter(|(value, &row)| row && (missing || !value.is_missing()))
        .map(|(value, _)| *value)
        .collect();
    chosen.sort();
    chosen.dedup();
    chosen
        .into_iter()
        .map(|value| Value::Number(value).display())
        .collect()
}

fn text_levels(values: Vec<String>, selected: &[bool], clean: bool) -> Vec<String> {
    let mut chosen: Vec<String> = values
        .into_iter()
        .zip(selected)
        .filter(|(value, &row)| row && !value.is_empty())
        .map(|(value, _)| value)
        .collect();
    chosen.sort();
    chosen.dedup();
    if clean {
        return chosen;
    }
    chosen
        .into_iter()
        .map(|value| format!("`\"{value}\"'"))
        .collect()
}

struct Input;

impl StataCommand<DataState> for Input {
    fn name(&self) -> &'static str {
        "input"
    }
    fn min_abbrev(&self) -> usize {
        5
    }
    fn syntax(&self) -> &'static str {
        "[type] newvar [[type] newvar ...] <rows> end"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        if state.data.n_vars() > 0 {
            return Err(StataError::new(
                198,
                "input into existing data not implemented",
            ));
        }
        let mut lines = command.raw.lines();
        let variables = declared_variables(lines.next().unwrap_or(""))?;
        let mut columns: Vec<Column> = variables
            .iter()
            .map(|(_, storage)| {
                if storage.is_string() {
                    Column::Text(Vec::new())
                } else {
                    Column::Numeric(Vec::new())
                }
            })
            .collect();
        for line in lines {
            let tokens = input_tokens(line)?;
            if tokens.len() != variables.len() {
                return Err(invalid_syntax());
            }
            for (column, token) in columns.iter_mut().zip(tokens) {
                match column {
                    Column::Numeric(values) => values.push(input_number(&token, state)?),
                    Column::Text(values) => values.push(token),
                }
            }
        }
        let mut data = Dataset::new();
        for ((name, storage), column) in variables.into_iter().zip(columns) {
            let array = column.into_array(storage).map_err(eval_error)?;
            data.add_variable(&name, storage, array)
                .map_err(data_error)?;
        }
        state.data = data;
        state.changed = true;
        Ok(())
    }
}

fn declared_variables(header: &str) -> Result<Vec<(String, StorageType)>, StataError> {
    let mut storage = StorageType::Float;
    let mut variables = Vec::new();
    for word in header.split_whitespace() {
        match word.parse::<StorageType>() {
            Ok(declared) => storage = declared,
            Err(_) => {
                variables.push((word.to_string(), storage));
                storage = StorageType::Float;
            }
        }
    }
    if variables.is_empty() {
        return Err(invalid_syntax());
    }
    Ok(variables)
}

fn input_number(token: &str, state: &DataState) -> Result<NumericValue, StataError> {
    match evaluate_scalar(token, &state.results)? {
        Value::Number(value) => Ok(value),
        Value::Text(_) => Err(StataError::new(109, "type mismatch")),
    }
}

fn input_tokens(line: &str) -> Result<Vec<String>, StataError> {
    let mut tokens = Vec::new();
    let mut rest = line.trim_start();
    while !rest.is_empty() {
        let (token, tail) = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"').ok_or_else(invalid_syntax)?,
            None => rest.split_once(char::is_whitespace).unwrap_or((rest, "")),
        };
        tokens.push(token.to_string());
        rest = tail.trim_start();
    }
    Ok(tokens)
}

fn is_permanently(text: &str) -> bool {
    let word = text.trim();
    word.len() >= 4 && "permanently".starts_with(word)
}

fn set_option(option: &str, values: &[&str], state: &mut DataState) -> Result<(), StataError> {
    let value = match (option, values) {
        ("more" | "varabbrev" | "trace" | "rmsg", [word @ ("on" | "off")]) => word.to_string(),
        ("more" | "varabbrev" | "trace" | "rmsg", [_]) => {
            return Err(StataError::new(
                198,
                format!("set {option} requires on or off"),
            ))
        }
        ("seed", [word]) => valid_seed(word)?,
        ("level", [word]) => valid_level(word)?,
        ("linesize" | "matsize" | "maxvar", [word]) => valid_count(option, word)?,
        ("memory", [word]) => valid_memory(word)?,
        ("type", [word @ ("float" | "double")]) => word.to_string(),
        ("logtype", [word @ ("text" | "smcl")]) => word.to_string(),
        ("emptycells", [word @ ("keep" | "drop")]) => word.to_string(),
        ("type" | "logtype" | "emptycells", [_]) => return Err(invalid_value(option)),
        ("scheme", [word]) => word.to_string(),
        ("cformat" | "pformat" | "sformat", []) => String::new(),
        ("cformat" | "pformat" | "sformat", [word]) if word.starts_with('%') => word.to_string(),
        (
            "more" | "varabbrev" | "trace" | "rmsg" | "seed" | "level" | "linesize" | "matsize"
            | "maxvar" | "memory" | "type" | "logtype" | "emptycells" | "scheme" | "cformat"
            | "pformat" | "sformat",
            _,
        ) => return Err(invalid_syntax()),
        _ => {
            return Err(StataError::new(
                198,
                format!("set {option} not implemented"),
            ))
        }
    };
    state.settings.insert(option.to_string(), value);
    Ok(())
}

fn invalid_value(option: &str) -> StataError {
    StataError::new(198, format!("invalid set {option} value"))
}

fn valid_seed(word: &str) -> Result<String, StataError> {
    word.parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .map(|_| word.to_string())
        .ok_or_else(|| invalid_value("seed"))
}

fn valid_level(word: &str) -> Result<String, StataError> {
    word.parse::<f64>()
        .ok()
        .filter(|n| (10.0..=99.99).contains(n))
        .map(|_| word.to_string())
        .ok_or_else(|| StataError::new(198, "level must be between 10 and 99.99"))
}

fn valid_count(option: &str, word: &str) -> Result<String, StataError> {
    word.parse::<u32>()
        .map(|_| word.to_string())
        .map_err(|_| invalid_value(option))
}

fn valid_memory(word: &str) -> Result<String, StataError> {
    let digits = word.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let unit = word[digits.len()..].to_ascii_lowercase();
    let unit_ok = matches!(unit.as_str(), "" | "b" | "k" | "m" | "g");
    if unit_ok && digits.parse::<f64>().is_ok_and(|n| n >= 0.0) {
        Ok(word.to_string())
    } else {
        Err(invalid_value("memory"))
    }
}

struct SetObs;

impl StataCommand<DataState> for SetObs {
    fn name(&self) -> &'static str {
        "set"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "obs #"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        let raw = match command.raw.split_once(',') {
            Some((head, tail)) if is_permanently(tail) => head,
            Some(_) => return Err(invalid_syntax()),
            None => command.raw.as_str(),
        };
        let words: Vec<&str> = raw.split_whitespace().collect();
        let Some((&option, values)) = words.split_first() else {
            return Err(invalid_syntax());
        };
        if option != "obs" {
            return set_option(option, values, state);
        }
        let [count] = values else {
            return Err(invalid_syntax());
        };
        let target = match input_number(count, state)?.as_number() {
            Some(n) if n >= 0.0 && n.fract() == 0.0 => n as usize,
            _ => return Err(StataError::new(198, "invalid number of observations")),
        };
        if target < state.data.n_obs() {
            return Err(StataError::new(
                198,
                "may not decrease number of observations",
            ));
        }
        let previous = state.data.n_obs();
        state.data.extend_observations(target).map_err(data_error)?;
        state.changed = true;
        if !context.quiet {
            state.print(&format!("obs was {previous}, now {target}"));
        }
        Ok(())
    }
}
