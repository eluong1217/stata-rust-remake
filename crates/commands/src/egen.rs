use opendo_data::{sort_order, MissingCode, NumericValue, StorageType};
use opendo_eval::{evaluate, Column};
use opendo_lang::{parse_expression, Command, Context, Expr, Prefix, StataError};

use crate::select::{
    data_error, eval_error, invalid_syntax, option, plural, reject_options, resolve_names,
    selected_rows,
};
use crate::state::DataState;
use crate::{Registry, StataCommand};

pub fn register_egen(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Egen));
}

type Values = Vec<Option<f64>>;

fn type_mismatch() -> StataError {
    StataError::new(109, "type mismatch")
}

fn unknown_function(name: &str) -> StataError {
    StataError::new(133, format!("unknown egen function {name}()"))
}

fn by_keys(command: &Command) -> Result<Vec<String>, StataError> {
    let prefix = command.prefixes.iter().find_map(|prefix| match prefix {
        Prefix::By { varlist, .. } => Some(varlist.clone()),
        _ => None,
    });
    let from_option = option(command, "by").and_then(Clone::clone);
    match (prefix, from_option) {
        (Some(_), Some(_)) => Err(StataError::new(190, "option by() not allowed")),
        (Some(varlist), None) | (None, Some(varlist)) => {
            Ok(varlist.split_whitespace().map(str::to_string).collect())
        }
        (None, None) => Ok(Vec::new()),
    }
}

fn prepare_by_prefix(
    command: &Command,
    keys: &[String],
    state: &mut DataState,
) -> Result<(), StataError> {
    let Some(sorting) = command.prefixes.iter().find_map(|prefix| match prefix {
        Prefix::By { sort, .. } => Some(*sort),
        _ => None,
    }) else {
        return Ok(());
    };
    let names: Vec<&str> = keys.iter().map(String::as_str).collect();
    if sorting {
        let order = sort_order(&state.data, &names).map_err(data_error)?;
        state.data.permute_rows(&order).map_err(data_error)?;
        state.data.set_sorted_by(&names).map_err(data_error)?;
        state.changed = true;
    } else if !state.data.sorted_by().starts_with(keys) {
        return Err(StataError::new(5, "not sorted"));
    }
    Ok(())
}

fn split_call(text: &str) -> Result<(&str, &str), StataError> {
    let text = text.trim();
    let open = text.find('(').ok_or_else(invalid_syntax)?;
    let inner = text[open + 1..]
        .strip_suffix(')')
        .ok_or_else(invalid_syntax)?;
    Ok((text[..open].trim(), inner.trim()))
}

fn same_row(columns: &[Column], left: usize, right: usize) -> bool {
    columns.iter().all(|column| match column {
        Column::Numeric(values) => values[left] == values[right],
        Column::Text(values) => values[left] == values[right],
    })
}

fn key_columns(state: &DataState, keys: &[String]) -> Result<Vec<Column>, StataError> {
    keys.iter()
        .map(|key| evaluate(&Expr::Variable(key.clone()), &state.data).map_err(eval_error))
        .collect()
}

fn groups(
    state: &DataState,
    keys: &[String],
    eligible: &[bool],
) -> Result<Vec<Vec<usize>>, StataError> {
    let names: Vec<&str> = keys.iter().map(String::as_str).collect();
    let order = sort_order(&state.data, &names).map_err(data_error)?;
    let columns = key_columns(state, keys)?;
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for row in order.into_iter().filter(|&row| eligible[row]) {
        match groups.last_mut() {
            Some(group) if same_row(&columns, group[0], row) => group.push(row),
            _ => groups.push(vec![row]),
        }
    }
    Ok(groups)
}

fn numbers(state: &DataState, text: &str) -> Result<Values, StataError> {
    let expr = parse_expression(text).map_err(|error| StataError::new(198, error.to_string()))?;
    match evaluate(&expr, &state.data).map_err(eval_error)? {
        Column::Numeric(values) => Ok(values.iter().map(|value| value.as_number()).collect()),
        Column::Text(_) => Err(type_mismatch()),
    }
}

fn mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

fn standard_deviation(values: &[f64]) -> Option<f64> {
    if values.len() < 2 {
        return None;
    }
    let center = mean(values)?;
    let squares: f64 = values.iter().map(|v| (v - center) * (v - center)).sum();
    Some((squares / (values.len() - 1) as f64).sqrt())
}

fn percentile(values: &[f64], p: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let position = p / 100.0 * sorted.len() as f64;
    let whole = position.floor();
    if position == whole {
        let below = sorted[(whole as usize).saturating_sub(1)];
        let above = sorted[(whole as usize).min(sorted.len() - 1)];
        Some((below + above) / 2.0)
    } else {
        Some(sorted[whole as usize])
    }
}

fn number_option(command: &Command, name: &str, default: f64) -> Result<f64, StataError> {
    match option(command, name) {
        None => Ok(default),
        Some(argument) => argument
            .as_deref()
            .and_then(|text| text.trim().parse::<f64>().ok())
            .ok_or_else(|| StataError::new(198, format!("option {name}() invalid"))),
    }
}

fn percentile_level(function: &str, command: &Command) -> Result<f64, StataError> {
    if function == "median" {
        return Ok(50.0);
    }
    let level = number_option(command, "p", 50.0)?;
    if level > 0.0 && level < 100.0 {
        Ok(level)
    } else {
        Err(StataError::new(
            198,
            format!("p({level}) must be between 0 and 100"),
        ))
    }
}

type Summary = fn(&[f64]) -> Option<f64>;

fn summary(name: &str) -> Option<Summary> {
    match name {
        "mean" => Some(mean),
        "sum" | "total" => Some(|v| Some(v.iter().sum())),
        "count" => Some(|v| Some(v.len() as f64)),
        "max" => Some(|v| v.iter().copied().reduce(f64::max)),
        "min" => Some(|v| v.iter().copied().reduce(f64::min)),
        "sd" => Some(standard_deviation),
        _ => None,
    }
}

fn default_type(function: &str) -> StorageType {
    match function {
        "count" | "group" => StorageType::Long,
        "tag" => StorageType::Byte,
        _ => StorageType::Float,
    }
}

fn summarize(
    function: &str,
    argument: &str,
    command: &Command,
    state: &DataState,
    by: &[String],
    selected: &[bool],
) -> Result<Values, StataError> {
    let level = match function {
        "pctile" | "median" => Some(percentile_level(function, command)?),
        _ => None,
    };
    let standardize = function == "std";
    if standardize && !by.is_empty() {
        return Err(StataError::new(
            190,
            "egen ... std() may not be combined with by",
        ));
    }
    let target_mean = number_option(command, "mean", 0.0)?;
    let target_sd = number_option(command, "std", 1.0)?;
    let apply: Summary = if level.is_some() || standardize {
        mean
    } else {
        summary(function).ok_or_else(|| unknown_function(function))?
    };
    let source = numbers(state, argument)?;
    let mut result = vec![None; selected.len()];
    for group in groups(state, by, selected)? {
        let present: Vec<f64> = group.iter().filter_map(|&row| source[row]).collect();
        if standardize {
            let center = mean(&present);
            let spread = standard_deviation(&present);
            for row in group {
                result[row] = match (source[row], center, spread) {
                    (Some(x), Some(c), Some(sd)) if sd > 0.0 => {
                        Some((x - c) / sd * target_sd + target_mean)
                    }
                    _ => None,
                };
            }
            continue;
        }
        let value = match level {
            Some(p) => percentile(&present, p),
            None => apply(&present),
        };
        for row in group {
            result[row] = value;
        }
    }
    Ok(result)
}

fn complete_rows(
    state: &DataState,
    keys: &[String],
    selected: &[bool],
    include_missing: bool,
) -> Result<Vec<bool>, StataError> {
    let columns = key_columns(state, keys)?;
    Ok((0..selected.len())
        .map(|row| {
            selected[row]
                && (include_missing
                    || columns.iter().all(|column| match column {
                        Column::Numeric(values) => !values[row].is_missing(),
                        Column::Text(values) => !values[row].is_empty(),
                    }))
        })
        .collect())
}

fn group_numbers(
    state: &DataState,
    keys: &[String],
    selected: &[bool],
    include_missing: bool,
) -> Result<Values, StataError> {
    let eligible = complete_rows(state, keys, selected, include_missing)?;
    let mut result = vec![None; selected.len()];
    for (number, group) in groups(state, keys, &eligible)?.into_iter().enumerate() {
        for row in group {
            result[row] = Some((number + 1) as f64);
        }
    }
    Ok(result)
}

fn tags(
    state: &DataState,
    keys: &[String],
    by: &[String],
    selected: &[bool],
    include_missing: bool,
) -> Result<Values, StataError> {
    let all_keys: Vec<String> = by.iter().chain(keys).cloned().collect();
    let eligible = complete_rows(state, &all_keys, selected, include_missing)?;
    let mut result = vec![None; selected.len()];
    for group in groups(state, &all_keys, &eligible)? {
        let first = group.iter().copied().min();
        for row in group {
            result[row] = Some(if Some(row) == first { 1.0 } else { 0.0 });
        }
    }
    Ok(result)
}

fn across_row(
    function: &str,
    state: &DataState,
    names: &[String],
    selected: &[bool],
    missing_if_empty: bool,
) -> Result<Values, StataError> {
    let columns: Vec<Values> = names
        .iter()
        .map(|name| numbers(state, name))
        .collect::<Result<_, _>>()?;
    Ok((0..selected.len())
        .map(|row| {
            if !selected[row] {
                return None;
            }
            let present: Vec<f64> = columns.iter().filter_map(|column| column[row]).collect();
            match function {
                "rowmean" => mean(&present),
                _ if present.is_empty() && missing_if_empty => None,
                _ => Some(present.iter().sum()),
            }
        })
        .collect())
}

fn to_column(values: &Values) -> Column {
    Column::Numeric(
        values
            .iter()
            .map(|value| match value {
                Some(number) => NumericValue::from_f64(*number),
                None => NumericValue::missing(MissingCode::SYSTEM),
            })
            .collect(),
    )
}

fn compute(
    function: &str,
    argument: &str,
    command: &Command,
    state: &DataState,
    by: &[String],
    selected: &[bool],
    include_missing: bool,
) -> Result<Values, StataError> {
    let by_not_allowed = || StataError::new(190, "option by() not allowed");
    match function {
        "group" | "rowmean" | "rowtotal" if !by.is_empty() => Err(by_not_allowed()),
        "group" => {
            let names = resolve_names(argument, &state.data)?;
            group_numbers(state, &names, selected, include_missing)
        }
        "tag" => {
            let names = resolve_names(argument, &state.data)?;
            tags(state, &names, by, selected, include_missing)
        }
        "rowmean" | "rowtotal" => {
            let names = resolve_names(argument, &state.data)?;
            across_row(function, state, &names, selected, include_missing)
        }
        _ => summarize(function, argument, command, state, by, selected),
    }
}

struct Egen;

impl StataCommand<DataState> for Egen {
    fn name(&self) -> &'static str {
        "egen"
    }
    fn min_abbrev(&self) -> usize {
        2
    }
    fn syntax(&self) -> &'static str {
        "[type] newvar = fcn(arguments) [if] [in] [, by(varlist) missing]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        reject_options(command, &["by", "missing", "mean", "std", "p"])?;
        let words: Vec<&str> = command.arguments.split_whitespace().collect();
        let (declared, name) = match words.as_slice() {
            [name] => (None, *name),
            [storage, name] => (
                Some(
                    storage
                        .parse::<StorageType>()
                        .map_err(|_| invalid_syntax())?,
                ),
                *name,
            ),
            _ => return Err(invalid_syntax()),
        };
        if state.data.has_variable(name) {
            return Err(StataError::new(
                110,
                format!("variable {name} already defined"),
            ));
        }
        let text = command
            .exp
            .as_deref()
            .ok_or_else(|| StataError::new(100, "= required"))?;
        let (function, argument) = split_call(text)?;
        let by = by_keys(command)?;
        let by = resolve_names(&by.join(" "), &state.data)?;
        prepare_by_prefix(command, &by, state)?;
        let selected = selected_rows(command, &state.data)?;
        let include_missing = option(command, "missing").is_some();
        let values = compute(
            function,
            argument,
            command,
            state,
            &by,
            &selected,
            include_missing,
        )?;
        let storage = declared.unwrap_or_else(|| default_type(function));
        if storage.is_string() {
            return Err(type_mismatch());
        }
        let missing = values.iter().filter(|value| value.is_none()).count();
        let array = to_column(&values).into_array(storage).map_err(eval_error)?;
        state
            .data
            .add_variable(name, storage, array)
            .map_err(data_error)?;
        if function == "std" {
            state
                .data
                .variable_mut(name)
                .map_err(data_error)?
                .set_label(format!("Standardized values of ({argument})"));
        }
        state.changed = true;
        if missing > 0 && !context.quiet {
            let count = plural(missing, "missing value", "missing values");
            state.print(&format!("({count} generated)"));
        }
        Ok(())
    }
}
