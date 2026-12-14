use std::collections::BTreeMap;
use std::path::Path;

use calamine::{open_workbook_auto, Data, Reader};
use opendo_data::{Dataset, NumericValue};
use opendo_eval::Column;
use opendo_lang::{Command, Context, StataError};
use rust_xlsxwriter::{Format, Workbook, XlsxError};

use crate::io::{resolve, top_level_comma};
use crate::porting::{argument, has_flag};
use crate::select::{
    data_error, has_row_selection, invalid_syntax, option, reject_options, resolve_names,
    selected_rows,
};
use crate::state::DataState;
use crate::support::column;

const EXCEL_EPOCH_OFFSET: f64 = 21916.0;
const DATE_FORMAT_INDEX: u8 = 14;
const DATETIME_FORMAT_INDEX: u8 = 22;
const DEFAULT_SHEET: &str = "Sheet1";
const MILLIS_PER_DAY: f64 = 86_400_000.0;
const MAX_ROWS: u32 = 1_048_576;
const MAX_COLUMNS: u32 = 16_384;

#[derive(Clone)]
enum Cell {
    Number(f64),
    Text(String),
    Bool(bool),
    Date(f64),
    DateTime(f64),
}

type Sheet = BTreeMap<(u32, u16), Cell>;

#[derive(PartialEq)]
enum SheetMode {
    New,
    Modify,
    Replace,
}

struct SheetOption {
    name: String,
    mode: SheetMode,
}

#[derive(PartialEq)]
enum HeaderRow {
    None,
    Names,
    Labels,
}

fn parse_sheet(command: &Command) -> Result<Option<SheetOption>, StataError> {
    let Some(Some(text)) = option(command, "sheet") else {
        return Ok(None);
    };
    let (name, mode) = match top_level_comma(text) {
        Some(at) => (&text[..at], text[at + 1..].trim()),
        None => (text.as_str(), ""),
    };
    let name = name.trim().trim_matches('"');
    let mode = match mode {
        "" => SheetMode::New,
        "modify" => SheetMode::Modify,
        "replace" => SheetMode::Replace,
        other => {
            return Err(StataError::new(
                198,
                format!("{other}: invalid sheet() option"),
            ))
        }
    };
    if name.is_empty() {
        return Ok(None);
    }
    Ok(Some(SheetOption {
        name: name.to_string(),
        mode,
    }))
}

fn parse_header(command: &Command) -> Result<HeaderRow, StataError> {
    if !has_flag(command, "firstrow") {
        return Ok(HeaderRow::None);
    }
    match argument(command, "firstrow") {
        None => Err(StataError::new(
            198,
            "option firstrow incorrectly specified",
        )),
        Some("variables") => Ok(HeaderRow::Names),
        Some("varlabels") => Ok(HeaderRow::Labels),
        Some(other) => Err(StataError::new(
            198,
            format!("{other} is an invalid firstrow() argument; Use variables or varlabels"),
        )),
    }
}

fn parse_cell(command: &Command) -> Result<(u32, u16), StataError> {
    let Some(text) = argument(command, "cell") else {
        return Ok((0, 0));
    };
    let text = text.trim();
    let invalid = || StataError::new(198, format!("{text} invalid column name in cell() option"));
    let split = text
        .find(|c: char| c.is_ascii_digit())
        .filter(|&at| at > 0)
        .ok_or_else(invalid)?;
    let (letters, digits) = text.split_at(split);
    if !letters.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(invalid());
    }
    let column = letters
        .to_ascii_uppercase()
        .bytes()
        .try_fold(0u32, |acc, b| {
            acc.checked_mul(26)
                .and_then(|acc| acc.checked_add(u32::from(b - b'A') + 1))
        });
    let column = column
        .filter(|&n| (1..=MAX_COLUMNS).contains(&n))
        .ok_or_else(|| {
            StataError::new(
                198,
                format!(
                    "{} column name out of range in cell() option",
                    letters.to_ascii_uppercase()
                ),
            )
        })?;
    let row: u32 = digits.parse().unwrap_or(0);
    if !(1..=MAX_ROWS).contains(&row) {
        return Err(StataError::new(
            198,
            format!("{digits} row number out of range in cell() option"),
        ));
    }
    Ok((row - 1, (column - 1) as u16))
}

fn output_path(state: &DataState, file: &str) -> Result<(std::path::PathBuf, String), StataError> {
    let name = match Path::new(file).extension() {
        None => format!("{file}.xlsx"),
        Some(_) => file.to_string(),
    };
    let lower = name.to_ascii_lowercase();
    if !lower.ends_with(".xlsx") {
        return Err(StataError::new(198, "only .xlsx files are supported"));
    }
    Ok((resolve(state, &name), name))
}

fn selected_columns(
    data: &mut Dataset,
    command: &Command,
    spec: &str,
) -> Result<Vec<String>, StataError> {
    if has_row_selection(command) {
        let rows = selected_rows(command, data)?;
        data.retain_rows(&rows).map_err(data_error)?;
    }
    if spec.trim().is_empty() {
        return Ok(data.variable_names().map(str::to_string).collect());
    }
    resolve_names(spec, data)
}

fn date_kind(format: &str) -> Option<char> {
    let body = format.strip_prefix('%')?.trim_start_matches('-');
    let mut chars = body.chars();
    match (chars.next(), chars.next()) {
        (Some('t'), Some(kind @ ('d' | 'c' | 'C'))) => Some(kind),
        _ => None,
    }
}

fn numeric_cell(
    value: NumericValue,
    kind: Option<char>,
    labels: Option<&BTreeMap<i32, String>>,
) -> Option<Cell> {
    let number = value.as_number()?;
    if let Some(table) = labels {
        let label = Some(number)
            .filter(|n| n.fract() == 0.0 && n.abs() < f64::from(i32::MAX))
            .and_then(|n| table.get(&(n as i32)));
        return Some(Cell::Text(
            label.cloned().unwrap_or_else(|| number.to_string()),
        ));
    }
    let number = value.to_f64();
    Some(match kind {
        Some('d') => Cell::Date(number + EXCEL_EPOCH_OFFSET),
        Some(_) => Cell::DateTime(number / MILLIS_PER_DAY + EXCEL_EPOCH_OFFSET),
        None => Cell::Number(number),
    })
}

fn variable_cells(
    data: &Dataset,
    name: &str,
    use_labels: bool,
) -> Result<Vec<Option<Cell>>, StataError> {
    let variable = data.variable(name).map_err(data_error)?;
    match column(data, name)? {
        Column::Text(values) => Ok(values
            .into_iter()
            .map(|text| Some(Cell::Text(text)))
            .collect()),
        Column::Numeric(values) => {
            let kind = date_kind(variable.format());
            let labels = variable
                .value_label()
                .filter(|_| use_labels)
                .and_then(|label| data.value_labels().get(label));
            Ok(values
                .into_iter()
                .map(|value| numeric_cell(value, kind, labels))
                .collect())
        }
    }
}

fn header_cell(data: &Dataset, name: &str, header: &HeaderRow) -> Result<String, StataError> {
    let variable = data.variable(name).map_err(data_error)?;
    Ok(match header {
        HeaderRow::Labels if !variable.label().is_empty() => variable.label().to_string(),
        _ => name.to_string(),
    })
}

fn place(
    sheet: &mut Sheet,
    data: &Dataset,
    names: &[String],
    header: &HeaderRow,
    start: (u32, u16),
    use_labels: bool,
) -> Result<(), StataError> {
    let (top, left) = start;
    let width = u32::try_from(names.len()).unwrap_or(u32::MAX);
    let height = u32::try_from(data.n_obs()).unwrap_or(u32::MAX);
    let rows = height.saturating_add(u32::from(*header != HeaderRow::None));
    if u32::from(left).saturating_add(width) > MAX_COLUMNS || top.saturating_add(rows) > MAX_ROWS {
        return Err(StataError::new(198, "data do not fit in worksheet"));
    }
    for (offset, name) in names.iter().enumerate() {
        let col = left + offset as u16;
        let mut row = top;
        if *header != HeaderRow::None {
            sheet.insert((row, col), Cell::Text(header_cell(data, name, header)?));
            row += 1;
        }
        for cell in variable_cells(data, name, use_labels)? {
            if let Some(cell) = cell {
                sheet.insert((row, col), cell);
            }
            row += 1;
        }
    }
    Ok(())
}

fn existing_cell(cell: &Data) -> Option<Cell> {
    match cell {
        Data::Int(n) => Some(Cell::Number(*n as f64)),
        Data::Float(x) => Some(Cell::Number(*x)),
        Data::String(text) | Data::DateTimeIso(text) | Data::DurationIso(text) => {
            Some(Cell::Text(text.clone()))
        }
        Data::Bool(flag) => Some(Cell::Bool(*flag)),
        Data::DateTime(stamp) => Some(Cell::DateTime(stamp.as_f64())),
        Data::Error(_) | Data::Empty => None,
    }
}

fn load_existing(path: &Path, file: &str) -> Result<Vec<(String, Sheet)>, StataError> {
    let unreadable = || StataError::new(603, format!("file {file} could not be opened"));
    let mut book = open_workbook_auto(path).map_err(|_| unreadable())?;
    let mut sheets = Vec::new();
    for name in book.sheet_names() {
        let range = book.worksheet_range(&name).map_err(|_| unreadable())?;
        let (top, left) = range.start().unwrap_or((0, 0));
        let mut sheet = Sheet::new();
        for (row, col, cell) in range.cells() {
            let at = (top + row as u32, (left as usize + col) as u16);
            if let Some(cell) = existing_cell(cell) {
                sheet.insert(at, cell);
            }
        }
        sheets.push((name, sheet));
    }
    Ok(sheets)
}

fn xlsx_error(file: &str, error: XlsxError) -> StataError {
    match error {
        XlsxError::IoError(_) => StataError::new(603, format!("file {file} could not be opened")),
        other => StataError::new(198, other.to_string()),
    }
}

fn build(sheets: &[(String, Sheet)], file: &str) -> Result<Workbook, StataError> {
    let mut workbook = Workbook::new();
    let date = Format::new().set_num_format_index(DATE_FORMAT_INDEX);
    let datetime = Format::new().set_num_format_index(DATETIME_FORMAT_INDEX);
    for (name, cells) in sheets {
        let worksheet = workbook.add_worksheet();
        worksheet.set_name(name).map_err(|e| xlsx_error(file, e))?;
        for (&(row, col), cell) in cells {
            match cell {
                Cell::Number(x) => worksheet.write_number(row, col, *x),
                Cell::Text(text) => worksheet.write_string(row, col, text),
                Cell::Bool(flag) => worksheet.write_boolean(row, col, *flag),
                Cell::Date(x) => worksheet.write_number_with_format(row, col, *x, &date),
                Cell::DateTime(x) => worksheet.write_number_with_format(row, col, *x, &datetime),
            }
            .map_err(|e| xlsx_error(file, e))?;
        }
    }
    Ok(workbook)
}

pub(crate) fn export_excel(
    state: &mut DataState,
    command: &Command,
    context: Context,
    file: &str,
    spec: &str,
) -> Result<(), StataError> {
    reject_options(
        command,
        &["replace", "sheet", "firstrow", "cell", "nolabel"],
    )?;
    if file.is_empty() {
        return Err(invalid_syntax());
    }
    let sheet_option = parse_sheet(command)?;
    let header = parse_header(command)?;
    let start = parse_cell(command)?;
    let (path, file) = output_path(state, file)?;
    let replace = has_flag(command, "replace");
    let exists = path.exists();
    if exists && !replace && sheet_option.is_none() {
        return Err(StataError::new(602, format!("file {file} already exists")));
    }
    let mut data = state.data.clone();
    let names = selected_columns(&mut data, command, spec)?;
    if data.n_obs() == 0 {
        return Err(StataError::new(
            198,
            "observations must be between 1 and 1048576",
        ));
    }
    let sheet_name = sheet_option
        .as_ref()
        .map_or(DEFAULT_SHEET, |s| s.name.as_str());
    let mode = sheet_option.as_ref().map_or(&SheetMode::New, |s| &s.mode);
    let keep_existing = exists && sheet_option.is_some() && (!replace || *mode != SheetMode::New);
    let mut sheets = if keep_existing {
        load_existing(&path, &file)?
    } else {
        Vec::new()
    };
    let position = sheets.iter().position(|(name, _)| name == sheet_name);
    if position.is_some() && *mode == SheetMode::New {
        return Err(StataError::new(
            602,
            format!(
                "worksheet {sheet_name} already exists, must specify sheet(..., modify) or sheet(..., replace)"
            ),
        ));
    }
    let index = match position {
        Some(index) => index,
        None => {
            sheets.push((sheet_name.to_string(), Sheet::new()));
            sheets.len() - 1
        }
    };
    if *mode == SheetMode::Replace {
        sheets[index].1.clear();
    }
    place(
        &mut sheets[index].1,
        &data,
        &names,
        &header,
        start,
        !has_flag(command, "nolabel"),
    )?;
    let mut workbook = build(&sheets, &file)?;
    workbook
        .save(&path)
        .map_err(|_| StataError::new(602, format!("file {file} already exists")))?;
    if !context.quiet {
        state.print(&format!("file {file} saved"));
    }
    Ok(())
}
