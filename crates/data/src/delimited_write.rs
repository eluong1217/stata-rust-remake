use std::io::Write;

use arrow_array::{Array, LargeStringArray, StringArray};

use crate::dataset::Dataset;
use crate::io_error::IoError;
use crate::missing::NumericColumn;
use crate::storage::StorageType;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quoting {
    WhenNeeded,
    TextAndLabels,
    Never,
}

#[derive(Debug, Clone)]
pub struct WriteOptions {
    pub delimiter: char,
    pub header: bool,
    pub use_labels: bool,
    pub quoting: Quoting,
    pub escape_quotes: bool,
    pub display_formats: bool,
}

struct Cell {
    text: String,
    is_text: bool,
}

fn missing_text(letter: Option<char>) -> String {
    letter
        .map(|letter| format!(".{letter}"))
        .unwrap_or_default()
}

pub(crate) fn general(value: f64, significant: usize) -> String {
    let digits = significant.max(1);
    let scientific = format!("{value:.*e}", digits - 1);
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if exponent < -4 || exponent >= digits as i32 {
        return format!("{}e{}", trim_zeros(mantissa), exponent_text(exponent));
    }
    let decimals = (digits as i32 - 1 - exponent).max(0) as usize;
    trim_zeros(&format!("{value:.decimals$}")).to_string()
}

fn exponent_text(exponent: i32) -> String {
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{sign}{:02}", exponent.abs())
}

fn trim_zeros(text: &str) -> &str {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    }
}

fn drop_leading_zero(text: String) -> String {
    if let Some(rest) = text.strip_prefix("0.") {
        format!(".{rest}")
    } else if let Some(rest) = text.strip_prefix("-0.") {
        format!("-.{rest}")
    } else {
        text
    }
}

fn precise_number(value: f64, storage: StorageType) -> String {
    let significant = if storage == StorageType::Float { 8 } else { 16 };
    drop_leading_zero(general(value, significant))
}

struct DisplayFormat {
    width: usize,
    decimals: Option<usize>,
    kind: char,
    zero_pad: bool,
}

fn parse_display_format(spec: &str) -> Option<DisplayFormat> {
    let body = spec.strip_prefix('%')?.trim_start_matches('-');
    let zero_pad = body.starts_with('0');
    let digits = |text: &str| text.chars().take_while(char::is_ascii_digit).count();
    let width_len = digits(body);
    let width = body[..width_len].parse().ok()?;
    let rest = body[width_len..].trim_start_matches(',');
    let (decimals, rest) = match rest.strip_prefix('.') {
        Some(after) => {
            let count = digits(after);
            (Some(after[..count].parse().ok()?), &after[count..])
        }
        None => (None, rest),
    };
    let kind = rest
        .chars()
        .next()
        .filter(|c| matches!(c, 'f' | 'g' | 'e'))?;
    let tail = &rest[1..];
    (tail.is_empty() || tail == "c").then_some(DisplayFormat {
        width,
        decimals,
        kind,
        zero_pad,
    })
}

fn scientific(value: f64, decimals: usize) -> String {
    let text = format!("{value:.decimals$e}");
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    format!(
        "{mantissa}e{}",
        exponent_text(exponent.parse().unwrap_or(0))
    )
}

fn general_display(value: f64, format: &DisplayFormat) -> String {
    let significant = match format.decimals {
        Some(decimals) if decimals > 0 => decimals,
        _ => format.width.saturating_sub(2).max(1),
    };
    let exponent = if value == 0.0 {
        0
    } else {
        value.abs().log10().floor() as i32
    };
    let limit = significant.max(format.width.saturating_sub(2)) as i32;
    if exponent < -4 || exponent >= limit {
        let decimals = match format.decimals {
            Some(decimals) if decimals > 0 => decimals - 1,
            _ => format.width.saturating_sub(7),
        };
        return scientific(value, decimals);
    }
    let decimals = (significant as i32 - 1 - exponent).max(0) as usize;
    drop_leading_zero(trim_zeros(&format!("{value:.decimals$}")).to_string())
}

fn display_number(value: f64, spec: &str) -> String {
    let format = parse_display_format(spec).unwrap_or(DisplayFormat {
        width: 9,
        decimals: None,
        kind: 'g',
        zero_pad: false,
    });
    match format.kind {
        'f' => {
            let text = format!("{value:.*}", format.decimals.unwrap_or(0));
            let negative = text.starts_with('-');
            let digits = text.trim_start_matches('-');
            if format.zero_pad && digits.len() + usize::from(negative) < format.width {
                let fill = format.width - digits.len() - usize::from(negative);
                format!(
                    "{}{}{digits}",
                    if negative { "-" } else { "" },
                    "0".repeat(fill)
                )
            } else {
                text
            }
        }
        'e' => scientific(value, format.decimals.unwrap_or(6)),
        _ => general_display(value, &format),
    }
}

fn label_for(dataset: &Dataset, table: Option<&str>, value: f64) -> Option<String> {
    let table = dataset.value_labels().get(table?)?;
    if value.fract() != 0.0 || value.abs() > f64::from(i32::MAX) {
        return None;
    }
    table.get(&(value as i32)).cloned()
}

fn string_cells(dataset: &Dataset, name: &str) -> Result<Vec<Cell>, IoError> {
    let column = dataset.column(name)?;
    let texts: Vec<String> = if let Some(array) = column.as_any().downcast_ref::<StringArray>() {
        array
            .iter()
            .map(|text| text.unwrap_or("").to_string())
            .collect()
    } else if let Some(array) = column.as_any().downcast_ref::<LargeStringArray>() {
        array
            .iter()
            .map(|text| text.unwrap_or("").to_string())
            .collect()
    } else {
        Vec::new()
    };
    Ok(texts
        .into_iter()
        .map(|text| Cell {
            text,
            is_text: true,
        })
        .collect())
}

fn numeric_cells(
    dataset: &Dataset,
    name: &str,
    options: &WriteOptions,
) -> Result<Vec<Cell>, IoError> {
    let variable = dataset.variable(name)?;
    let storage = variable.storage_type();
    let column = dataset.column(name)?;
    let numbers = NumericColumn::new(column.as_ref()).ok_or(IoError::Cell {
        variable: name.to_string(),
        observation: 0,
    })?;
    let table = options.use_labels.then(|| variable.value_label()).flatten();
    Ok(numbers
        .values()
        .map(|value| match value.as_number() {
            None => Cell {
                text: missing_text(value.missing_code().and_then(|code| code.letter())),
                is_text: false,
            },
            Some(number) => match label_for(dataset, table, number) {
                Some(text) => Cell {
                    text,
                    is_text: true,
                },
                None => Cell {
                    text: if options.display_formats {
                        display_number(number, variable.format())
                    } else {
                        precise_number(number, storage)
                    },
                    is_text: false,
                },
            },
        })
        .collect())
}

fn render(cell: &Cell, options: &WriteOptions) -> String {
    let quote = match options.quoting {
        Quoting::Never => false,
        Quoting::TextAndLabels => cell.is_text,
        Quoting::WhenNeeded => {
            cell.is_text && (cell.text.contains(options.delimiter) || cell.text.contains('"'))
        }
    };
    if !quote {
        return cell.text.clone();
    }
    let body = if options.escape_quotes {
        cell.text.replace('"', "\"\"")
    } else {
        cell.text.clone()
    };
    format!("\"{body}\"")
}

pub fn write_delimited_with<W: Write>(
    mut writer: W,
    dataset: &Dataset,
    options: &WriteOptions,
) -> Result<(), IoError> {
    let separator = options.delimiter.to_string();
    if options.header {
        let names: Vec<&str> = dataset.variable_names().collect();
        writeln!(writer, "{}", names.join(&separator))?;
    }
    let columns = dataset
        .variables()
        .iter()
        .map(|variable| {
            if variable.is_numeric() {
                numeric_cells(dataset, variable.name(), options)
            } else {
                string_cells(dataset, variable.name())
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    for row in 0..dataset.n_obs() {
        let line: Vec<String> = columns
            .iter()
            .map(|column| render(&column[row], options))
            .collect();
        writeln!(writer, "{}", line.join(&separator))?;
    }
    Ok(())
}
