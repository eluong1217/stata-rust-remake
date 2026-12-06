use arrow_array::{Array, LargeStringArray, StringArray};
use opendo_data::{Dataset, NumericColumn, NumericValue, Variable};
use opendo_output::{default_number, format_number};

const SEPARATOR_EVERY: usize = 5;
const MIN_ROW_LABEL_WIDTH: usize = 4;

pub fn list(dataset: &Dataset, rows: Option<usize>) -> String {
    let n_rows = rows.map_or(dataset.n_obs(), |limit| limit.min(dataset.n_obs()));
    if dataset.n_vars() == 0 || n_rows == 0 {
        return String::new();
    }
    let columns: Vec<Vec<String>> = dataset
        .variables()
        .iter()
        .map(|variable| cells(dataset, variable, n_rows))
        .collect();
    let widths: Vec<usize> = dataset
        .variables()
        .iter()
        .zip(&columns)
        .map(|(variable, cells)| {
            cells
                .iter()
                .map(|cell| cell.chars().count())
                .chain([variable.name().chars().count()])
                .max()
                .unwrap_or(0)
        })
        .collect();
    let label_width = (n_rows.to_string().len() + 1).max(MIN_ROW_LABEL_WIDTH);
    let inner = widths.iter().sum::<usize>() + 3 * (widths.len() - 1) + 2;
    let margin = " ".repeat(label_width + 1);
    let border = format!("{margin}+{}+\n", "-".repeat(inner));
    let divider = format!("{margin}|{}|\n", "-".repeat(inner));
    let row_text = |cells: Vec<&str>| {
        let body: Vec<String> = cells
            .iter()
            .zip(&widths)
            .map(|(cell, width)| format!("{cell:>width$}"))
            .collect();
        body.join("   ")
    };

    let names = dataset.variables().iter().map(Variable::name).collect();
    let mut out = format!("\n{border}{margin}| {} |\n{divider}", row_text(names));
    for row in 0..n_rows {
        let label = format!("{}.", row + 1);
        let cells = columns.iter().map(|column| column[row].as_str()).collect();
        out += &format!("{label:>label_width$} | {} |\n", row_text(cells));
        if (row + 1) % SEPARATOR_EVERY == 0 && row + 1 < n_rows {
            out += &divider;
        }
    }
    out + &border
}

fn cells(dataset: &Dataset, variable: &Variable, n_rows: usize) -> Vec<String> {
    let Ok(column) = dataset.column(variable.name()) else {
        return vec![String::new(); n_rows];
    };
    if variable.is_string() {
        return string_cells(column.as_ref(), n_rows);
    }
    let Some(numbers) = NumericColumn::new(column.as_ref()) else {
        return vec![String::new(); n_rows];
    };
    let labels = variable
        .value_label()
        .and_then(|name| dataset.value_labels().get(name));
    numbers
        .values()
        .take(n_rows)
        .map(|value| {
            let label = labels.and_then(|table| table.get(&integer_key(value)?));
            match label {
                Some(text) => text.clone(),
                None => number_text(variable.format(), value),
            }
        })
        .collect()
}

fn integer_key(value: NumericValue) -> Option<i32> {
    let number = value.as_number()?;
    (number.fract() == 0.0 && number.abs() <= f64::from(i32::MAX)).then_some(number as i32)
}

fn number_text(format: &str, value: NumericValue) -> String {
    match format_number(format, value) {
        Ok(text) => widen_exponent(format, text.trim(), value),
        Err(_) => default_number(value),
    }
}

fn widen_exponent(format: &str, text: &str, value: NumericValue) -> String {
    let (Some(exponent_at), Some(number)) = (text.find('e'), value.as_number()) else {
        return text.to_string();
    };
    let width: usize = format
        .trim_start_matches(['%', '-'])
        .split(['.', 'g', 'c'])
        .next()
        .and_then(|digits| digits.parse().ok())
        .unwrap_or(0);
    let exponent_len = text.len() - exponent_at;
    let decimals = width.saturating_sub(exponent_len + 3);
    let rust = format!("{number:.decimals$e}");
    let (mantissa, power) = rust.split_once('e').unwrap_or((&rust, "0"));
    let power: i32 = power.parse().unwrap_or(0);
    let sign = if power < 0 { '-' } else { '+' };
    format!("{mantissa}e{sign}{:02}", power.abs())
}

fn string_cells(array: &dyn Array, n_rows: usize) -> Vec<String> {
    let text = |value: Option<&str>| value.unwrap_or("").to_string();
    if let Some(array) = array.as_any().downcast_ref::<StringArray>() {
        return array.iter().take(n_rows).map(text).collect();
    }
    if let Some(array) = array.as_any().downcast_ref::<LargeStringArray>() {
        return array.iter().take(n_rows).map(text).collect();
    }
    vec![String::new(); n_rows]
}
