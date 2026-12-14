use std::fs;
use std::path::Path;

use calamine::{open_workbook_auto, Data, Reader};
use opendo_data::{
    dataset_from_cells, read_delimited, read_sas7bdat, read_spss, write_delimited, Dataset,
    IoError, MissingCode, NumericValue, StorageType,
};
use opendo_eval::Column;
use opendo_lang::{Command, Context, StataError};

use crate::export_excel::export_excel;
use crate::io::{data_error_io, options_text, resolve, split_selection, split_using};
use crate::select::{
    data_error, has_row_selection, invalid_syntax, option, reject_options, resolve_names,
    selected_rows,
};
use crate::state::DataState;
use crate::support::add_column;
use crate::{Registry, StataCommand};

pub fn register_porting(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Import));
    registry.register(Box::new(Export));
    registry.register(Box::new(Infix));
}

enum Kind {
    Delimited,
    Excel,
    Sas,
    Spss,
}

struct Target {
    kind: Kind,
    file: String,
    spec: String,
}

fn unquote(text: &str) -> &str {
    text.trim().trim_matches('"')
}

pub(crate) fn argument<'a>(command: &'a Command, name: &str) -> Option<&'a str> {
    option(command, name)?.as_deref().map(unquote)
}

pub(crate) fn has_flag(command: &Command, name: &str) -> bool {
    option(command, name).is_some()
}

fn target(command: &Command) -> Result<Target, StataError> {
    let text = options_text(command).trim();
    let (word, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    let kind = match word {
        "delimited" | "delim" => Kind::Delimited,
        "excel" => Kind::Excel,
        "sas" => Kind::Sas,
        "spss" => Kind::Spss,
        _ => return Err(invalid_syntax()),
    };
    let (spec, file) = split_using(rest);
    let file = unquote(split_selection(file).0);
    if file.is_empty() {
        return Err(StataError::new(100, "filename required"));
    }
    Ok(Target {
        kind,
        file: file.to_string(),
        spec: spec.unwrap_or("").to_string(),
    })
}

fn io_error(name: &str, error: IoError) -> StataError {
    let code = i32::from(error.return_code());
    match error {
        IoError::Io(_) => StataError::new(code, format!("file {name} not found")),
        other => StataError::new(code, other.to_string()),
    }
}

fn delimiter(command: &Command) -> Result<u8, StataError> {
    let text = argument(command, "delimiters")
        .or_else(|| argument(command, "delimiter"))
        .unwrap_or(",");
    match text.as_bytes() {
        [byte] => Ok(*byte),
        _ if text == "tab" || text == "\\t" => Ok(b'\t'),
        _ => Err(StataError::new(198, "option delimiters() invalid")),
    }
}

fn guard_replace(state: &DataState, command: &Command) -> Result<(), StataError> {
    if state.changed && !has_flag(command, "clear") {
        return Err(StataError::new(4, "no; data in memory would be lost"));
    }
    Ok(())
}

fn install(state: &mut DataState, data: Dataset, name: &str) {
    state.data = data;
    state.changed = false;
    state.source = Some(name.to_string());
    state.timestamp.clear();
}

fn apply_case(data: &mut Dataset, mode: &str) -> Result<(), StataError> {
    let names: Vec<String> = data.variable_names().map(str::to_string).collect();
    for old in names {
        let new = match mode {
            "lower" => old.to_lowercase(),
            "upper" => old.to_uppercase(),
            "preserve" => old.clone(),
            _ => return Err(StataError::new(198, "option case() invalid")),
        };
        if new != old {
            data.rename_variable(&old, &new).map_err(data_error)?;
        }
    }
    Ok(())
}

fn import_delimited(
    state: &mut DataState,
    command: &Command,
    context: Context,
    file: &str,
) -> Result<(), StataError> {
    reject_options(
        command,
        &["clear", "delimiters", "delimiter", "varnames", "case"],
    )?;
    let header = match argument(command, "varnames") {
        Some("nonames") => false,
        Some("1") | None => true,
        Some(_) => return Err(StataError::new(198, "option varnames() invalid")),
    };
    let delimiter = delimiter(command)?;
    guard_replace(state, command)?;
    let handle =
        fs::File::open(resolve(state, file)).map_err(|error| io_error(file, IoError::Io(error)))?;
    let mut data = read_delimited(handle, delimiter, header).map_err(|e| io_error(file, e))?;
    if header {
        apply_case(&mut data, argument(command, "case").unwrap_or("lower"))?;
    }
    let (vars, obs) = (data.n_vars(), data.n_obs());
    install(state, data, file);
    state.source = None;
    state.changed = true;
    if !context.quiet {
        state.print(&format!("({vars} vars, {obs} obs)"));
    }
    Ok(())
}

fn cell_text(cell: &Data) -> String {
    match cell {
        Data::Int(n) => n.to_string(),
        Data::Float(x) => x.to_string(),
        Data::String(text) | Data::DateTimeIso(text) | Data::DurationIso(text) => text.clone(),
        Data::Bool(flag) => u8::from(*flag).to_string(),
        Data::DateTime(stamp) => stamp.as_f64().to_string(),
        Data::Error(_) | Data::Empty => String::new(),
    }
}

fn column_letters(index: usize) -> String {
    let mut letters = String::new();
    let mut n = index + 1;
    while n > 0 {
        n -= 1;
        letters.insert(0, char::from(b'A' + (n % 26) as u8));
        n /= 26;
    }
    letters
}

fn import_excel(state: &mut DataState, command: &Command, file: &str) -> Result<(), StataError> {
    reject_options(command, &["clear", "firstrow", "sheet"])?;
    guard_replace(state, command)?;
    let missing_file = || StataError::new(601, format!("file {file} not found"));
    let mut book = open_workbook_auto(resolve(state, file)).map_err(|_| missing_file())?;
    let sheet = match argument(command, "sheet") {
        Some(name) => name.to_string(),
        None => book
            .sheet_names()
            .first()
            .cloned()
            .ok_or_else(missing_file)?,
    };
    let range = book
        .worksheet_range(&sheet)
        .map_err(|_| StataError::new(601, format!("worksheet {sheet} not found")))?;
    let mut rows: Vec<Vec<String>> = range
        .rows()
        .map(|row| row.iter().map(cell_text).collect())
        .collect();
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let names = if has_flag(command, "firstrow") && !rows.is_empty() {
        rows.remove(0)
    } else {
        let first = range.start().map_or(0, |(_, column)| column as usize);
        (first..first + width).map(column_letters).collect()
    };
    let data = dataset_from_cells(names, rows).map_err(|e| io_error(file, e))?;
    install(state, data, file);
    Ok(())
}

fn import_foreign(
    state: &mut DataState,
    command: &Command,
    file: &str,
    sas: bool,
) -> Result<(), StataError> {
    let allowed: &[&str] = if sas {
        &["clear", "case", "bcat"]
    } else {
        &["clear", "case"]
    };
    reject_options(command, allowed)?;
    let case = argument(command, "case").unwrap_or("lower");
    if !matches!(case, "lower" | "upper" | "preserve") {
        return Err(StataError::new(198, "option case() invalid"));
    }
    guard_replace(state, command)?;
    let path = resolve(state, file);
    let mut data = if sas {
        let catalog = argument(command, "bcat").map(|name| resolve(state, name));
        read_sas7bdat(path.as_ref(), catalog.as_deref().map(Path::new))
    } else {
        read_spss(path.as_ref())
    }
    .map_err(|e| io_error(file, e))?;
    apply_case(&mut data, case)?;
    install(state, data, file);
    state.source = None;
    state.changed = true;
    Ok(())
}

struct Import;

impl StataCommand<DataState> for Import {
    fn name(&self) -> &'static str {
        "import"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "delimited using filename [, clear delimiters() varnames() case()] | excel using filename [, clear firstrow sheet()] | sas using filename [, clear case() bcat()] | spss using filename [, clear case()]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        let target = target(command)?;
        match target.kind {
            Kind::Delimited => import_delimited(state, command, context, &target.file),
            Kind::Excel => import_excel(state, command, &target.file),
            Kind::Sas => import_foreign(state, command, &target.file, true),
            Kind::Spss => import_foreign(state, command, &target.file, false),
        }
    }
}

fn keep_only(data: &mut Dataset, spec: &str) -> Result<(), StataError> {
    let kept = resolve_names(spec, data)?;
    let doomed: Vec<String> = data
        .variable_names()
        .filter(|name| !kept.iter().any(|keep| keep == name))
        .map(str::to_string)
        .collect();
    for name in doomed {
        data.drop_variable(&name).map_err(data_error)?;
    }
    Ok(())
}

struct Export;

impl StataCommand<DataState> for Export {
    fn name(&self) -> &'static str {
        "export"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "delimited [varlist] using filename [if] [in] [, replace delimiter() novarnames] | excel [varlist] using filename [if] [in] [, sheet(\"name\"[, modify|replace]) firstrow(variables|varlabels) cell(start) replace nolabel keepcellfmt]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        let target = target(command)?;
        if matches!(target.kind, Kind::Excel) {
            return export_excel(state, command, context, &target.file, &target.spec);
        }
        reject_options(
            command,
            &["replace", "delimiters", "delimiter", "novarnames"],
        )?;
        let delimiter = delimiter(command)?;
        let file = &target.file;
        let path = resolve(state, file);
        let replace = has_flag(command, "replace");
        if path.exists() && !replace {
            return Err(StataError::new(602, format!("file {file} already exists")));
        }
        if replace && !path.exists() && !context.quiet {
            state.print(&format!("(note: file {file} not found)"));
        }
        let mut data = state.data.clone();
        if has_row_selection(command) {
            let rows = selected_rows(command, &data)?;
            data.retain_rows(&rows).map_err(data_error)?;
        }
        if !target.spec.trim().is_empty() {
            keep_only(&mut data, &target.spec)?;
        }
        let mut bytes = Vec::new();
        write_delimited(
            &mut bytes,
            &data,
            delimiter,
            !has_flag(command, "novarnames"),
        )
        .map_err(data_error_io)?;
        fs::write(&path, bytes)
            .map_err(|_| StataError::new(603, format!("file {file} could not be opened")))?;
        if !context.quiet {
            state.print(&format!("file {file} saved"));
        }
        Ok(())
    }
}

struct Field {
    name: String,
    storage: Option<StorageType>,
    line: usize,
    start: usize,
    end: usize,
}

fn count(text: Option<&str>) -> Result<usize, StataError> {
    text.and_then(|text| text.parse().ok())
        .filter(|&n: &usize| n >= 1)
        .ok_or_else(invalid_syntax)
}

fn columns(text: &str) -> Result<(usize, usize), StataError> {
    let (start, end) = text.split_once('-').unwrap_or((text, text));
    let (start, end) = (count(Some(start))?, count(Some(end))?);
    if end < start {
        return Err(invalid_syntax());
    }
    Ok((start, end))
}

fn infix_fields(spec: &str) -> Result<(usize, Vec<Field>), StataError> {
    let mut tokens = spec.split_whitespace();
    let mut lines = 1;
    let mut line = 1;
    let mut fields = Vec::new();
    while let Some(token) = tokens.next() {
        if token.starts_with('#') {
            return Err(StataError::new(198, "# invalid name"));
        }
        if tokens.clone().next() == Some("lines") && token.parse::<usize>().is_ok() {
            lines = count(Some(token))?;
            tokens.next();
            continue;
        }
        if let Some(pointer) = token.strip_suffix(':') {
            line = count(Some(pointer))?;
            continue;
        }
        let (storage, name) = match token {
            "str" => (None, tokens.next()),
            _ => match token.parse::<StorageType>() {
                Ok(storage) => (Some(storage), tokens.next()),
                Err(_) => (Some(StorageType::Float), Some(token)),
            },
        };
        let name = name.ok_or_else(invalid_syntax)?;
        let position = tokens.next().ok_or_else(invalid_syntax)?;
        let (line, position) = match position.split_once(':') {
            Some((pointer, rest)) => (count(Some(pointer))?, rest),
            None => (line, position),
        };
        let (start, end) = columns(position)?;
        fields.push(Field {
            name: name.to_string(),
            storage,
            line,
            start,
            end,
        });
    }
    if fields.is_empty() {
        return Err(invalid_syntax());
    }
    let deepest = fields.iter().map(|field| field.line).max().unwrap_or(1);
    Ok((lines.max(deepest), fields))
}

fn slice(line: &str, field: &Field) -> String {
    let bytes = line.as_bytes();
    let end = field.end.min(bytes.len());
    let start = (field.start - 1).min(end);
    String::from_utf8_lossy(&bytes[start..end])
        .trim()
        .to_string()
}

fn number(text: &str) -> NumericValue {
    let plain = text.bytes().all(|b| b"0123456789+-.eE".contains(&b));
    text.parse::<f64>()
        .ok()
        .filter(|n| plain && n.is_finite())
        .map_or(
            NumericValue::missing(MissingCode::SYSTEM),
            NumericValue::from_f64,
        )
}

fn infix_column(records: &[&[&str]], field: &Field) -> (StorageType, Column) {
    let texts = records.iter().map(|record| {
        record
            .get(field.line - 1)
            .map_or(String::new(), |line| slice(line, field))
    });
    match field.storage {
        Some(storage) if storage.is_numeric() => (
            storage,
            Column::Numeric(texts.map(|text| number(&text)).collect()),
        ),
        storage => {
            let width = u16::try_from(field.end - field.start + 1).unwrap_or(u16::MAX);
            let storage = storage.unwrap_or(StorageType::Str(width));
            (storage, Column::Text(texts.collect()))
        }
    }
}

struct Infix;

impl StataCommand<DataState> for Infix {
    fn name(&self) -> &'static str {
        "infix"
    }
    fn min_abbrev(&self) -> usize {
        5
    }
    fn syntax(&self) -> &'static str {
        "[#lines #] [#:] [type] varname #[-#] ... using filename [if] [in] [, clear]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        reject_options(command, &["clear"])?;
        let (spec, file) = split_using(options_text(command));
        let spec = spec.ok_or_else(invalid_syntax)?;
        let file = unquote(split_selection(file).0);
        if file.is_empty() {
            return Err(StataError::new(100, "filename required"));
        }
        let (lines, fields) = infix_fields(spec)?;
        if (state.data.n_vars() > 0 || state.data.n_obs() > 0) && !has_flag(command, "clear") {
            return Err(StataError::new(18, "you must start with an empty dataset"));
        }
        let text = fs::read_to_string(resolve(state, file))
            .map_err(|error| io_error(file, IoError::Io(error)))?;
        let all: Vec<&str> = text.lines().collect();
        let records: Vec<&[&str]> = all.chunks(lines).collect();
        let mut data = Dataset::with_observations(records.len());
        for field in &fields {
            let (storage, column) = infix_column(&records, field);
            add_column(&mut data, &field.name, storage, column)?;
        }
        if has_row_selection(command) {
            let rows = selected_rows(command, &data)?;
            data.retain_rows(&rows).map_err(data_error)?;
        }
        let observations = data.n_obs();
        install(state, data, file);
        state.source = None;
        state.changed = true;
        if !context.quiet {
            state.print(&format!("({observations} observations read)"));
        }
        Ok(())
    }
}
