use std::collections::BTreeMap;
use std::str::FromStr;

use opendo_data::{MissingCode, NumericValue};
use opendo_eval::{evaluate, Column};
use opendo_lang::{Command, Context, Expr, StataError};

use crate::select::{
    data_error, eval_error, invalid_syntax, plural, resolve_names, selected_rows, varlist_required,
};
use crate::state::DataState;
use crate::support::{check_options, find_option, option_text};
use crate::{Registry, StataCommand};

pub fn register_recode(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Recode));
}

enum Matcher {
    Value(NumericValue),
    Range(f64, f64),
    Missing,
    Nonmissing,
    Else,
}

impl Matcher {
    fn matches(&self, value: NumericValue) -> bool {
        match self {
            Matcher::Value(target) => value == *target,
            Matcher::Range(low, high) => value
                .as_number()
                .is_some_and(|number| (*low..=*high).contains(&number)),
            Matcher::Missing => value.is_missing(),
            Matcher::Nonmissing => !value.is_missing(),
            Matcher::Else => true,
        }
    }
}

struct Rule {
    matchers: Vec<Matcher>,
    target: NumericValue,
    label: Option<String>,
}

impl Rule {
    fn matches(&self, value: NumericValue) -> bool {
        self.matchers.iter().any(|matcher| matcher.matches(value))
    }

    fn overlaps(&self, value: NumericValue) -> bool {
        self.matchers
            .iter()
            .any(|matcher| !matches!(matcher, Matcher::Else) && matcher.matches(value))
    }
}

fn number(text: &str) -> Result<NumericValue, StataError> {
    if text.starts_with('.') {
        let code = MissingCode::from_str(text).map_err(|_| invalid_syntax())?;
        return Ok(NumericValue::missing(code));
    }
    let value: f64 = text.parse().map_err(|_| invalid_syntax())?;
    Ok(NumericValue::from_f64(value))
}

fn bound(text: &str) -> Result<f64, StataError> {
    match text {
        "min" => Ok(f64::NEG_INFINITY),
        "max" => Ok(f64::INFINITY),
        _ => text.parse().map_err(|_| invalid_syntax()),
    }
}

fn matcher(token: &str) -> Result<Matcher, StataError> {
    match token {
        "else" | "*" => Ok(Matcher::Else),
        "missing" => Ok(Matcher::Missing),
        "nonmissing" => Ok(Matcher::Nonmissing),
        _ => match token.split_once('/') {
            Some((low, high)) => Ok(Matcher::Range(bound(low)?, bound(high)?)),
            None => Ok(Matcher::Value(number(token)?)),
        },
    }
}

fn parse_rule(body: &str) -> Result<Rule, StataError> {
    let (left, right) = body.split_once('=').ok_or_else(invalid_syntax)?;
    let matchers = left
        .split_whitespace()
        .map(matcher)
        .collect::<Result<Vec<_>, _>>()?;
    if matchers.is_empty() {
        return Err(invalid_syntax());
    }
    let right = right.trim();
    let (target, label) = match right.split_once(char::is_whitespace) {
        Some((target, rest)) => {
            let label = rest
                .trim()
                .strip_prefix('"')
                .and_then(|text| text.strip_suffix('"'))
                .ok_or_else(invalid_syntax)?;
            (target, Some(label.to_string()))
        }
        None => (right, None),
    };
    Ok(Rule {
        matchers,
        target: number(target)?,
        label,
    })
}

fn is_keyword(token: &str) -> bool {
    matches!(token, "else" | "*" | "missing" | "nonmissing")
}

fn check_keyword_order(body: &str, after_keyword: bool) -> Result<bool, StataError> {
    let left = body.split('=').next().unwrap_or("");
    let mut tokens = left.split_whitespace();
    let keyword = tokens.clone().any(is_keyword);
    match tokens.find(|token| after_keyword && !is_keyword(token)) {
        Some(token) => Err(StataError::new(198, format!("unknown keyword {token}"))),
        None => Ok(after_keyword || keyword),
    }
}

fn split_rules(text: &str) -> Result<(&str, Vec<Rule>), StataError> {
    let start = text.find('(').ok_or_else(invalid_syntax)?;
    let mut rules = Vec::new();
    let mut open = None;
    let mut quoted = false;
    let mut after_keyword = false;
    for (index, c) in text.char_indices().skip_while(|(index, _)| *index < start) {
        match (c, open) {
            ('"', Some(_)) => quoted = !quoted,
            ('(', None) => open = Some(index + 1),
            (')', Some(begin)) if !quoted => {
                after_keyword = check_keyword_order(&text[begin..index], after_keyword)?;
                rules.push(parse_rule(&text[begin..index])?);
                open = None;
            }
            (c, None) if !c.is_whitespace() => return Err(invalid_syntax()),
            _ => {}
        }
    }
    if open.is_some() {
        return Err(invalid_syntax());
    }
    let uses =
        |wanted: fn(&Matcher) -> bool| rules.iter().any(|rule| rule.matchers.iter().any(wanted));
    if uses(|m| matches!(m, Matcher::Else))
        && uses(|m| matches!(m, Matcher::Missing | Matcher::Nonmissing))
    {
        return Err(StataError::new(
            198,
            "keywords else/* and missing/nonmissing may not be combined",
        ));
    }
    Ok((&text[..start], rules))
}

fn numeric_column(name: &str, state: &DataState) -> Result<Vec<NumericValue>, StataError> {
    match evaluate(&Expr::Variable(name.to_string()), &state.data).map_err(eval_error)? {
        Column::Numeric(values) => Ok(values),
        Column::Text(_) => Err(StataError::new(109, "type mismatch")),
    }
}

fn recode_values(
    old: &[NumericValue],
    rules: &[Rule],
    selected: &[bool],
    copyrest: bool,
    test: bool,
) -> Result<Vec<NumericValue>, StataError> {
    let unmatched = NumericValue::missing(MissingCode::SYSTEM);
    old.iter()
        .zip(selected)
        .map(|(&value, &chosen)| {
            let rest = if copyrest { value } else { unmatched };
            if !chosen {
                return Ok(rest);
            }
            if test && rules.iter().filter(|rule| rule.overlaps(value)).count() > 1 {
                return Err(StataError::new(198, "rules overlap"));
            }
            Ok(rules
                .iter()
                .find(|rule| rule.matches(value))
                .map_or(rest, |rule| rule.target))
        })
        .collect()
}

fn value_label_entries(rules: &[Rule]) -> BTreeMap<i32, String> {
    rules
        .iter()
        .filter_map(|rule| {
            let number = rule.target.as_number()?;
            let key = number as i32;
            let label = rule.label.clone()?;
            (f64::from(key) == number).then_some((key, label))
        })
        .collect()
}

fn output_names(command: &Command, inputs: &[String]) -> Result<Vec<String>, StataError> {
    let generate = option_text(command, "generate", 3).filter(|text| !text.is_empty());
    let prefix = option_text(command, "prefix", 3).filter(|text| !text.is_empty());
    match (generate.as_deref(), prefix.as_deref()) {
        (Some(_), Some(_)) => Err(invalid_syntax()),
        (Some(names), None) => {
            let names: Vec<String> = names.split_whitespace().map(str::to_string).collect();
            if names.len() == inputs.len() {
                Ok(names)
            } else {
                Err(StataError::new(198, "number of new variables must match"))
            }
        }
        (None, Some(prefix)) => Ok(inputs
            .iter()
            .map(|name| format!("{prefix}{name}"))
            .collect()),
        (None, None) => Ok(inputs.to_vec()),
    }
}

struct Recode;

impl StataCommand<DataState> for Recode {
    fn name(&self) -> &'static str {
        "recode"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "varlist (rule) [(rule) ...] [if] [in] [, generate(newvars) prefix(str) copyrest test label(name)]"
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
                ("prefix", 3),
                ("copyrest", 4),
                ("test", 4),
                ("label", 5),
            ],
        )?;
        let (varlist, rules) = split_rules(&command.arguments)?;
        if varlist.trim().is_empty() {
            return Err(varlist_required());
        }
        let inputs = resolve_names(varlist, &state.data)?;
        let outputs = output_names(command, &inputs)?;
        let in_place = outputs == inputs;
        let copyrest = in_place || find_option(command, "copyrest", 4).is_some();
        let test = find_option(command, "test", 4).is_some();
        let selected = selected_rows(command, &state.data)?;
        let mut computed = Vec::new();
        for (input, output) in inputs.iter().zip(&outputs) {
            if !in_place && state.data.has_variable(output) {
                return Err(StataError::new(
                    110,
                    format!("variable {output} already defined"),
                ));
            }
            let old = numeric_column(input, state)?;
            let new = recode_values(&old, &rules, &selected, copyrest, test)?;
            let differences = old
                .iter()
                .zip(&new)
                .zip(&selected)
                .filter(|((old, new), &chosen)| chosen && old != new)
                .count();
            let current = state.data.storage_type(input).map_err(data_error)?;
            let column = Column::Numeric(new);
            let storage = column.storage_to_hold(current);
            let array = column.into_array(storage).map_err(eval_error)?;
            computed.push((input, output, storage, array, differences));
        }
        let labels = value_label_entries(&rules);
        let label_name = if labels.is_empty() {
            None
        } else {
            option_text(command, "label", 5)
                .filter(|text| !text.is_empty())
                .or_else(|| outputs.first().cloned())
        };
        for (input, output, storage, array, differences) in computed {
            if in_place {
                state
                    .data
                    .replace_column(output, storage, array)
                    .map_err(data_error)?;
            } else {
                state
                    .data
                    .add_variable(output, storage, array)
                    .map_err(data_error)?;
            }
            if let Some(name) = &label_name {
                state
                    .data
                    .variable_mut(output)
                    .map_err(data_error)?
                    .set_value_label(Some(name.clone()));
            }
            if !context.quiet {
                let message = if in_place {
                    let count = plural(differences, "change", "changes");
                    if inputs.len() == 1 {
                        format!("({count} made)")
                    } else {
                        format!("({count} made to {output})")
                    }
                } else {
                    let count = plural(differences, "difference", "differences");
                    format!("({count} between {input} and {output})")
                };
                state.print(&message);
            }
        }
        if let Some(name) = label_name {
            let mut table = state
                .data
                .value_labels()
                .get(&name)
                .cloned()
                .unwrap_or_default();
            table.extend(labels);
            state.data.set_value_label_table(name, table);
        }
        state.changed = true;
        Ok(())
    }
}
