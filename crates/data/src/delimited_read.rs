use std::collections::HashSet;
use std::io::Read;

use arrow_array::ArrayRef;

use crate::csv_io::{parse_numeric, smallest_numeric, string_column};
use crate::dataset::Dataset;
use crate::io_error::IoError;
use crate::missing::{numeric_array, MissingCode, NumericValue};
use crate::name::{validate_name, MAX_NAME_LEN};
use crate::storage::StorageType;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderMode {
    Auto,
    Present,
    Absent,
    Row(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaseMode {
    Lower,
    Upper,
    Preserve,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindQuotes {
    Loose,
    Strict,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StripQuotes {
    Default,
    Yes,
    No,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    Utf8,
    Latin1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReservedNames {
    Replace,
    Fail,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ColumnPick {
    pub all: bool,
    pub columns: Vec<usize>,
}

impl ColumnPick {
    fn contains(&self, column: usize) -> bool {
        self.all || self.columns.contains(&column)
    }
}

#[derive(Debug, Clone)]
pub struct ReadOptions {
    pub separators: Vec<String>,
    pub collapse: bool,
    pub header: HeaderMode,
    pub rows: Option<(usize, Option<usize>)>,
    pub columns: Option<(usize, Option<usize>)>,
    pub case: CaseMode,
    pub bind: BindQuotes,
    pub strip: StripQuotes,
    pub double: bool,
    pub string_columns: ColumnPick,
    pub numeric_columns: ColumnPick,
    pub encoding: Encoding,
    pub reserved: ReservedNames,
    pub bound_newline: String,
    pub variable_names: Option<Vec<String>>,
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self {
            separators: vec![",".to_string()],
            collapse: false,
            header: HeaderMode::Auto,
            rows: None,
            columns: None,
            case: CaseMode::Lower,
            bind: BindQuotes::Loose,
            strip: StripQuotes::Default,
            double: false,
            string_columns: ColumnPick::default(),
            numeric_columns: ColumnPick::default(),
            encoding: Encoding::Utf8,
            reserved: ReservedNames::Replace,
            bound_newline: "\n".to_string(),
            variable_names: None,
        }
    }
}

#[derive(Debug)]
pub struct ReadOutcome {
    pub dataset: Dataset,
    pub header_ignored: bool,
    pub blank: bool,
}

fn message(code: u16, text: impl Into<String>) -> IoError {
    IoError::Message {
        code,
        message: text.into(),
    }
}

fn decode(bytes: Vec<u8>, encoding: Encoding) -> Result<String, IoError> {
    match encoding {
        Encoding::Latin1 => Ok(bytes.iter().map(|&byte| char::from(byte)).collect()),
        Encoding::Utf8 => {
            let text = String::from_utf8(bytes)
                .map_err(|_| message(198, "file is not valid UTF-8; use the encoding() option"))?;
            Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
        }
    }
}

fn separator_at(line: &[char], at: usize, separators: &[String]) -> usize {
    separators
        .iter()
        .filter(|separator| {
            let chars = separator.chars();
            let length = chars.clone().count();
            length > 0
                && line.len() >= at + length
                && chars.zip(&line[at..]).all(|(left, right)| left == *right)
        })
        .map(|separator| separator.chars().count())
        .max()
        .unwrap_or(0)
}

fn finish_field(raw: &str, options: &ReadOptions) -> String {
    let strip_all = options.strip == StripQuotes::Yes;
    let unwrap = options.strip == StripQuotes::Default && options.bind != BindQuotes::None;
    if strip_all {
        return raw.replace('"', "");
    }
    match raw.strip_prefix('"').filter(|_| unwrap) {
        Some(rest) => rest.strip_suffix('"').unwrap_or(rest).replace("\"\"", "\""),
        None => raw.to_string(),
    }
}

fn next_record<'a>(
    first: &str,
    lines: &mut impl Iterator<Item = &'a str>,
    options: &ReadOptions,
) -> Vec<String> {
    let binding = options.bind != BindQuotes::None;
    let mut fields = Vec::new();
    let mut raw = String::new();
    let mut quoted = false;
    let mut line: Vec<char> = first.chars().collect();
    loop {
        let mut at = 0;
        while at < line.len() {
            if binding && line[at] == '"' {
                quoted = !quoted;
            } else if !quoted {
                let length = separator_at(&line, at, &options.separators);
                if length > 0 {
                    fields.push(finish_field(&raw, options));
                    raw.clear();
                    at += length;
                    while options.collapse && separator_at(&line, at, &options.separators) > 0 {
                        at += separator_at(&line, at, &options.separators);
                    }
                    continue;
                }
            }
            raw.push(line[at]);
            at += 1;
        }
        if quoted && options.bind == BindQuotes::Strict {
            if let Some(next) = lines.next() {
                raw.push_str(&options.bound_newline);
                line = next.trim_end_matches('\r').chars().collect();
                continue;
            }
        }
        break;
    }
    fields.push(finish_field(&raw, options));
    fields
}

fn split_records(text: &str, options: &ReadOptions) -> Vec<Vec<String>> {
    let mut lines = text.split('\n');
    let mut records = Vec::new();
    while let Some(line) = lines.next() {
        let line = line.trim_end_matches('\r');
        if !line.is_empty() {
            records.push(next_record(line, &mut lines, options));
        }
    }
    records
}

fn is_numeric_cell(cell: &str) -> bool {
    parse_numeric(cell.trim()).is_some()
}

fn looks_like_header(first: &[String], rest: &[Vec<String>], width: usize) -> bool {
    (0..width).any(|column| {
        let head = first.get(column).map_or("", String::as_str);
        !is_numeric_cell(head)
            && rest
                .iter()
                .all(|row| is_numeric_cell(row.get(column).map_or("", String::as_str)))
    })
}

fn narrow_columns(
    records: Vec<Vec<String>>,
    range: Option<(usize, Option<usize>)>,
) -> (Vec<Vec<String>>, Vec<usize>) {
    let width = records.iter().map(Vec::len).max().unwrap_or(0);
    let (low, high) = match range {
        Some((low, high)) => (low.max(1), high.unwrap_or(width).min(width)),
        None => (1, width),
    };
    let picked: Vec<usize> = (low.saturating_sub(1)..high).collect();
    let rows = records
        .into_iter()
        .map(|record| {
            picked
                .iter()
                .map(|&column| record.get(column).cloned().unwrap_or_default())
                .collect()
        })
        .collect();
    (rows, picked)
}

fn clean_name(raw: &str, case: CaseMode) -> String {
    let kept: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    let kept = kept.trim_start_matches(|c: char| c.is_ascii_digit());
    let cased = match case {
        CaseMode::Lower => kept.to_lowercase(),
        CaseMode::Upper => kept.to_uppercase(),
        CaseMode::Preserve => kept.to_string(),
    };
    cased.chars().take(MAX_NAME_LEN).collect()
}

fn header_names(
    header: &[String],
    options: &ReadOptions,
) -> Result<Vec<(String, String)>, IoError> {
    let mut used: HashSet<String> = HashSet::new();
    let mut names = Vec::new();
    for (index, raw) in header.iter().enumerate() {
        let cleaned = clean_name(raw, options.case);
        let reserved = !cleaned.is_empty() && validate_name(&cleaned.to_lowercase()).is_err();
        if reserved && options.reserved == ReservedNames::Fail {
            return Err(message(
                198,
                format!("{cleaned} invalid varname\nerror in line 1 of file"),
            ));
        }
        let name = if cleaned.is_empty() || reserved {
            placeholder(index, options.case)
        } else if used.contains(&cleaned) {
            format!("v{}", index + 1)
        } else {
            cleaned
        };
        used.insert(name.clone());
        let label = if &name == raw {
            String::new()
        } else {
            raw.clone()
        };
        names.push((name, label));
    }
    Ok(names)
}

fn placeholder(index: usize, case: CaseMode) -> String {
    let name = format!("v{}", index + 1);
    if case == CaseMode::Upper {
        name.to_uppercase()
    } else {
        name
    }
}

enum Kind {
    Auto,
    Text,
    Number,
}

fn column_kind(options: &ReadOptions, position: usize) -> Kind {
    if options.string_columns.contains(position + 1) {
        Kind::Text
    } else if options.numeric_columns.contains(position + 1) {
        Kind::Number
    } else {
        Kind::Auto
    }
}

fn numeric_values(cells: &[String], lenient: bool) -> Option<Vec<NumericValue>> {
    cells
        .iter()
        .map(|cell| {
            let parsed = parse_numeric(cell.trim());
            match (parsed, lenient) {
                (None, true) => Some(NumericValue::missing(MissingCode::SYSTEM)),
                (parsed, _) => parsed,
            }
        })
        .collect()
}

fn build_column(
    cells: &[String],
    kind: &Kind,
    double: bool,
) -> Result<(StorageType, ArrayRef), IoError> {
    let values = match kind {
        Kind::Text => None,
        Kind::Number => numeric_values(cells, true),
        Kind::Auto => numeric_values(cells, false),
    };
    match values {
        Some(values) => {
            let storage = match smallest_numeric(&values) {
                StorageType::Float if double => StorageType::Double,
                other => other,
            };
            Ok((storage, numeric_array(storage, &values)?))
        }
        None => Ok(string_column(cells.iter().map(String::as_str).collect())),
    }
}

pub fn read_delimited_with<R: Read>(
    mut reader: R,
    options: &ReadOptions,
) -> Result<ReadOutcome, IoError> {
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    let text = decode(bytes, options.encoding)?;
    let (records, positions) = narrow_columns(split_records(&text, options), options.columns);
    let width = positions.len();
    let (header_row, data_start) = match options.header {
        HeaderMode::Absent => (None, 0),
        HeaderMode::Present => (Some(0), 1),
        HeaderMode::Row(row) if row >= 1 && row <= records.len() => (Some(row - 1), row),
        HeaderMode::Row(_) => (None, records.len()),
        HeaderMode::Auto => match records.split_first() {
            Some((first, rest)) if looks_like_header(first, rest, width) => (Some(0), 1),
            _ => (None, 0),
        },
    };
    let total = records.len();
    let low = options.rows.map_or(1, |(low, _)| low.max(1));
    let high = options.rows.and_then(|(_, high)| high).unwrap_or(total);
    let mut data: Vec<Vec<String>> = Vec::new();
    for (index, record) in records.iter().enumerate() {
        let number = index + 1;
        if index >= data_start && number >= low && number <= high {
            data.push(record.clone());
        }
    }
    let header_ignored = header_row.is_some() && options.variable_names.is_some();
    let labelled: Vec<(String, String)> = match (&options.variable_names, header_row) {
        (Some(names), _) => explicit_names(names, width, total + 1)?,
        (None, Some(row)) => header_names(&records[row], options)?,
        (None, None) => positions
            .iter()
            .enumerate()
            .map(|(index, _)| (format!("v{}", index + 1), String::new()))
            .collect(),
    };
    if labelled.is_empty() {
        return Ok(ReadOutcome {
            dataset: Dataset::new(),
            header_ignored,
            blank: total == 0,
        });
    }
    let mut dataset = Dataset::with_observations(data.len());
    for (position, (name, label)) in labelled.iter().enumerate() {
        let cells: Vec<String> = data.iter().map(|row| row[position].clone()).collect();
        let kind = column_kind(options, positions[position]);
        let (storage, array) = build_column(&cells, &kind, options.double)?;
        dataset.add_variable(name, storage, array)?;
        if !label.is_empty() {
            dataset.variable_mut(name)?.set_label(label.clone());
        }
        let forced = matches!(kind, Kind::Number);
        if forced && matches!(storage, StorageType::Float | StorageType::Double) {
            dataset.variable_mut(name)?.set_format("%8.0g");
        }
    }
    Ok(ReadOutcome {
        dataset,
        header_ignored,
        blank: total == 0,
    })
}

fn explicit_names(
    names: &[String],
    width: usize,
    error_line: usize,
) -> Result<Vec<(String, String)>, IoError> {
    let line = format!("error in line {error_line} of file");
    if names.len() < width {
        return Err(message(102, format!("too few variables specified\n{line}")));
    }
    if names.len() > width {
        return Err(message(
            103,
            format!("too many variables specified\n{line}"),
        ));
    }
    names
        .iter()
        .map(|name| {
            validate_name(name).map_err(|_| message(198, format!("{name} invalid varname")))?;
            Ok((name.clone(), String::new()))
        })
        .collect()
}
