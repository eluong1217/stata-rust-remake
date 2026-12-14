use std::collections::BTreeMap;

use opendo_data::{Dataset, MissingCode, NumericValue, StorageType};
use opendo_eval::evaluate;
use opendo_eval::Column;
use opendo_lang::{parse_expression, Command, Context, StataError, WeightKind};

use crate::select::{
    data_error, eval_error, has_arguments, invalid_syntax, plural, resolve_names, selected_rows,
    varlist_required,
};
use crate::state::DataState;
use crate::support::{
    add_column, already_defined, check_options, column, find_option, group_rows, is_missing_at,
    no_observations, option_text, required_option, take,
};
use crate::{Registry, StataCommand};

pub fn register_aggregation(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Collapse));
    registry.register(Box::new(Contract));
    registry.register(Box::new(Duplicates));
}

#[derive(Clone, Copy, PartialEq)]
enum Stat {
    Mean,
    Sum,
    RawSum,
    Count,
    Min,
    Max,
    Sd,
    Semean,
    Percentile(usize),
    Iqr,
    First,
    Last,
    FirstNonMissing,
    LastNonMissing,
}

impl Stat {
    fn parse(text: &str) -> Result<Stat, StataError> {
        let stat = match text {
            "mean" => Stat::Mean,
            "sum" => Stat::Sum,
            "rawsum" => Stat::RawSum,
            "count" => Stat::Count,
            "min" => Stat::Min,
            "max" => Stat::Max,
            "sd" => Stat::Sd,
            "semean" => Stat::Semean,
            "median" => Stat::Percentile(50),
            "iqr" => Stat::Iqr,
            "first" => Stat::First,
            "last" => Stat::Last,
            "firstnm" => Stat::FirstNonMissing,
            "lastnm" => Stat::LastNonMissing,
            other => match other
                .strip_prefix('p')
                .and_then(|p| p.parse::<usize>().ok())
            {
                Some(percent) if (1..=99).contains(&percent) => Stat::Percentile(percent),
                _ => return Err(StataError::new(198, format!("({text}) invalid statistic"))),
            },
        };
        Ok(stat)
    }

    fn keeps_source_type(self) -> bool {
        matches!(
            self,
            Stat::Min
                | Stat::Max
                | Stat::First
                | Stat::Last
                | Stat::FirstNonMissing
                | Stat::LastNonMissing
        )
    }

    fn result_storage(self, source: StorageType) -> StorageType {
        match self {
            Stat::Count => StorageType::Long,
            Stat::Sum | Stat::RawSum => StorageType::Double,
            _ if self.keeps_source_type() => source,
            _ if source == StorageType::Double => StorageType::Double,
            _ => StorageType::Float,
        }
    }
}

struct Item {
    stat: Stat,
    target: String,
    source: String,
}

fn parse_items(text: &str, data: &Dataset) -> Result<Vec<Item>, StataError> {
    let normalized = text.replace('=', " = ");
    let tokens: Vec<&str> = normalized.split_whitespace().collect();
    let mut stat = Stat::Mean;
    let mut items: Vec<Item> = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        let token = tokens[index];
        if let Some(inner) = token.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
            stat = Stat::parse(inner)?;
            index += 1;
        } else if tokens.get(index + 1) == Some(&"=") {
            let source = tokens.get(index + 2).ok_or_else(invalid_syntax)?;
            let mut names = resolve_names(source, data)?;
            match (names.pop(), names.is_empty()) {
                (Some(source), true) => items.push(Item {
                    stat,
                    target: token.to_string(),
                    source,
                }),
                _ => return Err(invalid_syntax()),
            }
            index += 3;
        } else {
            for name in resolve_names(token, data)? {
                items.push(Item {
                    stat,
                    target: name.clone(),
                    source: name,
                });
            }
            index += 1;
        }
    }
    if items.is_empty() {
        return Err(varlist_required());
    }
    for (position, item) in items.iter().enumerate() {
        if items[..position].iter().any(|e| e.target == item.target) {
            return Err(already_defined(&item.target));
        }
    }
    Ok(items)
}

fn system_missing() -> NumericValue {
    NumericValue::missing(MissingCode::SYSTEM)
}

fn percentile(pairs: &[(f64, f64)], percent: usize) -> Option<f64> {
    let mut sorted = pairs.to_vec();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: f64 = sorted.iter().map(|p| p.1).sum();
    let target = total * percent as f64 / 100.0;
    let mut cumulative = 0.0;
    for (index, &(value, weight)) in sorted.iter().enumerate() {
        cumulative += weight;
        if cumulative == target {
            return Some((value + sorted.get(index + 1)?.0) / 2.0);
        }
        if cumulative > target {
            return Some(value);
        }
    }
    None
}

struct Moments {
    weight: f64,
    effective: f64,
    weighted_sum: f64,
}

impl Moments {
    fn new(pairs: &[(f64, f64)], kind: Option<WeightKind>) -> Moments {
        let weight: f64 = pairs.iter().map(|p| p.1).sum();
        let effective = match kind {
            Some(WeightKind::Analytic) => pairs.len() as f64,
            _ => weight,
        };
        Moments {
            weight,
            effective,
            weighted_sum: pairs.iter().map(|(x, w)| x * w).sum(),
        }
    }

    fn mean(&self) -> Option<f64> {
        (self.weight != 0.0).then(|| self.weighted_sum / self.weight)
    }

    fn sum(&self) -> f64 {
        if self.effective == self.weight {
            self.weighted_sum
        } else {
            self.weighted_sum * self.effective / self.weight
        }
    }

    fn standard_deviation(&self, pairs: &[(f64, f64)]) -> Option<f64> {
        let mean = self.mean()?;
        if self.effective <= 1.0 {
            return None;
        }
        let squares: f64 = pairs.iter().map(|(x, w)| w * (x - mean).powi(2)).sum();
        let scale = self.effective / self.weight;
        Some((squares * scale / (self.effective - 1.0)).sqrt())
    }
}

fn numeric_stat(
    stat: Stat,
    values: &[NumericValue],
    weights: &[f64],
    kind: Option<WeightKind>,
) -> NumericValue {
    let pairs: Vec<(f64, f64)> = values
        .iter()
        .zip(weights)
        .filter_map(|(v, &w)| v.as_number().map(|x| (x, w)))
        .collect();
    let present: Vec<f64> = pairs.iter().map(|p| p.0).collect();
    let moments = Moments::new(&pairs, kind);
    let number = |value: Option<f64>| value.map_or_else(system_missing, NumericValue::from_f64);
    match stat {
        Stat::Count => NumericValue::from_f64(moments.effective),
        Stat::Sum => NumericValue::from_f64(moments.sum()),
        Stat::RawSum => NumericValue::from_f64(present.iter().sum()),
        Stat::Mean => number(moments.mean()),
        Stat::Min => number(present.iter().copied().reduce(f64::min)),
        Stat::Max => number(present.iter().copied().reduce(f64::max)),
        Stat::Sd => number(moments.standard_deviation(&pairs)),
        Stat::Semean => number(
            moments
                .standard_deviation(&pairs)
                .map(|sd| sd / moments.effective.sqrt()),
        ),
        Stat::Percentile(percent) => number(percentile(&pairs, percent)),
        Stat::Iqr => number(
            percentile(&pairs, 75)
                .zip(percentile(&pairs, 25))
                .map(|(high, low)| high - low),
        ),
        Stat::First => values.first().copied().unwrap_or_else(system_missing),
        Stat::Last => values.last().copied().unwrap_or_else(system_missing),
        Stat::FirstNonMissing => values
            .iter()
            .find(|v| !v.is_missing())
            .copied()
            .unwrap_or_else(system_missing),
        Stat::LastNonMissing => values
            .iter()
            .rev()
            .find(|v| !v.is_missing())
            .copied()
            .unwrap_or_else(system_missing),
    }
}

fn text_stat(stat: Stat, values: &[String]) -> Result<String, StataError> {
    let found = match stat {
        Stat::First => values.first(),
        Stat::Last => values.last(),
        Stat::FirstNonMissing => values.iter().find(|v| !v.is_empty()),
        Stat::LastNonMissing => values.iter().rev().find(|v| !v.is_empty()),
        _ => return Err(StataError::new(109, "type mismatch")),
    };
    Ok(found.cloned().unwrap_or_default())
}

fn aggregate(
    stat: Stat,
    source: &Column,
    groups: &[Vec<usize>],
    weighting: &Weighting,
) -> Result<Column, StataError> {
    match source {
        Column::Numeric(_) => Ok(Column::Numeric(
            groups
                .iter()
                .map(|group| match take(source, group) {
                    Column::Numeric(values) => {
                        let weights: Vec<f64> =
                            group.iter().map(|&row| weighting.values[row]).collect();
                        numeric_stat(stat, &values, &weights, weighting.kind)
                    }
                    Column::Text(_) => system_missing(),
                })
                .collect(),
        )),
        Column::Text(_) => Ok(Column::Text(
            groups
                .iter()
                .map(|group| match take(source, group) {
                    Column::Text(values) => text_stat(stat, &values),
                    Column::Numeric(_) => Ok(String::new()),
                })
                .collect::<Result<Vec<_>, _>>()?,
        )),
    }
}

fn copy_labels(
    from: &Dataset,
    to: &mut Dataset,
    source: &str,
    target: &str,
    with_value_label: bool,
) -> Result<(), StataError> {
    let origin = from.variable(source).map_err(data_error)?;
    let label = origin.label().to_string();
    let format = origin.format().to_string();
    let value_label = origin.value_label().map(str::to_string);
    let same_kind = to.is_numeric(target).map_err(data_error)? == origin.is_numeric();
    let variable = to.variable_mut(target).map_err(data_error)?;
    variable.set_label(label);
    if same_kind {
        variable.set_format(format);
    }
    if let (true, Some(name)) = (with_value_label, value_label) {
        variable.set_value_label(Some(name.clone()));
        if let Some(entries) = from.value_labels().get(&name) {
            to.set_value_label_table(name, entries.clone());
        }
    }
    Ok(())
}

fn add_key_columns(
    from: &Dataset,
    to: &mut Dataset,
    names: &[String],
    firsts: &[usize],
) -> Result<(), StataError> {
    for name in names {
        let source = column(from, name)?;
        let storage = from.storage_type(name).map_err(data_error)?;
        add_column(to, name, storage, take(&source, firsts))?;
        copy_labels(from, to, name, name, true)?;
    }
    Ok(())
}

fn blank_missing_rows(selected: &mut [bool], values: &Column) {
    for (row, chosen) in selected.iter_mut().enumerate() {
        *chosen = *chosen && !is_missing_at(values, row);
    }
}

struct Weighting {
    kind: Option<WeightKind>,
    values: Vec<f64>,
}

fn weight_word(kind: WeightKind) -> &'static str {
    match kind {
        WeightKind::Frequency => "fweights",
        WeightKind::Probability => "pweights",
        WeightKind::Importance => "iweights",
        WeightKind::Analytic | WeightKind::Unspecified => "aweights",
    }
}

fn check_weight_value(kind: WeightKind, value: f64) -> Result<(), StataError> {
    if value < 0.0 && kind != WeightKind::Importance {
        return Err(StataError::new(402, "negative weights encountered"));
    }
    if kind == WeightKind::Frequency && value.fract() != 0.0 {
        return Err(StataError::new(
            401,
            "may not use noninteger frequency weights",
        ));
    }
    Ok(())
}

fn check_weighted_stats(kind: WeightKind, items: &[Item]) -> Result<(), StataError> {
    let excluded = |stat: Stat| match kind {
        WeightKind::Probability => matches!(stat, Stat::Sd | Stat::Semean),
        WeightKind::Importance => stat == Stat::Semean,
        _ => false,
    };
    match items.iter().find(|item| excluded(item.stat)) {
        Some(item) => Err(StataError::new(
            135,
            format!(
                "{} not allowed with {}",
                if item.stat == Stat::Sd {
                    "sd"
                } else {
                    "semean"
                },
                weight_word(kind)
            ),
        )),
        None => Ok(()),
    }
}

fn collapse_weighting(
    command: &Command,
    data: &Dataset,
    items: &[Item],
    selected: &mut [bool],
) -> Result<Weighting, StataError> {
    let Some(weight) = &command.weight else {
        return Ok(Weighting {
            kind: None,
            values: vec![1.0; data.n_obs()],
        });
    };
    let kind = match weight.kind {
        WeightKind::Unspecified => WeightKind::Analytic,
        other => other,
    };
    check_weighted_stats(kind, items)?;
    let expr =
        parse_expression(&weight.exp).map_err(|error| StataError::new(198, error.to_string()))?;
    let Column::Numeric(numbers) = evaluate(&expr, data).map_err(eval_error)? else {
        return Err(StataError::new(109, "type mismatch"));
    };
    let mut values = Vec::with_capacity(numbers.len());
    for (chosen, number) in selected.iter_mut().zip(&numbers) {
        let value = number.as_number();
        *chosen = *chosen && value.is_some();
        if *chosen {
            check_weight_value(kind, value.unwrap_or_default())?;
        }
        values.push(value.unwrap_or_default());
    }
    Ok(Weighting {
        kind: Some(kind),
        values,
    })
}

struct Collapse;

impl StataCommand<DataState> for Collapse {
    fn name(&self) -> &'static str {
        "collapse"
    }
    fn min_abbrev(&self) -> usize {
        4
    }
    fn syntax(&self) -> &'static str {
        "clist [if] [in] [weight] [, by(varlist) cw fast]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        check_options(command, &[("by", 2), ("cw", 2), ("fast", 4)])?;
        let spec = match &command.exp {
            Some(exp) => format!("{} = {exp}", command.arguments),
            None => command.arguments.clone(),
        };
        let items = parse_items(&spec, &state.data)?;
        let by = match option_text(command, "by", 2) {
            Some(text) => resolve_names(&text, &state.data)?,
            None => Vec::new(),
        };
        let mut selected = selected_rows(command, &state.data)?;
        if find_option(command, "cw", 2).is_some() {
            for item in &items {
                blank_missing_rows(&mut selected, &column(&state.data, &item.source)?);
            }
        }
        let weighting = collapse_weighting(command, &state.data, &items, &mut selected)?;
        let unspecified = command
            .weight
            .as_ref()
            .is_some_and(|weight| weight.kind == WeightKind::Unspecified);
        if unspecified && !context.quiet {
            state.print("(analytic weights assumed)");
        }
        let groups = group_rows(&state.data, &by, &selected)?;
        if groups.is_empty() {
            return Err(no_observations());
        }
        let firsts: Vec<usize> = groups.iter().map(|group| group[0]).collect();
        let mut result = Dataset::new();
        add_key_columns(&state.data, &mut result, &by, &firsts)?;
        for item in &items {
            let source = column(&state.data, &item.source)?;
            let source_storage = state.data.storage_type(&item.source).map_err(data_error)?;
            let combined = aggregate(item.stat, &source, &groups, &weighting)?;
            let storage = item.stat.result_storage(source_storage);
            add_column(&mut result, &item.target, storage, combined)?;
            if item.stat != Stat::Count {
                copy_labels(&state.data, &mut result, &item.source, &item.target, false)?;
            }
        }
        let keys: Vec<&str> = by.iter().map(String::as_str).collect();
        result.set_sorted_by(&keys).map_err(data_error)?;
        state.data = result;
        state.changed = true;
        Ok(())
    }
}

struct Contract;

impl StataCommand<DataState> for Contract {
    fn name(&self) -> &'static str {
        "contract"
    }
    fn min_abbrev(&self) -> usize {
        4
    }
    fn syntax(&self) -> &'static str {
        "varlist [if] [in] [, freq(newvar) cfreq(newvar) percent(newvar) cpercent(newvar) format(%fmt) nomiss]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        check_options(
            command,
            &[
                ("freq", 1),
                ("cfreq", 2),
                ("percent", 3),
                ("cpercent", 2),
                ("format", 1),
                ("nomiss", 3),
            ],
        )?;
        if !has_arguments(command) {
            return Err(varlist_required());
        }
        let names = resolve_names(&command.arguments, &state.data)?;
        let mut selected = selected_rows(command, &state.data)?;
        if find_option(command, "nomiss", 3).is_some() {
            for name in &names {
                blank_missing_rows(&mut selected, &column(&state.data, name)?);
            }
        }
        let groups = group_rows(&state.data, &names, &selected)?;
        if groups.is_empty() {
            return Err(no_observations());
        }
        let firsts: Vec<usize> = groups.iter().map(|group| group[0]).collect();
        let mut result = Dataset::new();
        add_key_columns(&state.data, &mut result, &names, &firsts)?;
        let counts: Vec<f64> = groups.iter().map(|group| group.len() as f64).collect();
        let total: f64 = counts.iter().sum();
        let cumulative: Vec<f64> = counts
            .iter()
            .scan(0.0, |running, count| {
                *running += count;
                Some(*running)
            })
            .collect();
        let percent = |values: &[f64]| -> Vec<f64> {
            values.iter().map(|value| 100.0 * value / total).collect()
        };
        let frequency = option_text(command, "freq", 1)
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "_freq".to_string());
        let format = option_text(command, "format", 1).filter(|text| !text.is_empty());
        let outputs = [
            (Some(frequency), counts.clone(), StorageType::Long, false),
            (
                option_text(command, "cfreq", 2),
                cumulative.clone(),
                StorageType::Long,
                false,
            ),
            (
                option_text(command, "percent", 3),
                percent(&counts),
                StorageType::Float,
                true,
            ),
            (
                option_text(command, "cpercent", 2),
                percent(&cumulative),
                StorageType::Float,
                true,
            ),
        ];
        for (name, values, storage, is_percent) in outputs {
            let Some(name) = name.filter(|name| !name.is_empty()) else {
                continue;
            };
            let column = Column::Numeric(values.into_iter().map(NumericValue::from_f64).collect());
            add_column(&mut result, &name, storage, column)?;
            if is_percent {
                let variable = result.variable_mut(&name).map_err(data_error)?;
                variable.set_format(format.clone().unwrap_or_else(|| "%8.2f".to_string()));
            }
        }
        let keys: Vec<&str> = names.iter().map(String::as_str).collect();
        result.set_sorted_by(&keys).map_err(data_error)?;
        state.data = result;
        state.changed = true;
        Ok(())
    }
}

struct Duplicates;

enum Action {
    Report,
    Tag,
    Drop,
}

fn action(word: &str) -> Result<Action, StataError> {
    let is = |full: &str| !word.is_empty() && full.starts_with(word);
    if is("report") {
        Ok(Action::Report)
    } else if is("tag") {
        Ok(Action::Tag)
    } else if is("drop") {
        Ok(Action::Drop)
    } else if is("list") || is("examples") {
        Err(StataError::new(
            199,
            format!("duplicates {word} not implemented"),
        ))
    } else {
        Err(invalid_syntax())
    }
}

impl StataCommand<DataState> for Duplicates {
    fn name(&self) -> &'static str {
        "duplicates"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "report|tag|drop [varlist] [if] [in] [, generate(newvar) force]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        let (word, rest) = command
            .arguments
            .trim()
            .split_once(char::is_whitespace)
            .unwrap_or((command.arguments.trim(), ""));
        let action = action(word)?;
        let all = rest.trim().is_empty();
        let names = if all {
            state.data.variable_names().map(str::to_string).collect()
        } else {
            resolve_names(rest, &state.data)?
        };
        let header = if all {
            "Duplicates in terms of all variables".to_string()
        } else {
            format!("Duplicates in terms of {}", names.join(" "))
        };
        let selected = selected_rows(command, &state.data)?;
        let groups = group_rows(&state.data, &names, &selected)?;
        match action {
            Action::Report => {
                check_options(command, &[])?;
                if !context.quiet {
                    print_report(state, &header, &groups);
                }
                Ok(())
            }
            Action::Tag => {
                check_options(command, &[("generate", 3)])?;
                tag(command, state, &groups, &selected)
            }
            Action::Drop => {
                check_options(command, &[("force", 5)])?;
                if !all && find_option(command, "force", 5).is_none() {
                    return Err(StataError::new(198, "force option required"));
                }
                drop_duplicates(state, &header, &groups, context)
            }
        }
    }
}

fn print_report(state: &mut DataState, header: &str, groups: &[Vec<usize>]) {
    let mut by_copies: BTreeMap<usize, usize> = BTreeMap::new();
    for group in groups {
        *by_copies.entry(group.len()).or_insert(0) += 1;
    }
    let rule = "-".repeat(38);
    state.print(header);
    state.print("");
    state.print(&rule);
    state.print("   Copies | Observations       Surplus");
    state.print("----------+---------------------------");
    for (copies, count) in by_copies {
        let observations = copies * count;
        let surplus = observations - count;
        state.print(&format!("{copies:>9} | {observations:>12} {surplus:>13}"));
    }
    state.print(&rule);
}

fn tag(
    command: &Command,
    state: &mut DataState,
    groups: &[Vec<usize>],
    selected: &[bool],
) -> Result<(), StataError> {
    let name = required_option(command, "generate", 3)?;
    if state.data.has_variable(&name) {
        return Err(already_defined(&name));
    }
    let mut values = vec![system_missing(); selected.len()];
    for group in groups {
        for &row in group {
            values[row] = NumericValue::from_f64((group.len() - 1) as f64);
        }
    }
    add_column(
        &mut state.data,
        &name,
        StorageType::Long,
        Column::Numeric(values),
    )?;
    state.changed = true;
    Ok(())
}

fn drop_duplicates(
    state: &mut DataState,
    header: &str,
    groups: &[Vec<usize>],
    context: Context,
) -> Result<(), StataError> {
    let mut keep = vec![true; state.data.n_obs()];
    for group in groups {
        for &row in group.iter().skip(1) {
            keep[row] = false;
        }
    }
    let deleted = keep.iter().filter(|&&kept| !kept).count();
    state.data.retain_rows(&keep).map_err(data_error)?;
    state.changed = true;
    if !context.quiet {
        state.print(header);
        state.print("");
        let count = plural(deleted, "observation", "observations");
        state.print(&format!("({count} deleted)"));
    }
    Ok(())
}
