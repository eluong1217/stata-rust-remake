use std::cmp::Ordering;

use opendo_data::{compare_strings, Dataset, MissingCode, NumericValue, StorageType, Variable};
use opendo_eval::{evaluate, Column};
use opendo_lang::{Command, Context, Expr, StataError};

use crate::io::{file_name, read_dataset, resolve};
use crate::select::{data_error, eval_error, invalid_syntax, resolve_names, varlist_required};
use crate::state::DataState;
use crate::{Registry, StataCommand};

pub fn register_merge(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Merge));
    registry.register(Box::new(Append));
}

const RESULT_NAMES: [(&str, u8); 5] = [
    ("master", 1),
    ("using", 2),
    ("match", 3),
    ("match_update", 4),
    ("match_conflict", 5),
];

const MERGE_LABELS: [(i32, &str); 3] = [
    (1, "master only (1)"),
    (2, "using only (2)"),
    (3, "matched (3)"),
];

const MERGE_OPTIONS: [(&str, usize); 9] = [
    ("keep", 4),
    ("keepusing", 5),
    ("generate", 3),
    ("nogenerate", 5),
    ("assert", 3),
    ("noreport", 4),
    ("nolabel", 3),
    ("nonotes", 5),
    ("force", 5),
];

const APPEND_OPTIONS: [(&str, usize); 5] = [
    ("keep", 4),
    ("generate", 3),
    ("nolabel", 3),
    ("nonotes", 5),
    ("force", 5),
];

fn column_of(data: &Dataset, name: &str) -> Result<Column, StataError> {
    evaluate(&Expr::Variable(name.to_string()), data).map_err(eval_error)
}

fn missing_number() -> NumericValue {
    NumericValue::missing(MissingCode::SYSTEM)
}

fn take(column: &Column, rows: &[Option<usize>]) -> Column {
    match column {
        Column::Numeric(values) => Column::Numeric(
            rows.iter()
                .map(|row| row.map_or_else(missing_number, |at| values[at]))
                .collect(),
        ),
        Column::Text(values) => Column::Text(
            rows.iter()
                .map(|row| row.map_or_else(String::new, |at| values[at].clone()))
                .collect(),
        ),
    }
}

fn blank(numeric: bool, len: usize) -> Column {
    if numeric {
        Column::Numeric(vec![missing_number(); len])
    } else {
        Column::Text(vec![String::new(); len])
    }
}

fn concat(parts: Vec<Column>, numeric: bool) -> Column {
    let mut numbers = Vec::new();
    let mut texts = Vec::new();
    for part in parts {
        match part {
            Column::Numeric(values) => numbers.extend(values),
            Column::Text(values) => texts.extend(values),
        }
    }
    if numeric {
        Column::Numeric(numbers)
    } else {
        Column::Text(texts)
    }
}

fn size_rank(storage: StorageType) -> u8 {
    match storage {
        StorageType::Byte => 0,
        StorageType::Int => 1,
        _ => 2,
    }
}

fn promoted(left: StorageType, right: StorageType) -> StorageType {
    match (left, right) {
        (StorageType::Str(a), StorageType::Str(b)) => StorageType::Str(a.max(b)),
        (StorageType::StrL, _) | (_, StorageType::StrL) => StorageType::StrL,
        (a, b) if a == b => a,
        (a, b) if a.is_integer() && b.is_integer() => {
            if size_rank(a) >= size_rank(b) {
                a
            } else {
                b
            }
        }
        (StorageType::Float, StorageType::Byte | StorageType::Int)
        | (StorageType::Byte | StorageType::Int, StorageType::Float) => StorageType::Float,
        _ => StorageType::Double,
    }
}

fn copy_variable_meta(target: &mut Dataset, source: &Variable) -> Result<(), StataError> {
    let variable = target.variable_mut(source.name()).map_err(data_error)?;
    variable.set_format(source.format());
    variable.set_label(source.label());
    variable.set_value_label(source.value_label().map(str::to_string));
    for note in source.notes() {
        variable.add_note(note.clone());
    }
    for (key, value) in source.chars() {
        variable.set_char(key.clone(), value.clone());
    }
    Ok(())
}

fn copy_dataset_meta(target: &mut Dataset, source: &Dataset) {
    target.set_label(source.label());
    for note in source.notes() {
        target.add_note(note.clone());
    }
    for (key, value) in source.chars() {
        target.set_char(key.clone(), value.clone());
    }
    for (name, entries) in source.value_labels() {
        target.set_value_label_table(name.clone(), entries.clone());
    }
}

fn copy_missing_tables(target: &mut Dataset, source: &Dataset) {
    for (name, entries) in source.value_labels() {
        if !target.value_labels().contains_key(name) {
            target.set_value_label_table(name.clone(), entries.clone());
        }
    }
}

fn add_column(
    target: &mut Dataset,
    name: &str,
    storage: StorageType,
    column: Column,
) -> Result<(), StataError> {
    let array = column.into_array(storage).map_err(eval_error)?;
    target
        .add_variable(name, storage, array)
        .map_err(data_error)
}

fn canonical_options(command: &Command, allowed: &[(&str, usize)]) -> Result<Command, StataError> {
    let mut command = command.clone();
    for option in &mut command.options {
        let word = option.name.clone();
        let full = allowed.iter().find(|(name, _)| *name == word).or_else(|| {
            allowed
                .iter()
                .find(|(name, min)| word.len() >= *min && name.starts_with(&word))
        });
        match full {
            Some((name, _)) => option.name = (*name).to_string(),
            None => return Err(StataError::new(198, format!("option {word} not allowed"))),
        }
    }
    Ok(command)
}

fn option_argument<'a>(command: &'a Command, name: &str) -> Option<&'a str> {
    command
        .options
        .iter()
        .find(|option| option.name == name)
        .map(|option| option.argument.as_deref().unwrap_or("").trim())
}

fn has_option(command: &Command, name: &str) -> bool {
    command.options.iter().any(|option| option.name == name)
}

fn parse_results(text: &str) -> Result<Vec<u8>, StataError> {
    text.split_whitespace()
        .map(|word| {
            let by_number = word.parse::<u8>().ok().filter(|n| (1..=5).contains(n));
            let by_name = RESULT_NAMES
                .iter()
                .find(|(name, _)| *name == word)
                .or_else(|| {
                    RESULT_NAMES
                        .iter()
                        .find(|(name, _)| word.len() >= 3 && name.starts_with(word))
                })
                .map(|(_, code)| *code);
            by_number.or(by_name).ok_or_else(|| {
                StataError::new(198, format!("{word} not allowed in assert() or keep()"))
            })
        })
        .collect()
}

fn file_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    for character in text.chars() {
        match character {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    words.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn load_using(state: &DataState, text: &str) -> Result<Dataset, StataError> {
    let name = file_name(text)?;
    read_dataset(&resolve(state, &name), &name).map(|(data, _)| data)
}

#[derive(Clone, PartialEq)]
enum KeyValue {
    Number(f64),
    Text(String),
}

fn compare_key(left: &[KeyValue], right: &[KeyValue]) -> Ordering {
    left.iter()
        .zip(right)
        .map(|pair| match pair {
            (KeyValue::Number(a), KeyValue::Number(b)) => a.total_cmp(b),
            (KeyValue::Text(a), KeyValue::Text(b)) => compare_strings(a, b),
            _ => Ordering::Equal,
        })
        .find(|ordering| ordering.is_ne())
        .unwrap_or(Ordering::Equal)
}

fn key_rows(data: &Dataset, keys: &[String]) -> Result<Vec<Vec<KeyValue>>, StataError> {
    let columns: Vec<Column> = keys
        .iter()
        .map(|key| column_of(data, key))
        .collect::<Result<_, _>>()?;
    Ok((0..data.n_obs())
        .map(|row| {
            columns
                .iter()
                .map(|column| match column {
                    Column::Numeric(values) => KeyValue::Number(values[row].to_f64()),
                    Column::Text(values) => KeyValue::Text(values[row].clone()),
                })
                .collect()
        })
        .collect())
}

fn groups(keys: &[Vec<KeyValue>]) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..keys.len()).collect();
    order.sort_by(|&a, &b| compare_key(&keys[a], &keys[b]));
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for row in order {
        match groups.last_mut() {
            Some(group) if keys[group[0]] == keys[row] => group.push(row),
            _ => groups.push(vec![row]),
        }
    }
    groups
}

type Plan = Vec<(Option<usize>, Option<usize>)>;

fn join_plan(
    master_groups: &[Vec<usize>],
    master: &[Vec<KeyValue>],
    using_groups: &[Vec<usize>],
    using: &[Vec<KeyValue>],
) -> Plan {
    let mut plan = Plan::new();
    let (mut m, mut u) = (0, 0);
    while m < master_groups.len() || u < using_groups.len() {
        let order = match (master_groups.get(m), using_groups.get(u)) {
            (Some(left), Some(right)) => compare_key(&master[left[0]], &using[right[0]]),
            (Some(_), None) => Ordering::Less,
            _ => Ordering::Greater,
        };
        match order {
            Ordering::Less => {
                plan.extend(master_groups[m].iter().map(|&row| (Some(row), None)));
                m += 1;
            }
            Ordering::Greater => {
                plan.extend(using_groups[u].iter().map(|&row| (None, Some(row))));
                u += 1;
            }
            Ordering::Equal => {
                for &left in &master_groups[m] {
                    plan.extend(
                        using_groups[u]
                            .iter()
                            .map(|&right| (Some(left), Some(right))),
                    );
                }
                m += 1;
                u += 1;
            }
        }
    }
    plan
}

fn result_code(pair: &(Option<usize>, Option<usize>)) -> u8 {
    match pair {
        (Some(_), None) => 1,
        (None, Some(_)) => 2,
        _ => 3,
    }
}

fn not_unique(keys: &[String], side: &str) -> StataError {
    let (noun, verb) = if keys.len() == 1 {
        ("variable", "does")
    } else {
        ("variables", "do")
    };
    StataError::new(
        459,
        format!(
            "{noun} {} {verb} not uniquely identify observations in the {side} data",
            keys.join(" ")
        ),
    )
}

fn table_row(indent: usize, label: &str, count: &str, suffix: &str) -> String {
    let left = format!("{}{label}", " ".repeat(indent));
    let pad = 45usize.saturating_sub(left.len());
    format!("{left}{count:>pad$}{suffix}")
}

fn report_table(state: &mut DataState, codes: &[u8]) {
    let count = |wanted: u8| codes.iter().filter(|&&code| code == wanted).count();
    let (master, using, matched) = (count(1), count(2), count(3));
    state.print("");
    state.print(&format!("    Result{}# of obs.", " ".repeat(27)));
    state.print(&format!("    {}", "-".repeat(41)));
    state.print(&table_row(
        4,
        "not matched",
        &(master + using).to_string(),
        "",
    ));
    state.print(&table_row(
        8,
        "from master",
        &master.to_string(),
        "  (_merge==1)",
    ));
    state.print(&table_row(
        8,
        "from using",
        &using.to_string(),
        "  (_merge==2)",
    ));
    state.print("");
    state.print(&table_row(
        4,
        "matched",
        &matched.to_string(),
        "  (_merge==3)",
    ));
    state.print(&format!("    {}", "-".repeat(41)));
}

struct Merge;

struct MergeSpec {
    kind: String,
    keys: Vec<String>,
    file: String,
}

fn parse_merge_arguments(command: &Command, master: &Dataset) -> Result<MergeSpec, StataError> {
    let text = command.arguments.trim();
    let (kind, rest) = text
        .split_once(char::is_whitespace)
        .ok_or_else(invalid_syntax)?;
    if !["1:1", "m:1", "1:m"].contains(&kind) {
        return Err(StataError::new(198, format!("merge {kind} not supported")));
    }
    let rest = rest.trim();
    let (key_text, file) = match rest.strip_prefix("using ") {
        Some(file) => ("", file),
        None => rest.split_once(" using ").ok_or_else(invalid_syntax)?,
    };
    if key_text.trim().is_empty() {
        return Err(varlist_required());
    }
    Ok(MergeSpec {
        kind: kind.to_string(),
        keys: resolve_names(key_text, master)?,
        file: file.to_string(),
    })
}

fn check_keys(master: &Dataset, using: &Dataset, keys: &[String]) -> Result<(), StataError> {
    for key in keys {
        let using_variable = using
            .variable(key)
            .map_err(|_| StataError::new(111, format!("variable {key} not found in using data")))?;
        let master_variable = master.variable(key).map_err(data_error)?;
        if master_variable.is_string() != using_variable.is_string() {
            return Err(StataError::new(
                106,
                format!(
                    "key variable {key} is {} in master but {} in using data",
                    master_variable.storage_type(),
                    using_variable.storage_type()
                ),
            ));
        }
    }
    Ok(())
}

fn merge_datasets(
    master: &Dataset,
    using: &Dataset,
    keys: &[String],
    brought: &[String],
    plan: &Plan,
    flag: Option<&str>,
    nolabel: bool,
) -> Result<Dataset, StataError> {
    let master_rows: Vec<Option<usize>> = plan.iter().map(|pair| pair.0).collect();
    let using_rows: Vec<Option<usize>> = plan.iter().map(|pair| pair.1).collect();
    let mut result = Dataset::new();
    for variable in master.variables() {
        let name = variable.name();
        let from_master = take(&column_of(master, name)?, &master_rows);
        if !keys.iter().any(|key| key == name) {
            add_column(&mut result, name, variable.storage_type(), from_master)?;
            continue;
        }
        let using_storage = using.storage_type(name).map_err(data_error)?;
        let from_using = take(&column_of(using, name)?, &using_rows);
        let column = match (from_master, from_using) {
            (Column::Numeric(master), Column::Numeric(using)) => Column::Numeric(
                master
                    .into_iter()
                    .zip(using)
                    .zip(&master_rows)
                    .map(|((m, u), row)| if row.is_some() { m } else { u })
                    .collect(),
            ),
            (Column::Text(master), Column::Text(using)) => Column::Text(
                master
                    .into_iter()
                    .zip(using)
                    .zip(&master_rows)
                    .map(|((m, u), row)| if row.is_some() { m } else { u })
                    .collect(),
            ),
            _ => return Err(StataError::new(109, "type mismatch")),
        };
        add_column(
            &mut result,
            name,
            promoted(variable.storage_type(), using_storage),
            column,
        )?;
    }
    for name in brought {
        let variable = using.variable(name).map_err(data_error)?;
        let column = take(&column_of(using, name)?, &using_rows);
        add_column(&mut result, name, variable.storage_type(), column)?;
    }
    if let Some(flag) = flag {
        let codes = plan
            .iter()
            .map(|pair| NumericValue::from_f64(f64::from(result_code(pair))))
            .collect();
        add_column(&mut result, flag, StorageType::Byte, Column::Numeric(codes))?;
    }
    copy_dataset_meta(&mut result, master);
    for variable in master.variables() {
        copy_variable_meta(&mut result, variable)?;
    }
    for name in brought {
        copy_variable_meta(&mut result, using.variable(name).map_err(data_error)?)?;
    }
    if !nolabel {
        copy_missing_tables(&mut result, using);
    }
    if let Some(flag) = flag {
        let entries = MERGE_LABELS
            .iter()
            .map(|(code, text)| (*code, (*text).to_string()))
            .collect();
        result.set_value_label_table("_merge", entries);
        result
            .variable_mut(flag)
            .map_err(data_error)?
            .set_value_label(Some("_merge".to_string()));
    }
    Ok(result)
}

impl StataCommand<DataState> for Merge {
    fn name(&self) -> &'static str {
        "merge"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "1:1|m:1|1:m varlist using filename [, keepusing(varlist) generate(newvar) nogenerate keep(results) assert(results) noreport nolabel nonotes force]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        let command = canonical_options(command, &MERGE_OPTIONS)?;
        let spec = parse_merge_arguments(&command, &state.data)?;
        let using = load_using(state, &spec.file)?;
        check_keys(&state.data, &using, &spec.keys)?;
        let flag = if has_option(&command, "nogenerate") {
            None
        } else {
            Some(option_argument(&command, "generate").unwrap_or("_merge"))
        };
        if let Some(flag) = flag.filter(|flag| state.data.has_variable(flag)) {
            return Err(StataError::new(
                110,
                format!("variable {flag} already defined"),
            ));
        }
        let wanted = match option_argument(&command, "keepusing") {
            Some(text) => resolve_names(text, &using)?,
            None => using.variable_names().map(str::to_string).collect(),
        };
        let brought: Vec<String> = wanted
            .into_iter()
            .filter(|name| !spec.keys.contains(name) && !state.data.has_variable(name))
            .collect();
        let keep = option_argument(&command, "keep")
            .map(parse_results)
            .transpose()?;
        let assertion = option_argument(&command, "assert")
            .map(parse_results)
            .transpose()?;

        let master_keys = key_rows(&state.data, &spec.keys)?;
        let using_keys = key_rows(&using, &spec.keys)?;
        let master_groups = groups(&master_keys);
        let using_groups = groups(&using_keys);
        let many = |groups: &[Vec<usize>]| groups.iter().any(|group| group.len() > 1);
        if spec.kind.starts_with('1') && many(&master_groups) {
            return Err(not_unique(&spec.keys, "master"));
        }
        if spec.kind.ends_with('1') && many(&using_groups) {
            return Err(not_unique(&spec.keys, "using"));
        }
        let mut plan = join_plan(&master_groups, &master_keys, &using_groups, &using_keys);
        let codes: Vec<u8> = plan.iter().map(result_code).collect();
        if !context.quiet && !has_option(&command, "noreport") {
            report_table(state, &codes);
        }
        if let Some(allowed) = &assertion {
            if codes.iter().any(|code| !allowed.contains(code)) {
                return Err(StataError::new(9, "merge: assertion is false"));
            }
        }
        if let Some(kept) = &keep {
            plan.retain(|pair| kept.contains(&result_code(pair)));
        }
        let result = merge_datasets(
            &state.data,
            &using,
            &spec.keys,
            &brought,
            &plan,
            flag,
            has_option(&command, "nolabel"),
        )?;
        state.data = result;
        let key_names: Vec<&str> = spec.keys.iter().map(String::as_str).collect();
        state.data.set_sorted_by(&key_names).map_err(data_error)?;
        state.changed = true;
        Ok(())
    }
}

struct Append;

struct Origin<'a> {
    numeric: bool,
    source: &'a Variable,
}

fn append_names(master: &Dataset, usings: &[Dataset], keep: Option<&[String]>) -> Vec<String> {
    let mut names: Vec<String> = master.variable_names().map(str::to_string).collect();
    for using in usings {
        for name in using.variable_names() {
            let allowed = keep.map_or(true, |keep| keep.iter().any(|k| k == name));
            if allowed && !names.iter().any(|seen| seen == name) {
                names.push(name.to_string());
            }
        }
    }
    names
}

fn origin<'a>(name: &str, master: &'a Dataset, usings: &'a [Dataset]) -> Option<Origin<'a>> {
    std::iter::once(master)
        .chain(usings)
        .find_map(|data| data.variable(name).ok())
        .map(|source| Origin {
            numeric: source.is_numeric(),
            source,
        })
}

fn append_variable(
    name: &str,
    master: &Dataset,
    usings: &[Dataset],
    force: bool,
) -> Result<(Column, StorageType), StataError> {
    let first = origin(name, master, usings).ok_or_else(invalid_syntax)?;
    let mut storage: Option<StorageType> = None;
    let mut parts = Vec::new();
    for data in std::iter::once(master).chain(usings) {
        match data.variable(name) {
            Ok(variable) if variable.is_numeric() == first.numeric => {
                let own = variable.storage_type();
                storage = Some(storage.map_or(own, |seen| promoted(seen, own)));
                parts.push(column_of(data, name)?);
            }
            Ok(variable) if !force => {
                return Err(StataError::new(
                    106,
                    format!(
                        "variable {name} is {} in master but {} in using data",
                        first.source.storage_type(),
                        variable.storage_type()
                    ),
                ));
            }
            _ => parts.push(blank(first.numeric, data.n_obs())),
        }
    }
    let storage = storage.unwrap_or_else(|| first.source.storage_type());
    Ok((concat(parts, first.numeric), storage))
}

impl StataCommand<DataState> for Append {
    fn name(&self) -> &'static str {
        "append"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "using filename [filename ...] [, keep(varlist) generate(newvar) nolabel nonotes force]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        let command = canonical_options(command, &APPEND_OPTIONS)?;
        let files = command
            .arguments
            .trim()
            .strip_prefix("using")
            .map(file_words)
            .filter(|files| !files.is_empty())
            .ok_or_else(|| StataError::new(100, "using required"))?;
        let flag = option_argument(&command, "generate");
        if let Some(flag) = flag.filter(|flag| state.data.has_variable(flag)) {
            return Err(StataError::new(
                110,
                format!("variable {flag} already defined"),
            ));
        }
        let usings: Vec<Dataset> = files
            .iter()
            .map(|file| load_using(state, file))
            .collect::<Result<_, _>>()?;
        let keep = match option_argument(&command, "keep") {
            Some(text) => {
                let mut wanted = Vec::new();
                for using in &usings {
                    for name in resolve_names(text, using)? {
                        if !wanted.contains(&name) {
                            wanted.push(name);
                        }
                    }
                }
                Some(wanted)
            }
            None => None,
        };
        let force = has_option(&command, "force");
        let names = append_names(&state.data, &usings, keep.as_deref());
        let mut result = Dataset::new();
        for name in &names {
            let (column, storage) = append_variable(name, &state.data, &usings, force)?;
            add_column(&mut result, name, storage, column)?;
        }
        copy_dataset_meta(&mut result, &state.data);
        for name in &names {
            if let Some(found) = origin(name, &state.data, &usings) {
                copy_variable_meta(&mut result, found.source)?;
            }
        }
        if !has_option(&command, "nolabel") {
            for using in &usings {
                copy_missing_tables(&mut result, using);
            }
        }
        if let Some(flag) = flag {
            let sizes =
                std::iter::once(state.data.n_obs()).chain(usings.iter().map(Dataset::n_obs));
            let marks = sizes
                .enumerate()
                .flat_map(|(index, size)| {
                    std::iter::repeat(NumericValue::from_f64(index as f64)).take(size)
                })
                .collect();
            add_column(&mut result, flag, StorageType::Byte, Column::Numeric(marks))?;
        }
        state.data = result;
        state.changed = true;
        Ok(())
    }
}
