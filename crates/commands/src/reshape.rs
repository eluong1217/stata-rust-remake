use std::collections::HashSet;

use opendo_data::{
    compare_strings, sort_order, Dataset, MissingCode, NumericValue, StorageType, Variable,
};
use opendo_eval::{evaluate, Column};
use opendo_lang::{Command, Context, Expr, StataError};

use crate::select::{
    data_error, eval_error, has_row_selection, invalid_syntax, option, reject_options,
    resolve_names,
};
use crate::state::DataState;
use crate::{Registry, StataCommand};

pub fn register_reshape(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Reshape));
}

const LEFT_WIDTH: usize = 39;
const RULE_WIDTH: usize = 77;

struct Spec {
    i: Vec<String>,
    j: String,
    string: bool,
    stubs: Vec<String>,
}

struct Out {
    name: String,
    column: Column,
    storage: StorageType,
    source: Option<Variable>,
}

struct Summary {
    from: &'static str,
    to: &'static str,
    obs: (usize, usize),
    vars: (usize, usize),
    j_values: Vec<String>,
    j_name: String,
    xij: Vec<(String, String)>,
}

fn not_unique(message: String) -> StataError {
    StataError::new(9, message)
}

fn type_mismatch() -> StataError {
    StataError::new(109, "type mismatch")
}

fn column_of(data: &Dataset, name: &str) -> Result<Column, StataError> {
    evaluate(&Expr::Variable(name.to_string()), data).map_err(eval_error)
}

fn cell_key(column: &Column, row: usize) -> String {
    match column {
        Column::Numeric(values) => values[row].to_f64().to_bits().to_string(),
        Column::Text(values) => values[row].clone(),
    }
}

fn row_key(columns: &[Column], row: usize) -> String {
    columns
        .iter()
        .map(|column| cell_key(column, row))
        .collect::<Vec<_>>()
        .join("\u{1}")
}

fn pick_cells(column: &Column, rows: &[Option<usize>]) -> Column {
    match column {
        Column::Numeric(values) => Column::Numeric(
            rows.iter()
                .map(|row| row.map_or(NumericValue::missing(MissingCode::SYSTEM), |r| values[r]))
                .collect(),
        ),
        Column::Text(values) => Column::Text(
            rows.iter()
                .map(|row| row.map_or_else(String::new, |r| values[r].clone()))
                .collect(),
        ),
    }
}

fn widest(types: &[StorageType]) -> StorageType {
    const ORDER: [StorageType; 5] = [
        StorageType::Byte,
        StorageType::Int,
        StorageType::Long,
        StorageType::Float,
        StorageType::Double,
    ];
    if types.contains(&StorageType::StrL) {
        return StorageType::StrL;
    }
    let widths = types.iter().filter_map(|ty| match ty {
        StorageType::Str(width) => Some(*width),
        _ => None,
    });
    if let Some(width) = widths.max() {
        return StorageType::Str(width);
    }
    types
        .iter()
        .max_by_key(|ty| ORDER.iter().position(|candidate| candidate == *ty))
        .copied()
        .unwrap_or(StorageType::Float)
}

fn j_storage(texts: &[String], string: bool) -> StorageType {
    if !string {
        return StorageType::Float;
    }
    let width = texts.iter().map(String::len).max().unwrap_or(1).max(1);
    StorageType::Str(u16::try_from(width).unwrap_or(2045))
}

fn sort_j_values(values: &mut Vec<String>, string: bool) {
    values.sort();
    values.dedup();
    if string {
        values.sort_by(|a, b| compare_strings(a, b));
    } else {
        values.sort_by(|a, b| {
            let left: f64 = a.parse().unwrap_or(f64::MAX);
            let right: f64 = b.parse().unwrap_or(f64::MAX);
            left.total_cmp(&right)
        });
    }
}

fn stub_match(stub: &str, name: &str, string: bool) -> Option<String> {
    let (prefix, suffix) = stub.split_once('@').unwrap_or((stub, ""));
    let middle = name.strip_prefix(prefix)?.strip_suffix(suffix)?;
    let valid = !middle.is_empty() && (string || middle.bytes().all(|b| b.is_ascii_digit()));
    valid.then(|| middle.to_string())
}

fn wide_name(stub: &str, j: &str) -> String {
    if stub.contains('@') {
        stub.replace('@', j)
    } else {
        format!("{stub}{j}")
    }
}

fn number_text(value: NumericValue) -> Option<String> {
    let number = value.as_number()?;
    Some(if number.fract() == 0.0 {
        format!("{number:.0}")
    } else {
        format!("{number}")
    })
}

fn parse_spec(command: &Command, data: &Dataset) -> Result<(String, Spec), StataError> {
    if has_row_selection(command) {
        return Err(invalid_syntax());
    }
    reject_options(command, &["i", "j", "string"])?;
    let mut words = command.arguments.split_whitespace();
    let direction = words.next().ok_or_else(invalid_syntax)?.to_string();
    let stubs: Vec<String> = words.map(str::to_string).collect();
    if stubs.is_empty() {
        return Err(StataError::new(100, "varlist required"));
    }
    let i_text = option(command, "i")
        .and_then(|argument| argument.as_deref())
        .ok_or_else(|| StataError::new(100, "option i() required"))?;
    let j_text = option(command, "j")
        .and_then(|argument| argument.as_deref())
        .ok_or_else(|| StataError::new(100, "option j() required"))?;
    let mut j_words = j_text.split_whitespace();
    let j = match (j_words.next(), j_words.next()) {
        (Some(name), None) => name.to_string(),
        _ => return Err(invalid_syntax()),
    };
    let spec = Spec {
        i: resolve_names(i_text, data)?,
        j,
        string: option(command, "string").is_some(),
        stubs,
    };
    Ok((direction, spec))
}

struct Reshape;

impl StataCommand<DataState> for Reshape {
    fn name(&self) -> &'static str {
        "reshape"
    }
    fn min_abbrev(&self) -> usize {
        4
    }
    fn syntax(&self) -> &'static str {
        "long|wide stubnames, i(varlist) j(varname) [string]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        let (direction, spec) = parse_spec(command, &state.data)?;
        let (data, summary) = match direction.as_str() {
            "long" => to_long(&state.data, &spec)?,
            "wide" => to_wide(&state.data, &spec)?,
            _ => return Err(invalid_syntax()),
        };
        state.data = data;
        state.changed = true;
        if !context.quiet {
            print_summary(state, &summary);
        }
        Ok(())
    }
}

fn assemble(old: &Dataset, outs: Vec<Out>, sorted_by: &[String]) -> Result<Dataset, StataError> {
    let mut data = Dataset::new();
    for out in outs {
        let array = out.column.into_array(out.storage).map_err(eval_error)?;
        data.add_variable(&out.name, out.storage, array)
            .map_err(data_error)?;
        if let Some(source) = out.source {
            let variable = data.variable_mut(&out.name).map_err(data_error)?;
            variable.set_format(source.format());
            variable.set_label(source.label());
            variable.set_value_label(source.value_label().map(str::to_string));
        }
    }
    data.set_label(old.label());
    for note in old.notes() {
        data.add_note(note.clone());
    }
    for (key, value) in old.chars() {
        data.set_char(key.clone(), value.clone());
    }
    for (name, entries) in old.value_labels() {
        data.set_value_label_table(name.clone(), entries.clone());
    }
    let keys: Vec<&str> = sorted_by.iter().map(String::as_str).collect();
    data.set_sorted_by(&keys).map_err(data_error)?;
    Ok(data)
}

fn kept_out(
    data: &Dataset,
    name: &str,
    column: &Column,
    rows: &[Option<usize>],
) -> Result<Out, StataError> {
    Ok(Out {
        name: name.to_string(),
        column: pick_cells(column, rows),
        storage: data.storage_type(name).map_err(data_error)?,
        source: data.variable(name).ok().cloned(),
    })
}

fn i_columns(data: &Dataset, spec: &Spec) -> Result<Vec<Column>, StataError> {
    spec.i.iter().map(|name| column_of(data, name)).collect()
}

fn sorted_rows(data: &Dataset, spec: &Spec) -> Result<Vec<usize>, StataError> {
    let keys: Vec<&str> = spec.i.iter().map(String::as_str).collect();
    sort_order(data, &keys).map_err(data_error)
}

fn long_stub(
    data: &Dataset,
    stub: &str,
    matches: &[(String, String)],
    j_values: &[String],
    picks: &[(usize, usize)],
) -> Result<(Out, (String, String)), StataError> {
    let mut sources: Vec<Option<Column>> = vec![None; j_values.len()];
    let mut types = Vec::new();
    let mut first_source = None;
    let mut used = Vec::new();
    for (j_text, name) in matches {
        if let Some(index) = j_values.iter().position(|value| value == j_text) {
            sources[index] = Some(column_of(data, name)?);
            types.push(data.storage_type(name).map_err(data_error)?);
            first_source.get_or_insert_with(|| data.variable(name).ok().cloned());
            used.push((index, name.clone()));
        }
    }
    let numeric = types.iter().all(|ty| ty.is_numeric());
    if !numeric && !types.iter().all(|ty| ty.is_string()) {
        return Err(type_mismatch());
    }
    let column = if numeric {
        Column::Numeric(
            picks
                .iter()
                .map(|&(row, j)| match &sources[j] {
                    Some(Column::Numeric(values)) => values[row],
                    _ => NumericValue::missing(MissingCode::SYSTEM),
                })
                .collect(),
        )
    } else {
        Column::Text(
            picks
                .iter()
                .map(|&(row, j)| match &sources[j] {
                    Some(Column::Text(values)) => values[row].clone(),
                    _ => String::new(),
                })
                .collect(),
        )
    };
    used.sort();
    let name = stub.replace('@', "");
    let listed = used
        .into_iter()
        .map(|(_, name)| name)
        .collect::<Vec<_>>()
        .join(" ");
    let out = Out {
        name: name.clone(),
        column,
        storage: widest(&types),
        source: first_source.flatten(),
    };
    Ok((out, (listed, name)))
}

fn to_long(data: &Dataset, spec: &Spec) -> Result<(Dataset, Summary), StataError> {
    if data.has_variable(&spec.j) {
        return Err(StataError::new(
            110,
            format!("variable {} already defined", spec.j),
        ));
    }
    let names: Vec<&str> = data.variable_names().collect();
    let candidates: Vec<&str> = names
        .iter()
        .copied()
        .filter(|name| !spec.i.iter().any(|i| i == name))
        .collect();
    let mut j_values: Vec<String> = Vec::new();
    let mut found: Vec<Vec<(String, String)>> = Vec::new();
    for stub in &spec.stubs {
        let matches: Vec<(String, String)> = candidates
            .iter()
            .filter_map(|name| {
                stub_match(stub, name, spec.string).map(|j| (j, (*name).to_string()))
            })
            .collect();
        if matches.is_empty() {
            return Err(StataError::new(111, format!("variable {stub}* not found")));
        }
        j_values.extend(matches.iter().map(|(j, _)| j.clone()));
        found.push(matches);
    }
    sort_j_values(&mut j_values, spec.string);

    let order = sorted_rows(data, spec)?;
    let keys = i_columns(data, spec)?;
    for pair in order.windows(2) {
        if row_key(&keys, pair[0]) == row_key(&keys, pair[1]) {
            return Err(not_unique(format!(
                "variable {} does not uniquely identify the observations",
                spec.i.join(" ")
            )));
        }
    }

    let picks: Vec<(usize, usize)> = order
        .iter()
        .flat_map(|&row| (0..j_values.len()).map(move |j| (row, j)))
        .collect();
    let row_picks: Vec<Option<usize>> = picks.iter().map(|&(row, _)| Some(row)).collect();

    let xij: HashSet<&str> = found
        .iter()
        .flatten()
        .map(|(_, name)| name.as_str())
        .collect();
    let mut outs: Vec<Out> = Vec::new();
    for (name, column) in spec.i.iter().zip(&keys) {
        outs.push(kept_out(data, name, column, &row_picks)?);
    }
    let j_column = if spec.string {
        Column::Text(picks.iter().map(|&(_, j)| j_values[j].clone()).collect())
    } else {
        Column::Numeric(
            picks
                .iter()
                .map(|&(_, j)| NumericValue::from_f64(j_values[j].parse().unwrap_or(f64::NAN)))
                .collect(),
        )
    };
    outs.push(Out {
        name: spec.j.clone(),
        column: j_column,
        storage: j_storage(&j_values, spec.string),
        source: None,
    });
    for &name in &names {
        let is_i = spec.i.iter().any(|i| i == name);
        if !is_i && !xij.contains(name) {
            outs.push(kept_out(data, name, &column_of(data, name)?, &row_picks)?);
        }
    }
    let mut summary_xij = Vec::new();
    for (stub, matches) in spec.stubs.iter().zip(&found) {
        let (out, line) = long_stub(data, stub, matches, &j_values, &picks)?;
        outs.push(out);
        summary_xij.push(line);
    }

    let mut sorted_by = spec.i.clone();
    sorted_by.push(spec.j.clone());
    let summary = Summary {
        from: "wide",
        to: "long",
        obs: (data.n_obs(), picks.len()),
        vars: (data.n_vars(), outs.len()),
        j_values,
        j_name: spec.j.clone(),
        xij: summary_xij,
    };
    Ok((assemble(data, outs, &sorted_by)?, summary))
}

fn groups_by_i(data: &Dataset, spec: &Spec) -> Result<Vec<Vec<usize>>, StataError> {
    let keys = i_columns(data, spec)?;
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut previous: Option<String> = None;
    for row in sorted_rows(data, spec)? {
        let key = row_key(&keys, row);
        match groups.last_mut() {
            Some(group) if previous.as_ref() == Some(&key) => group.push(row),
            _ => groups.push(vec![row]),
        }
        previous = Some(key);
    }
    Ok(groups)
}

fn to_wide(data: &Dataset, spec: &Spec) -> Result<(Dataset, Summary), StataError> {
    let j_column = column_of(data, &spec.j)?;
    let j_texts = j_texts(&j_column, &spec.j, spec.string)?;
    let mut j_values = j_texts.clone();
    sort_j_values(&mut j_values, spec.string);

    for stub in &spec.stubs {
        let variable = stub.replace('@', "");
        if !data.has_variable(&variable) {
            return Err(StataError::new(
                111,
                format!("variable {variable} not found"),
            ));
        }
    }
    let groups = groups_by_i(data, spec)?;
    for group in &groups {
        let mut seen = HashSet::new();
        if !group.iter().all(|&row| seen.insert(&j_texts[row])) {
            return Err(not_unique(format!(
                "values of variable {} not unique within {}",
                spec.j,
                spec.i.join(" ")
            )));
        }
    }

    let first_rows: Vec<Option<usize>> = groups.iter().map(|group| Some(group[0])).collect();
    let mut outs: Vec<Out> = Vec::new();
    let mut others: Vec<Out> = Vec::new();
    for name in data.variable_names() {
        if name == spec.j || spec.stubs.iter().any(|stub| stub.replace('@', "") == name) {
            continue;
        }
        let column = column_of(data, name)?;
        if !spec.i.iter().any(|i| i == name) {
            for group in &groups {
                let first = cell_key(&column, group[0]);
                if group.iter().any(|&row| cell_key(&column, row) != first) {
                    return Err(not_unique(format!(
                        "variable {name} not constant within {}",
                        spec.i.join(" ")
                    )));
                }
            }
        }
        let out = kept_out(data, name, &column, &first_rows)?;
        if spec.i.iter().any(|i| i == name) {
            outs.push(out);
        } else {
            others.push(out);
        }
    }
    let mut summary_xij = Vec::new();
    for stub in &spec.stubs {
        let column = column_of(data, &stub.replace('@', ""))?;
        let mut names = Vec::new();
        for j in &j_values {
            let rows: Vec<Option<usize>> = groups
                .iter()
                .map(|group| group.iter().copied().find(|&row| &j_texts[row] == j))
                .collect();
            let mut out = kept_out(data, &stub.replace('@', ""), &column, &rows)?;
            out.name = wide_name(stub, j);
            names.push(out.name.clone());
            outs.push(out);
        }
        summary_xij.push((stub.replace('@', ""), names.join(" ")));
    }
    outs.extend(others);
    let summary = Summary {
        from: "long",
        to: "wide",
        obs: (data.n_obs(), groups.len()),
        vars: (data.n_vars(), outs.len()),
        j_values,
        j_name: spec.j.clone(),
        xij: summary_xij,
    };
    Ok((assemble(data, outs, &spec.i)?, summary))
}

fn j_texts(column: &Column, name: &str, string: bool) -> Result<Vec<String>, StataError> {
    let missing = || StataError::new(498, format!("variable {name} contains missing values"));
    match (column, string) {
        (Column::Numeric(values), false) => values
            .iter()
            .map(|&value| number_text(value).ok_or_else(missing))
            .collect(),
        (Column::Text(values), true) => values
            .iter()
            .map(|value| {
                if value.is_empty() {
                    Err(missing())
                } else {
                    Ok(value.clone())
                }
            })
            .collect(),
        _ => Err(type_mismatch()),
    }
}

fn table_row(label: &str, left: &str, right: &str) -> String {
    let width = LEFT_WIDTH.saturating_sub(label.len());
    format!("{label}{left:>width$}   ->   {right}")
}

fn count_row(label: &str, counts: (usize, usize)) -> String {
    table_row(label, &counts.0.to_string(), &format!("{:>5}", counts.1))
}

fn print_summary(state: &mut DataState, summary: &Summary) {
    let rule = "-".repeat(RULE_WIDTH);
    state.print(&format!("(note: j = {})", summary.j_values.join(" ")));
    state.print("");
    state.print(&table_row("Data", summary.from, summary.to));
    state.print(&rule);
    state.print(&count_row("Number of obs.", summary.obs));
    state.print(&count_row("Number of variables", summary.vars));
    let label = format!("j variable ({} values)", summary.j_values.len());
    let (left, right) = if summary.to == "long" {
        ("", summary.j_name.as_str())
    } else {
        (summary.j_name.as_str(), "(dropped)")
    };
    state.print(&table_row(&label, left, right));
    state.print("xij variables:");
    for (left, right) in &summary.xij {
        state.print(&table_row("", left, right));
    }
    state.print(&rule);
}
