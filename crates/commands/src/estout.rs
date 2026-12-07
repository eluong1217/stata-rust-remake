use opendo_data::NumericValue;
use opendo_lang::{Command, Context, StataError};

use crate::display::format_number;
use crate::moments::{observed, Moments};
use crate::results::Matrix;
use crate::select::{option, reject_options, resolve_names, selected_rows};
use crate::state::DataState;
use crate::summarize::column_values;
use crate::tabstat::{requested_statistics, statistic};
use crate::tabulate::{classify, distinct, position};
use crate::{Registry, StataCommand};

const NATIVE_PACKAGES: [&str; 1] = ["estout"];
const COLUMN_KEYS: [&str; 5] = ["columns", "column", "col", "co", "c"];

pub fn register_estout(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Ssc));
    registry.register(Box::new(Estpost));
}

struct Ssc;

impl StataCommand<DataState> for Ssc {
    fn name(&self) -> &'static str {
        "ssc"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "install pkg [, replace]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        reject_options(command, &["replace", "all"])?;
        let words: Vec<&str> = command.arguments.split_whitespace().collect();
        let ["install", package] = words.as_slice() else {
            return Err(StataError::new(198, "invalid syntax"));
        };
        let package = package.to_lowercase();
        if !NATIVE_PACKAGES.contains(&package.as_str()) {
            return Err(StataError::new(
                601,
                format!("package {package} not found: no network access"),
            ));
        }
        if !context.quiet {
            state.print(&format!("package {package} is provided natively"));
        }
        Ok(())
    }
}

struct Estpost;

impl StataCommand<DataState> for Estpost {
    fn name(&self) -> &'static str {
        "estpost"
    }
    fn min_abbrev(&self) -> usize {
        7
    }
    fn syntax(&self) -> &'static str {
        "summarize|tabstat|tabulate varlist [if] [in] [, options]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        if command.weight.is_some() {
            return Err(StataError::new(101, "weights not allowed"));
        }
        let (subcommand, rest) = command
            .arguments
            .trim()
            .split_once(char::is_whitespace)
            .unwrap_or((command.arguments.trim(), ""));
        let is_summarize = subcommand.starts_with('s');
        let matrices = match subcommand {
            "summarize" | "summ" | "su" | "sum" | "summa" | "summar" | "summari" | "summariz" => {
                reject_options(command, &[])?;
                summarize(command, state, rest)?
            }
            "tabstat" | "tabs" | "tabst" | "tabsta" => tabstat(command, state, rest)?,
            "tabulate" | "tab" | "tabu" | "tabul" | "tabula" | "tabulat" => {
                reject_options(command, &[])?;
                tabulate(command, state, rest)?
            }
            _ => return Err(StataError::new(198, "invalid syntax")),
        };
        if is_summarize && !context.quiet {
            print_summary_table(state, &matrices);
        }
        post(state, subcommand, matrices);
        Ok(())
    }
}

fn post(state: &mut DataState, subcommand: &str, matrices: Vec<(String, Matrix)>) {
    state.estimates = None;
    state.data.set_estimation_sample(None);
    let e = &mut state.results.e;
    e.clear();
    e.macros.push(("cmd".to_string(), "estpost".to_string()));
    e.macros
        .push(("subcmd".to_string(), subcommand.to_string()));
    e.matrices = matrices;
}

fn print_summary_table(state: &mut DataState, matrices: &[(String, Matrix)]) {
    let Some((_, first)) = matrices.first() else {
        return;
    };
    let mut header = format!("{:>12} |", "");
    for (name, _) in matrices {
        header.push_str(&format!("{:>10} ", format!("e({name})")));
    }
    state.print("");
    state.print(&header);
    state.print(&format!(
        "{}+{}",
        "-".repeat(13),
        "-".repeat(11 * matrices.len())
    ));
    for (index, variable) in first.col_names.iter().enumerate() {
        let mut line = format!("{variable:>12} |");
        for (_, matrix) in matrices {
            let value = matrix.cells.get(index).copied().unwrap_or(f64::NAN);
            let text = format_number(NumericValue::from_f64(value), "%9.0g");
            line.push_str(&format!("{:>10} ", text.trim()));
        }
        state.print(&line);
    }
}

fn row(names: Vec<String>, cells: Vec<f64>) -> Matrix {
    let mut matrix = Matrix::new(1, names.len(), cells);
    matrix.row_names = vec!["y1".to_string()];
    matrix.col_names = names;
    matrix
}

fn moments_of(
    command: &Command,
    state: &DataState,
    text: &str,
) -> Result<Vec<(String, Option<Moments>)>, StataError> {
    if text.trim().is_empty() {
        return Err(StataError::new(100, "varlist required"));
    }
    let names = resolve_names(text.trim(), &state.data)?;
    let selected = selected_rows(command, &state.data)?;
    names
        .into_iter()
        .map(|name| match column_values(&state.data, &name, &selected)? {
            Some(values) => {
                let kept = observed(values.into_iter());
                Ok((name, (!kept.is_empty()).then(|| Moments::new(kept))))
            }
            None => Err(StataError::new(109, "type mismatch")),
        })
        .collect()
}

fn summarize(
    command: &Command,
    state: &DataState,
    text: &str,
) -> Result<Vec<(String, Matrix)>, StataError> {
    let columns = moments_of(command, state, text)?;
    let names: Vec<String> = columns.iter().map(|(name, _)| name.clone()).collect();
    let stats = ["count", "sum_w", "mean", "Var", "sd", "min", "max", "sum"];
    Ok(stats
        .iter()
        .map(|stat| {
            let lookup = match *stat {
                "sum_w" => "count",
                "Var" => "var",
                other => other,
            };
            let cells = columns
                .iter()
                .map(|(_, moments)| {
                    statistic(moments.as_ref(), lookup).unwrap_or(if lookup == "count" {
                        0.0
                    } else {
                        f64::NAN
                    })
                })
                .collect();
            (stat.to_string(), row(names.clone(), cells))
        })
        .collect())
}

fn posted_name(stat: &str) -> String {
    match stat {
        "n" => "count".to_string(),
        "variance" => "var".to_string(),
        "median" => "p50".to_string(),
        other => other.to_string(),
    }
}

fn tabstat(
    command: &Command,
    state: &DataState,
    text: &str,
) -> Result<Vec<(String, Matrix)>, StataError> {
    let mut allowed = vec!["statistics", "statistic", "stats", "stat", "sta", "st", "s"];
    allowed.extend(COLUMN_KEYS);
    reject_options(command, &allowed)?;
    let stats = requested_statistics(command)?;
    let by_statistic = COLUMN_KEYS
        .iter()
        .find_map(|key| option(command, key))
        .and_then(|argument| argument.as_deref())
        .is_some_and(|text| text.trim().starts_with('s'));
    let columns = moments_of(command, state, text)?;
    let names: Vec<String> = columns.iter().map(|(name, _)| name.clone()).collect();
    let value = |moments: &Option<Moments>, stat: &str| {
        statistic(moments.as_ref(), stat).unwrap_or(f64::NAN)
    };
    Ok(if by_statistic {
        stats
            .iter()
            .map(|stat| {
                let cells = columns.iter().map(|(_, m)| value(m, stat)).collect();
                (posted_name(stat), row(names.clone(), cells))
            })
            .collect()
    } else {
        let heads: Vec<String> = stats.iter().map(|stat| posted_name(stat)).collect();
        columns
            .iter()
            .map(|(name, moments)| {
                let cells = stats.iter().map(|stat| value(moments, stat)).collect();
                (name.clone(), row(heads.clone(), cells))
            })
            .collect()
    })
}

fn tabulate(
    command: &Command,
    state: &DataState,
    text: &str,
) -> Result<Vec<(String, Matrix)>, StataError> {
    let names = resolve_names(text.trim(), &state.data)?;
    let [name] = names.as_slice() else {
        return Err(StataError::new(103, "too many variables specified"));
    };
    let selected = selected_rows(command, &state.data)?;
    let cells = classify(&state.data, name, &selected, false, false)?;
    let categories = distinct(&cells.cells);
    let mut counts = vec![0.0; categories.len()];
    for cell in cells.cells.iter().flatten() {
        counts[position(&categories, cell)] += 1.0;
    }
    let total: f64 = counts.iter().sum();
    let percents: Vec<f64> = counts.iter().map(|c| 100.0 * c / total).collect();
    let cumulative: Vec<f64> = counts
        .iter()
        .scan(0.0, |running, c| {
            *running += c;
            Some(100.0 * *running / total)
        })
        .collect();
    let mut headings: Vec<String> = categories.iter().map(|c| c.text.clone()).collect();
    headings.push("Total".to_string());
    let with_total = |mut values: Vec<f64>, last: f64| {
        values.push(last);
        row(headings.clone(), values)
    };
    Ok(vec![
        ("b".to_string(), with_total(counts, total)),
        ("pct".to_string(), with_total(percents, 100.0)),
        ("cumpct".to_string(), with_total(cumulative, 100.0)),
    ])
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use arrow_array::Float64Array;
    use opendo_data::StorageType;

    use super::*;

    fn run(text: &str) -> Result<String, Box<dyn std::error::Error>> {
        let mut registry = Registry::new();
        register_estout(&mut registry);
        let mut state = DataState::new();
        state.data.add_variable(
            "y",
            StorageType::Double,
            Arc::new(Float64Array::from(vec![1.0, 2.0, 4.0])),
        )?;
        registry.execute(text, &mut state, Context::default())?;
        Ok(state.output)
    }

    #[test]
    fn summarize_prints_table() -> Result<(), Box<dyn std::error::Error>> {
        let output = run("estpost summarize y")?;
        let lines: Vec<&str> = output.lines().collect();
        assert_eq!(lines[0], "");
        assert_eq!(
            lines[1],
            "             |  e(count)   e(sum_w)    e(mean)     e(Var)      e(sd)     e(min)     e(max)     e(sum) "
        );
        assert_eq!(lines[2], format!("{}+{}", "-".repeat(13), "-".repeat(88)));
        assert_eq!(
            lines[3],
            "           y |         3          3   2.333333   2.333333   1.527525          1          4          7 "
        );
        Ok(())
    }

    #[test]
    fn quietly_prints_nothing() -> Result<(), Box<dyn std::error::Error>> {
        assert_eq!(run("quietly estpost summarize y")?, "");
        Ok(())
    }
}
