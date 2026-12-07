use arrow_array::{Array, LargeStringArray, StringArray};
use opendo_commands::{resolve_names, selected_rows, DataState, Matrix, ReturnStore, Value};
use opendo_data::{Dataset, NumericColumn, NumericValue};
use opendo_estimate::EStore;
use opendo_lang::Command;
use serde_json::{json, Map, Value as Json};

pub const DEFAULT_ROW_CAP: usize = 100;

fn number_json(value: NumericValue) -> Json {
    value.as_number().map_or(Json::Null, |number| json!(number))
}

fn missing_code(value: NumericValue) -> String {
    match value.missing_code().and_then(|code| code.letter()) {
        Some(letter) => format!(".{letter}"),
        None => ".".to_string(),
    }
}

fn value_json(value: &Value) -> Json {
    match value {
        Value::Number(number) => number_json(*number),
        Value::Text(text) => json!(text),
    }
}

fn matrix_json(matrix: &Matrix) -> Json {
    let rows: Vec<Vec<Json>> = matrix
        .cells
        .chunks(matrix.cols.max(1))
        .map(|row| {
            row.iter()
                .map(|&cell| number_json(NumericValue::from_f64(cell)))
                .collect()
        })
        .collect();
    json!({"rows": matrix.row_names, "columns": matrix.col_names, "values": rows})
}

fn store_json(store: &ReturnStore) -> Json {
    let scalars: Map<String, Json> = store
        .scalars
        .iter()
        .map(|(name, value)| (name.clone(), value_json(value)))
        .collect();
    let macros: Map<String, Json> = store
        .macros
        .iter()
        .map(|(name, value)| (name.clone(), json!(value)))
        .collect();
    let matrices: Map<String, Json> = store
        .matrices
        .iter()
        .map(|(name, matrix)| (name.clone(), matrix_json(matrix)))
        .collect();
    json!({"scalars": scalars, "macros": macros, "matrices": matrices})
}

fn estimates_json(state: &DataState) -> Json {
    let mut e = store_json(&state.results.e);
    let Some(store) = state
        .estimates
        .as_ref()
        .and_then(|boxed| boxed.downcast_ref::<EStore>())
    else {
        return e;
    };
    for (name, value) in &store.scalars {
        e["scalars"][name] = number_json(NumericValue::from_f64(*value));
    }
    for (name, value) in &store.macros {
        e["macros"][name] = json!(value);
    }
    let count = store.names.len();
    let b = Matrix {
        rows: 1,
        cols: count,
        cells: store.b.clone(),
        row_names: vec!["y1".to_string()],
        col_names: store.names.clone(),
    };
    let v = Matrix {
        rows: count,
        cols: count,
        cells: store.v.concat(),
        row_names: store.names.clone(),
        col_names: store.names.clone(),
    };
    e["matrices"]["b"] = matrix_json(&b);
    e["matrices"]["V"] = matrix_json(&v);
    e
}

fn dataset_json(state: &DataState) -> Json {
    let variables: Vec<Json> = state
        .data
        .variables()
        .iter()
        .map(|variable| {
            json!({
                "name": variable.name(),
                "type": variable.storage_type().to_string(),
                "format": variable.format(),
                "value_label": variable.value_label(),
                "label": variable.label(),
            })
        })
        .collect();
    json!({
        "N": state.data.n_obs(),
        "variables": variables,
        "sorted_by": state.data.sorted_by(),
        "changed": state.changed,
    })
}

pub fn results_json(state: &DataState, rc: i32) -> Json {
    json!({
        "rc": rc,
        "r": store_json(&state.results.r),
        "e": estimates_json(state),
        "dataset": dataset_json(state),
    })
}

fn string_at(array: &dyn Array, row: usize) -> Option<String> {
    if let Some(array) = array.as_any().downcast_ref::<StringArray>() {
        return Some(array.value(row).to_string());
    }
    let array = array.as_any().downcast_ref::<LargeStringArray>()?;
    Some(array.value(row).to_string())
}

fn cell(data: &Dataset, name: &str, row: usize, missing: &mut Vec<Json>) -> Json {
    let Ok(column) = data.column(name) else {
        return Json::Null;
    };
    if let Some(text) = string_at(column.as_ref(), row) {
        return json!(text);
    }
    let Some(numbers) = NumericColumn::new(column.as_ref()) else {
        return Json::Null;
    };
    let value = numbers.value(row);
    if value.is_missing() {
        missing.push(json!({"obs": row + 1, "variable": name, "code": missing_code(value)}));
    }
    number_json(value)
}

pub fn data_json(
    data: &Dataset,
    varlist: Option<&str>,
    if_exp: Option<&str>,
    in_range: Option<&str>,
    cap: usize,
) -> Result<Json, (i32, String)> {
    let names = match varlist.filter(|text| !text.trim().is_empty()) {
        Some(text) => resolve_names(text, data),
        None => Ok(data.variable_names().map(str::to_string).collect()),
    }
    .map_err(|error| (error.rc, error.message))?;
    let command = Command {
        if_exp: if_exp.map(str::to_string),
        in_range: in_range.map(str::to_string),
        ..Command::default()
    };
    let selected = selected_rows(&command, data).map_err(|error| (error.rc, error.message))?;
    let matched = selected.iter().filter(|&&keep| keep).count();
    let mut missing = Vec::new();
    let mut observations = Vec::new();
    let mut rows = Vec::new();
    for row in selected
        .iter()
        .enumerate()
        .filter_map(|(row, &keep)| keep.then_some(row))
        .take(cap)
    {
        observations.push(row + 1);
        rows.push(
            names
                .iter()
                .map(|name| cell(data, name, row, &mut missing))
                .collect::<Vec<_>>(),
        );
    }
    Ok(json!({
        "variables": names,
        "obs": observations,
        "rows": rows,
        "missing": missing,
        "matched": matched,
        "truncated": matched > rows.len(),
    }))
}
