use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use opendo_data::{
    read_delimited_with, write_delimited_with, BindQuotes, CaseMode, ColumnPick, Dataset, Encoding,
    HeaderMode, IoError, Quoting, ReadOptions, ReservedNames, StripQuotes, WriteOptions,
};
use opendo_lang::{Command, Context, StataError};

use crate::io::{data_error_io, options_text, resolve, split_selection, split_using};
use crate::select::{
    data_error, has_row_selection, invalid_syntax, option, reject_options, resolve_names,
    selected_rows,
};
use crate::state::DataState;
use crate::{Registry, StataCommand};

pub(crate) fn register_legacy(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Insheet));
    registry.register(Box::new(Outsheet));
}

fn unquote(text: &str) -> &str {
    text.trim().trim_matches('"')
}

fn argument<'a>(command: &'a Command, name: &str) -> Option<&'a str> {
    option(command, name)?.as_deref().map(unquote)
}

fn has_flag(command: &Command, name: &str) -> bool {
    option(command, name).is_some()
}

fn first_argument<'a>(command: &'a Command, names: &[&str]) -> Option<&'a str> {
    names.iter().find_map(|name| argument(command, name))
}

fn with_extension(file: &str, extension: &str) -> String {
    let mut path = PathBuf::from(file);
    if path.extension().is_none() {
        path.set_extension(extension);
    }
    path.to_string_lossy().into_owned()
}

fn io_error(name: &str, error: IoError) -> StataError {
    let code = i32::from(error.return_code());
    match error {
        IoError::Io(_) => StataError::new(code, format!("file {name} not found")),
        other => StataError::new(code, other.to_string()),
    }
}

fn push_char(parts: &mut [String], c: char) {
    if let Some(part) = parts.last_mut() {
        part.push(c);
    }
}

fn split_top_level(text: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                push_char(&mut parts, c);
            }
            ',' if !quoted => parts.push(String::new()),
            _ => push_char(&mut parts, c),
        }
    }
    parts.iter().map(|part| part.trim().to_string()).collect()
}

fn unescape(text: &str) -> String {
    text.replace("\\t", "\t")
}

fn separators(command: &Command) -> Result<(Vec<String>, bool), StataError> {
    let invalid = || StataError::new(198, "option delimiters() invalid");
    let Some(raw) = first_argument_raw(command, &["delimiters", "delimiter"]) else {
        return Ok((vec![",".to_string()], false));
    };
    let parts = split_top_level(raw);
    let spec = unescape(unquote(&parts[0]));
    let mut collapse = false;
    let mut as_string = false;
    for flag in &parts[1..] {
        match flag.as_str() {
            "collapse" => collapse = true,
            "asstring" => as_string = true,
            _ => return Err(invalid()),
        }
    }
    let list = match spec.as_str() {
        "" => return Err(invalid()),
        "tab" => vec!["\t".to_string()],
        "whitespace" => vec![" ".to_string(), "\t".to_string()],
        _ if as_string => vec![spec],
        _ => spec.chars().map(|c| c.to_string()).collect(),
    };
    Ok((list, collapse))
}

fn first_argument_raw<'a>(command: &'a Command, names: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find_map(|name| option(command, name)?.as_deref())
}

fn single_delimiter(command: &Command) -> Result<Option<char>, StataError> {
    let Some(text) = first_argument(command, &["delimiter", "delimiters"]) else {
        return Ok(None);
    };
    let text = unescape(text);
    let mut chars = text.chars();
    match (text.as_str(), chars.next(), chars.next()) {
        ("tab", _, _) => Ok(Some('\t')),
        (_, Some(only), None) => Ok(Some(only)),
        _ => Err(StataError::new(
            198,
            format!("{text} invalid character in delimiter() option"),
        )),
    }
}

fn parse_bound(text: &str, what: &str, option_name: &str) -> Result<usize, StataError> {
    text.trim()
        .parse::<usize>()
        .ok()
        .filter(|n| *n >= 1)
        .ok_or_else(|| {
            StataError::new(
                198,
                format!("{text} is an invalid {what} in {option_name}() option"),
            )
        })
}

fn parse_range(
    text: &str,
    unit: &str,
    option_name: &str,
) -> Result<(usize, Option<usize>), StataError> {
    let (low_text, high_text) = match text.split_once(':') {
        Some((low, high)) => (low.trim(), Some(high.trim())),
        None => (text.trim(), None),
    };
    let low = if low_text.is_empty() {
        1
    } else {
        parse_bound(low_text, &format!("start {unit}"), option_name)?
    };
    let high = match high_text {
        Some(high) if !high.is_empty() => {
            Some(parse_bound(high, &format!("end {unit}"), option_name)?)
        }
        _ => None,
    };
    if high.is_some_and(|high| low > high) {
        return Err(StataError::new(
            198,
            format!(
                "{text} is an invalid {unit} range in {option_name}() option\nstart {unit} is greater than end {unit}"
            ),
        ));
    }
    Ok((low, high))
}

fn parse_pick(text: &str, option_name: &str) -> Result<ColumnPick, StataError> {
    let invalid = || StataError::new(198, format!("option {option_name}() invalid"));
    let mut pick = ColumnPick::default();
    for token in text.split_whitespace() {
        if token == "_all" {
            pick.all = true;
        } else if let Some((low, high)) = token.split_once('/') {
            let low: usize = low.parse().map_err(|_| invalid())?;
            let high: usize = high.parse().map_err(|_| invalid())?;
            pick.columns.extend(low..=high);
        } else {
            pick.columns.push(token.parse().map_err(|_| invalid())?);
        }
    }
    Ok(pick)
}

fn parse_header(text: Option<&str>) -> Result<HeaderMode, StataError> {
    let invalid = |text: &str| {
        StataError::new(
            198,
            format!("{text}: invalid row number in varnames() option"),
        )
    };
    match text {
        None => Ok(HeaderMode::Auto),
        Some("nonames") => Ok(HeaderMode::Absent),
        Some(text) => match text.trim().parse::<usize>() {
            Ok(1) => Ok(HeaderMode::Present),
            Ok(row) if row > 1 => Ok(HeaderMode::Row(row)),
            _ => Err(invalid(text)),
        },
    }
}

fn parse_case(text: Option<&str>) -> Result<CaseMode, StataError> {
    match text {
        None | Some("lower") => Ok(CaseMode::Lower),
        Some("upper") => Ok(CaseMode::Upper),
        Some("preserve") => Ok(CaseMode::Preserve),
        Some(other) => Err(StataError::new(
            198,
            format!("{other} is an invalid case() argument;  use upper, lower, or preserve"),
        )),
    }
}

fn parse_bind(text: Option<&str>) -> Result<BindQuotes, StataError> {
    match text {
        None | Some("loose") => Ok(BindQuotes::Loose),
        Some("strict") => Ok(BindQuotes::Strict),
        Some("nobind") => Ok(BindQuotes::None),
        Some(other) => Err(StataError::new(
            198,
            format!("{other} is an invalid bindquotes() argument; use loose, strict, or nobind"),
        )),
    }
}

fn parse_strip(text: Option<&str>) -> Result<StripQuotes, StataError> {
    match text {
        None | Some("default") => Ok(StripQuotes::Default),
        Some("yes") => Ok(StripQuotes::Yes),
        Some("no") => Ok(StripQuotes::No),
        Some(other) => Err(StataError::new(
            198,
            format!("{other} is an invalid stripquotes() argument; use yes, no, or default"),
        )),
    }
}

fn parse_encoding(text: Option<&str>) -> Result<Encoding, StataError> {
    let Some(text) = text else {
        return Ok(Encoding::Utf8);
    };
    match text.to_lowercase().as_str() {
        "utf-8" | "utf8" | "ascii" => Ok(Encoding::Utf8),
        "latin1" | "latin-1" | "iso-8859-1" | "iso8859-1" | "windows-1252" | "cp1252" => {
            Ok(Encoding::Latin1)
        }
        _ => Err(StataError::new(
            198,
            format!("encoding {text} not supported"),
        )),
    }
}

fn guard_replace(state: &DataState, command: &Command) -> Result<(), StataError> {
    if state.changed && !has_flag(command, "clear") {
        return Err(StataError::new(4, "no; data in memory would be lost"));
    }
    Ok(())
}

fn install(state: &mut DataState, data: Dataset, context: Context) {
    let (vars, obs) = (data.n_vars(), data.n_obs());
    state.data = data;
    state.source = None;
    state.timestamp.clear();
    state.changed = true;
    if !context.quiet {
        let noun = if vars == 1 { "var" } else { "vars" };
        state.print(&format!("({vars} {noun}, {obs} obs)"));
    }
}

const IMPORT_OPTIONS: &[&str] = &[
    "clear",
    "delimiters",
    "delimiter",
    "varnames",
    "case",
    "rowrange",
    "colrange",
    "asdouble",
    "asfloat",
    "stringcols",
    "numericcols",
    "bindquote",
    "bindquotes",
    "stripquote",
    "stripquotes",
    "encoding",
];

fn import_options(command: &Command) -> Result<ReadOptions, StataError> {
    let (list, collapse) = separators(command)?;
    let rows = argument(command, "rowrange")
        .map(|text| parse_range(text, "row", "rowrange"))
        .transpose()?;
    let columns = argument(command, "colrange")
        .map(|text| parse_range(text, "column", "colrange"))
        .transpose()?;
    let pick = |name: &str| -> Result<ColumnPick, StataError> {
        argument(command, name)
            .map_or_else(|| Ok(ColumnPick::default()), |text| parse_pick(text, name))
    };
    Ok(ReadOptions {
        separators: list,
        collapse,
        header: parse_header(argument(command, "varnames"))?,
        rows,
        columns,
        case: parse_case(argument(command, "case"))?,
        bind: parse_bind(first_argument(command, &["bindquote", "bindquotes"]))?,
        strip: parse_strip(first_argument(command, &["stripquote", "stripquotes"]))?,
        double: has_flag(command, "asdouble"),
        string_columns: pick("stringcols")?,
        numeric_columns: pick("numericcols")?,
        encoding: parse_encoding(argument(command, "encoding"))?,
        ..ReadOptions::default()
    })
}

pub(crate) fn import(
    state: &mut DataState,
    command: &Command,
    context: Context,
    file: &str,
) -> Result<(), StataError> {
    reject_options(command, IMPORT_OPTIONS)?;
    let options = import_options(command)?;
    guard_replace(state, command)?;
    let name = with_extension(file, "csv");
    let handle = fs::File::open(resolve(state, &name))
        .map_err(|error| io_error(&name, IoError::Io(error)))?;
    let outcome = read_delimited_with(handle, &options).map_err(|e| io_error(&name, e))?;
    install(state, outcome.dataset, context);
    Ok(())
}

pub(crate) fn export(
    state: &mut DataState,
    command: &Command,
    context: Context,
    spec: &str,
    file: &str,
) -> Result<(), StataError> {
    reject_options(
        command,
        &[
            "replace",
            "delimiters",
            "delimiter",
            "novarnames",
            "nolabel",
            "quote",
        ],
    )?;
    let delimiter = single_delimiter(command)?.unwrap_or(',');
    let options = WriteOptions {
        delimiter,
        header: !has_flag(command, "novarnames"),
        use_labels: !has_flag(command, "nolabel"),
        quoting: if has_flag(command, "quote") {
            Quoting::TextAndLabels
        } else {
            Quoting::WhenNeeded
        },
        escape_quotes: true,
        display_formats: false,
    };
    let name = with_extension(file, "csv");
    write_file(state, command, context, spec, &name, &options, true)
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

fn write_file(
    state: &mut DataState,
    command: &Command,
    context: Context,
    spec: &str,
    name: &str,
    options: &WriteOptions,
    announce: bool,
) -> Result<(), StataError> {
    let path: PathBuf = resolve(state, name);
    let replace = has_flag(command, "replace");
    if path.exists() && !replace {
        return Err(StataError::new(602, format!("file {name} already exists")));
    }
    if replace && !path.exists() && !context.quiet {
        state.print(&format!("(note: file {name} not found)"));
    }
    let mut data = state.data.clone();
    if has_row_selection(command) {
        let rows = selected_rows(command, &data)?;
        data.retain_rows(&rows).map_err(data_error)?;
    }
    if !spec.trim().is_empty() {
        keep_only(&mut data, spec)?;
    }
    let mut bytes = Vec::new();
    write_delimited_with(&mut bytes, &data, options).map_err(data_error_io)?;
    write_bytes(&path, name, &bytes)?;
    if announce && !context.quiet {
        state.print(&format!("file {name} saved"));
    }
    Ok(())
}

fn write_bytes(path: &Path, name: &str, bytes: &[u8]) -> Result<(), StataError> {
    fs::write(path, bytes)
        .map_err(|_| StataError::new(603, format!("file {name} could not be opened")))
}

fn using_parts(command: &Command) -> Result<(String, String), StataError> {
    let (spec, file) = split_using(options_text(command));
    let file = unquote(split_selection(file).0);
    if spec.is_none() {
        return Err(invalid_syntax());
    }
    if file.is_empty() {
        return Err(StataError::new(100, "filename required"));
    }
    Ok((spec.unwrap_or("").to_string(), file.to_string()))
}

struct Insheet;

fn detect_delimiter(bytes: &[u8]) -> char {
    let first = bytes.split(|b| *b == b'\n').next().unwrap_or(&[]);
    if first.contains(&b'\t') {
        '\t'
    } else {
        ','
    }
}

fn insheet_delimiter(command: &Command, bytes: &[u8]) -> Result<char, StataError> {
    let (tab, comma) = (has_flag(command, "tab"), has_flag(command, "comma"));
    let explicit = option(command, "delimiter").is_some();
    let both = |left: &str, right: &str| {
        StataError::new(198, format!("both {left} and {right} not allowed"))
    };
    match (tab, comma, explicit) {
        (true, true, _) => Err(both("tab", "comma")),
        (_, true, true) => Err(both("comma", "delimiter()")),
        (true, _, true) => Err(both("tab", "delimiter()")),
        (true, _, _) => Ok('\t'),
        (_, true, _) => Ok(','),
        (_, _, true) => single_delimiter(command)
            .ok()
            .flatten()
            .ok_or_else(|| StataError::new(198, "option delimiter() incorrectly specified")),
        _ => Ok(detect_delimiter(bytes)),
    }
}

impl StataCommand<DataState> for Insheet {
    fn name(&self) -> &'static str {
        "insheet"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "[varlist] using filename [, tab comma delimiter(char) names nonames case double clear]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        reject_options(
            command,
            &[
                "tab",
                "comma",
                "delimiter",
                "names",
                "nonames",
                "case",
                "double",
                "clear",
            ],
        )?;
        let (spec, file) = using_parts(command)?;
        if has_flag(command, "names") && has_flag(command, "nonames") {
            return Err(StataError::new(198, "option nonames not allowed"));
        }
        if !has_flag(command, "clear") && (state.data.n_vars() > 0 || state.data.n_obs() > 0) {
            return Err(StataError::new(18, "you must start with an empty dataset"));
        }
        let name = with_extension(&file, "raw");
        let bytes =
            fs::read(resolve(state, &name)).map_err(|error| io_error(&name, IoError::Io(error)))?;
        let delimiter = insheet_delimiter(command, &bytes)?;
        let names: Vec<String> = spec.split_whitespace().map(str::to_string).collect();
        let header = if has_flag(command, "names") {
            HeaderMode::Present
        } else if has_flag(command, "nonames") {
            HeaderMode::Absent
        } else {
            HeaderMode::Auto
        };
        let options = ReadOptions {
            separators: vec![delimiter.to_string()],
            header,
            case: if has_flag(command, "case") {
                CaseMode::Preserve
            } else {
                CaseMode::Lower
            },
            bind: BindQuotes::Strict,
            double: has_flag(command, "double"),
            reserved: ReservedNames::Fail,
            bound_newline: " ".to_string(),
            variable_names: (!names.is_empty()).then_some(names),
            ..ReadOptions::default()
        };
        state.data = Dataset::new();
        let outcome =
            read_delimited_with(Cursor::new(bytes), &options).map_err(|e| io_error(&name, e))?;
        if outcome.blank {
            return Err(StataError::new(612, "unexpected end of file"));
        }
        if outcome.header_ignored && !context.quiet {
            state.print("(note: variable names in file ignored)");
        }
        install(state, outcome.dataset, context);
        Ok(())
    }
}

struct Outsheet;

impl StataCommand<DataState> for Outsheet {
    fn name(&self) -> &'static str {
        "outsheet"
    }
    fn min_abbrev(&self) -> usize {
        4
    }
    fn syntax(&self) -> &'static str {
        "[varlist] [if] [in] using filename [, nonames nolabel noquote comma delimiter(char) replace]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        reject_options(
            command,
            &[
                "names",
                "nonames",
                "nolabel",
                "noquote",
                "quote",
                "comma",
                "delimiter",
                "replace",
            ],
        )?;
        let (spec, file) = using_parts(command)?;
        if has_flag(command, "comma") && option(command, "delimiter").is_some() {
            return Err(StataError::new(
                198,
                "both comma and delimiter() not allowed",
            ));
        }
        let delimiter = if has_flag(command, "comma") {
            ','
        } else {
            single_delimiter(command)
                .map_err(|_| StataError::new(198, "option delimiter() incorrectly specified"))?
                .unwrap_or('\t')
        };
        let options = WriteOptions {
            delimiter,
            header: !has_flag(command, "nonames"),
            use_labels: !has_flag(command, "nolabel"),
            quoting: if has_flag(command, "noquote") {
                Quoting::Never
            } else {
                Quoting::TextAndLabels
            },
            escape_quotes: false,
            display_formats: true,
        };
        let name = with_extension(&file, "out");
        write_file(state, command, context, &spec, &name, &options, false)
    }
}
