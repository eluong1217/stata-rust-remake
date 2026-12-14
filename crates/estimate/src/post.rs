use opendo_commands::{eval_error, selected_rows, DataState, Registry, StataCommand, Value};
use opendo_data::{NumericValue, StorageType};
use opendo_eval::Column;
use opendo_lang::{Command, Context, StataError};

use crate::dist::{chi2_upper_tail, f_upper_tail};
use crate::linear::{describe, parse_equation, quadratic, solve, Combo};
use crate::table::{critical_value, estimate_line, rule, table_head, NAME_WIDTH};
use crate::{EStore, Link};

pub fn register_postestimation(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Predict));
    registry.register(Box::new(Test));
    registry.register(Box::new(Lincom));
    registry.register(Box::new(Estimates));
    registry.register(Box::new(crate::margins::Margins));
}

pub(crate) fn current(state: &DataState) -> Result<&EStore, StataError> {
    state
        .estimates
        .as_ref()
        .and_then(|boxed| boxed.downcast_ref::<EStore>())
        .ok_or_else(|| StataError::new(301, "last estimates not found"))
}

pub(crate) fn install(state: &mut DataState, mut store: EStore, mask: Vec<bool>) {
    state.data.set_estimation_sample(Some(mask.clone()));
    store.sample = mask;
    publish(state, &store);
    state.estimates = Some(Box::new(store));
}

fn publish(state: &mut DataState, store: &EStore) {
    let e = &mut state.results.e;
    e.clear();
    for (name, value) in &store.scalars {
        e.set_scalar(name, Value::number(*value));
    }
    e.macros = store
        .macros
        .iter()
        .map(|(name, text)| (name.clone(), text.clone()))
        .collect();
}

fn expression_text(command: &Command) -> String {
    match &command.exp {
        Some(exp) => format!("{} = {}", command.arguments.trim(), exp),
        None => command.arguments.trim().to_string(),
    }
}

fn df_r(store: &EStore) -> f64 {
    store.scalars.get("df_r").copied().unwrap_or(f64::NAN)
}

fn is_large_sample(store: &EStore) -> bool {
    df_r(store).is_nan()
}

fn constraint_names(store: &EStore) -> Vec<String> {
    if !is_large_sample(store) {
        return store.names.clone();
    }
    let depvar = store.macros.get("depvar").cloned().unwrap_or_default();
    store
        .names
        .iter()
        .map(|name| format!("[{depvar}]{name}"))
        .collect()
}

fn binary_link(store: &EStore) -> Option<Link> {
    match store.macros.get("cmd").map(String::as_str) {
        Some("logit") => Some(Link::Logit),
        Some("probit") => Some(Link::Probit),
        _ => None,
    }
}

pub(crate) fn variable_values(
    state: &DataState,
    name: &str,
) -> Result<Vec<Option<f64>>, StataError> {
    let expr = opendo_lang::parse_expression(name)
        .map_err(|error| StataError::new(198, error.to_string()))?;
    match opendo_eval::evaluate(&expr, &state.data).map_err(eval_error)? {
        Column::Numeric(values) => Ok(values.into_iter().map(|v| v.as_number()).collect()),
        Column::Text(_) => Err(StataError::new(109, "type mismatch")),
    }
}

fn linear_prediction(state: &DataState, store: &EStore) -> Result<Vec<Option<f64>>, StataError> {
    let mut total: Vec<Option<f64>> = vec![Some(0.0); state.data.n_obs()];
    for (name, &b) in store.names.iter().zip(&store.b) {
        if name == "_cons" {
            total.iter_mut().flatten().for_each(|t| *t += b);
            continue;
        }
        let values = variable_values(state, name)?;
        for (t, x) in total.iter_mut().zip(values) {
            *t = t.zip(x).map(|(t, x)| t + b * x);
        }
    }
    Ok(total)
}

struct Predict;

impl StataCommand<DataState> for Predict {
    fn name(&self) -> &'static str {
        "predict"
    }
    fn min_abbrev(&self) -> usize {
        4
    }
    fn syntax(&self) -> &'static str {
        "newvar [if] [in] [, pr xb residuals]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        let mut residuals = false;
        let mut xb_only = false;
        for option in &command.options {
            match option.name.as_str() {
                "xb" => xb_only = true,
                "pr" => xb_only = false,
                name if !name.is_empty() && "residuals".starts_with(name) => residuals = true,
                name => return Err(StataError::new(198, format!("option {name} not allowed"))),
            }
        }
        let names: Vec<&str> = command.arguments.split_whitespace().collect();
        let [name] = names.as_slice() else {
            return Err(StataError::new(198, "invalid syntax"));
        };
        let store = current(state)?;
        if state.data.has_variable(name) {
            return Err(StataError::new(
                110,
                format!("variable {name} already defined"),
            ));
        }
        let mut values = linear_prediction(state, store)?;
        let link = binary_link(store);
        let pr_option = command.options.iter().any(|o| o.name == "pr");
        if (link.is_some() && residuals) || (link.is_none() && pr_option) {
            return Err(StataError::new(198, "option not allowed"));
        }
        if let Some(link) = link.filter(|_| !xb_only) {
            values
                .iter_mut()
                .flatten()
                .for_each(|v| *v = link.probability(*v));
        }
        if residuals {
            let depvar = store.macros.get("depvar").cloned().unwrap_or_default();
            let observed = variable_values(state, &depvar)?;
            for (value, y) in values.iter_mut().zip(observed) {
                *value = value.zip(y).map(|(xb, y)| y - xb);
            }
        }
        let depvar = store.macros.get("depvar").cloned().unwrap_or_default();
        let selected = selected_rows(command, &state.data)?;
        let values: Vec<NumericValue> = values
            .into_iter()
            .zip(selected)
            .map(|(value, chosen)| match value.filter(|_| chosen) {
                Some(v) => NumericValue::from_f64(v),
                None => NumericValue::missing(opendo_data::MissingCode::SYSTEM),
            })
            .collect();
        if !context.quiet {
            let defaulted = command.options.is_empty();
            match link {
                Some(_) if defaulted => state.print(&format!("(option pr assumed; Pr({depvar}))")),
                None if defaulted => state.print("(option xb assumed; fitted values)"),
                _ => {}
            }
            let missing = values.iter().filter(|v| v.is_missing()).count();
            if missing > 0 {
                let noun = if missing == 1 && link.is_none() {
                    "value"
                } else {
                    "values"
                };
                state.print(&format!("({missing} missing {noun} generated)"));
            }
        }
        let column = Column::Numeric(values);
        let array = column.into_array(StorageType::Float).map_err(eval_error)?;
        state
            .data
            .add_variable(name, StorageType::Float, array)
            .map_err(|error| StataError::new(i32::from(error.return_code()), error.to_string()))?;
        state.changed = true;
        Ok(())
    }
}

fn equation_groups(text: &str) -> Vec<String> {
    if !text.trim_start().starts_with('(') {
        return vec![text.to_string()];
    }
    let mut groups = Vec::new();
    let mut depth = 0;
    let mut current = String::new();
    for ch in text.chars() {
        match ch {
            '(' => {
                depth += 1;
                if depth == 1 {
                    continue;
                }
            }
            ')' => {
                depth -= 1;
                if depth == 0 {
                    groups.push(std::mem::take(&mut current));
                    continue;
                }
            }
            _ => {}
        }
        if depth > 0 {
            current.push(ch);
        }
    }
    groups
}

fn restrictions(text: &str, names: &[String]) -> Result<Vec<Combo>, StataError> {
    let groups = equation_groups(text);
    if groups.len() == 1 && !groups[0].contains('=') {
        return groups[0]
            .split_whitespace()
            .map(|word| parse_equation(word, names))
            .collect();
    }
    groups
        .iter()
        .map(|group| parse_equation(group, names))
        .collect()
}

fn number_text(x: f64) -> String {
    let text = format!("{x}");
    if text == "-0" {
        "0".to_string()
    } else {
        text
    }
}

fn wald(store: &EStore, rows: &[Combo]) -> Result<f64, StataError> {
    let coefs: Vec<Vec<f64>> = rows.iter().map(|r| r.coefs.clone()).collect();
    let gap: Vec<f64> = rows
        .iter()
        .map(|row| {
            row.coefs
                .iter()
                .zip(&store.b)
                .map(|(r, b)| r * b)
                .sum::<f64>()
                + row.constant
        })
        .collect();
    let weighted = solve(&quadratic(&coefs, &store.v), &gap)
        .ok_or_else(|| StataError::new(498, "restrictions are not testable"))?;
    let statistic: f64 = gap.iter().zip(&weighted).map(|(d, w)| d * w).sum();
    Ok(statistic / rows.len() as f64)
}

struct Test;

impl StataCommand<DataState> for Test {
    fn name(&self) -> &'static str {
        "test"
    }
    fn min_abbrev(&self) -> usize {
        2
    }
    fn syntax(&self) -> &'static str {
        "coeflist | (equation) [(equation) ...]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        if let Some(option) = command.options.first() {
            return Err(StataError::new(
                198,
                format!("option {} not allowed", option.name),
            ));
        }
        let text = expression_text(command);
        if text.is_empty() {
            return Err(StataError::new(100, "varlist required"));
        }
        let store = current(state)?;
        let rows = restrictions(&text, &store.names)?;
        let q = rows.len() as f64;
        let f = wald(store, &rows)?;
        let df = df_r(store);
        let shown = constraint_names(store);
        let mut lines: Vec<String> = rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                format!(
                    "({:>2})  {} = {}",
                    i + 1,
                    describe(row, &shown),
                    number_text(-row.constant)
                )
            })
            .map(|line| format!(" {line}"))
            .collect();
        lines.push(String::new());
        let scalars = if is_large_sample(store) {
            let chi2 = f * q;
            let p = chi2_upper_tail(chi2, q);
            lines.push(format!("           chi2({:>3}) ={:>8.2}", rows.len(), chi2));
            lines.push(format!("         Prob > chi2 ={:>10.4}", p));
            vec![("chi2", chi2), ("df", q), ("p", p)]
        } else {
            let p = f_upper_tail(f, q, df);
            lines.push(format!("       F({:>3},{:>6}) ={:>8.2}", rows.len(), df, f));
            lines.push(format!("            Prob > F ={:>10.4}", p));
            vec![("F", f), ("df", q), ("df_r", df), ("p", p)]
        };
        if !context.quiet {
            lines.iter().for_each(|line| state.print(line));
        }
        state.results.r.clear();
        for (name, value) in scalars {
            state.results.r.set_scalar(name, Value::number(value));
        }
        Ok(())
    }
}

struct Lincom;

impl StataCommand<DataState> for Lincom {
    fn name(&self) -> &'static str {
        "lincom"
    }
    fn min_abbrev(&self) -> usize {
        4
    }
    fn syntax(&self) -> &'static str {
        "exp [, level(#)]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        let mut level = 95.0;
        for option in &command.options {
            if !option.name.is_empty() && "level".starts_with(option.name.as_str()) {
                level = option
                    .argument
                    .as_deref()
                    .and_then(|text| text.trim().parse::<f64>().ok())
                    .filter(|level| (10.0..=99.99).contains(level))
                    .ok_or_else(|| StataError::new(198, "level() must be between 10 and 99.99"))?;
            } else {
                return Err(StataError::new(
                    198,
                    format!("option {} not allowed", option.name),
                ));
            }
        }
        let text = expression_text(command);
        if text.is_empty() {
            return Err(StataError::new(100, "exp required"));
        }
        if text.contains('=') {
            return Err(StataError::new(198, "invalid syntax"));
        }
        let store = current(state)?;
        let combo = parse_equation(&text, &store.names)?;
        let estimate: f64 = combo
            .coefs
            .iter()
            .zip(&store.b)
            .map(|(r, b)| r * b)
            .sum::<f64>()
            + combo.constant;
        let se = quadratic(std::slice::from_ref(&combo.coefs), &store.v)[0][0].sqrt();
        let df = df_r(store);
        if !context.quiet {
            let depvar = store.macros.get("depvar").cloned().unwrap_or_default();
            let crit = critical_value(level, df);
            let statistic = if is_large_sample(store) { 'z' } else { 't' };
            let label = format!("{:>NAME_WIDTH$} |", "(1)");
            let mut lines = vec![
                format!(" ( 1)  {} = 0", describe(&combo, &constraint_names(store))),
                String::new(),
            ];
            lines.extend(table_head(&depvar, level, statistic));
            lines.push(estimate_line(&label, estimate, se, df, crit));
            lines.push(rule());
            lines.iter().for_each(|line| state.print(line));
        }
        state.results.r.clear();
        for (name, value) in [("estimate", estimate), ("se", se), ("df", df)] {
            if !value.is_nan() {
                state.results.r.set_scalar(name, Value::number(value));
            }
        }
        Ok(())
    }
}

struct Estimates;

impl StataCommand<DataState> for Estimates {
    fn name(&self) -> &'static str {
        "estimates"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "store name | restore name"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        let words: Vec<&str> = command.arguments.split_whitespace().collect();
        let [action, name] = words.as_slice() else {
            return Err(StataError::new(198, "invalid syntax"));
        };
        match *action {
            "store" => {
                let mut store = current(state)?.clone();
                if let Some(mask) = state.data.estimation_sample() {
                    store.sample = mask.to_vec();
                }
                state
                    .stored_estimates
                    .insert((*name).to_string(), Box::new(store));
            }
            "restore" => {
                let store = state
                    .stored_estimates
                    .get(*name)
                    .and_then(|boxed| boxed.downcast_ref::<EStore>())
                    .ok_or_else(|| {
                        StataError::new(111, format!("estimation result {name} not found"))
                    })?
                    .clone();
                state.data.set_estimation_sample(Some(store.sample.clone()));
                publish(state, &store);
                state.estimates = Some(Box::new(store));
                state.print(&format!("(results {name} are active now)"));
            }
            _ => return Err(StataError::new(198, "invalid syntax")),
        }
        Ok(())
    }
}
