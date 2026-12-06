use std::sync::Arc;

use arrow_array::{Array, ArrayRef, LargeStringArray, StringArray};
use opendo_dta::{
    ByteOrder, Characteristic, DtaFile, Missing, Release, Value, ValueLabelTable, VarType,
    Variable as DtaVariable,
};

use crate::dataset::Dataset;
use crate::io_error::IoError;
use crate::missing::{numeric_array, MissingCode, NumericColumn, NumericValue};
use crate::storage::StorageType;

const DATASET_OWNER: &str = "_dta";

pub fn dataset_from_dta(dta: &DtaFile) -> Result<Dataset, IoError> {
    let mut dataset = Dataset::with_observations(dta.rows.len());
    dataset.set_label(&dta.dataset_label);
    for (index, variable) in dta.variables.iter().enumerate() {
        let storage = storage_type(variable.var_type)?;
        let column = column_from_rows(dta, index, storage)?;
        dataset.add_variable(&variable.name, storage, column)?;
        let target = dataset.variable_mut(&variable.name)?;
        target.set_format(&variable.format);
        target.set_label(&variable.label);
        let value_label = &variable.value_label;
        target.set_value_label((!value_label.is_empty()).then(|| value_label.clone()));
    }
    for table in &dta.value_labels {
        let entries = table.entries.iter().cloned().collect();
        dataset.set_value_label_table(&table.name, entries);
    }
    for item in &dta.characteristics {
        if is_note_item(&item.name) {
            if item.name == "note0" {
                continue;
            }
            if item.variable == DATASET_OWNER {
                dataset.add_note(&item.text);
            } else {
                dataset.variable_mut(&item.variable)?.add_note(&item.text);
            }
        } else if item.variable == DATASET_OWNER {
            dataset.set_char(&item.name, &item.text);
        } else {
            let owner = dataset.variable_mut(&item.variable)?;
            owner.set_char(&item.name, &item.text);
        }
    }
    let keys: Vec<&str> = dta
        .sort_order
        .iter()
        .filter_map(|&index| dta.variables.get(index))
        .map(|variable| variable.name.as_str())
        .collect();
    dataset.set_sorted_by(&keys)?;
    Ok(dataset)
}

pub fn dataset_to_dta(dataset: &Dataset, release: Release) -> Result<DtaFile, IoError> {
    let mut variables = Vec::new();
    let mut columns = Vec::new();
    for variable in dataset.variables() {
        let storage = variable.storage_type();
        variables.push(DtaVariable {
            name: variable.name().to_string(),
            var_type: var_type(storage),
            format: variable.format().to_string(),
            value_label: variable.value_label().unwrap_or("").to_string(),
            label: variable.label().to_string(),
        });
        columns.push(column_values(dataset, variable.name(), storage)?.into_iter());
    }
    let rows = (0..dataset.n_obs())
        .map(|_| columns.iter_mut().filter_map(Iterator::next).collect())
        .collect();
    let sort_order = dataset
        .sorted_by()
        .iter()
        .filter_map(|key| dataset.position(key))
        .collect();
    let value_labels = dataset
        .value_labels()
        .iter()
        .map(|(name, entries)| ValueLabelTable {
            name: name.clone(),
            entries: entries
                .iter()
                .map(|(code, text)| (*code, text.clone()))
                .collect(),
        })
        .collect();
    Ok(DtaFile {
        release,
        byte_order: ByteOrder::Lsf,
        dataset_label: dataset.label().to_string(),
        timestamp: String::new(),
        variables,
        sort_order,
        characteristics: characteristics(dataset),
        rows,
        value_labels,
    })
}

fn is_note_item(name: &str) -> bool {
    name.strip_prefix("note")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

fn storage_type(var_type: VarType) -> Result<StorageType, IoError> {
    Ok(match var_type {
        VarType::Byte => StorageType::Byte,
        VarType::Int => StorageType::Int,
        VarType::Long => StorageType::Long,
        VarType::Float => StorageType::Float,
        VarType::Double => StorageType::Double,
        VarType::Str(len) => StorageType::fixed_str(len)?,
        VarType::StrL => StorageType::StrL,
    })
}

fn var_type(storage: StorageType) -> VarType {
    match storage {
        StorageType::Byte => VarType::Byte,
        StorageType::Int => VarType::Int,
        StorageType::Long => VarType::Long,
        StorageType::Float => VarType::Float,
        StorageType::Double => VarType::Double,
        StorageType::Str(len) => VarType::Str(len),
        StorageType::StrL => VarType::StrL,
    }
}

fn column_from_rows(
    dta: &DtaFile,
    index: usize,
    storage: StorageType,
) -> Result<ArrayRef, IoError> {
    let name = &dta.variables[index].name;
    let bad_cell = |observation| IoError::Cell {
        variable: name.clone(),
        observation,
    };
    let cells = dta
        .rows
        .iter()
        .enumerate()
        .map(|(row, values)| values.get(index).ok_or_else(|| bad_cell(row)));
    if storage.is_numeric() {
        let values = cells
            .enumerate()
            .map(|(row, cell)| numeric_value(cell?).ok_or_else(|| bad_cell(row)))
            .collect::<Result<Vec<_>, _>>()?;
        return Ok(numeric_array(storage, &values)?);
    }
    let texts = cells
        .enumerate()
        .map(|(row, cell)| match cell? {
            Value::Str(text) => Ok(text.as_str()),
            Value::Binary(_) => Err(IoError::BinaryStrL(name.clone())),
            _ => Err(bad_cell(row)),
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(match storage {
        StorageType::StrL => Arc::new(LargeStringArray::from(texts)),
        _ => Arc::new(StringArray::from(texts)),
    })
}

fn numeric_value(value: &Value) -> Option<NumericValue> {
    match value {
        Value::Number(number) => Some(NumericValue::from_f64(*number)),
        Value::Missing(Missing::System) => Some(NumericValue::missing(MissingCode::SYSTEM)),
        Value::Missing(Missing::Extended(letter)) => {
            MissingCode::from_letter(*letter).map(NumericValue::missing)
        }
        _ => None,
    }
}

fn column_values(
    dataset: &Dataset,
    name: &str,
    storage: StorageType,
) -> Result<Vec<Value>, IoError> {
    let column = dataset.column(name)?;
    if storage.is_numeric() {
        let numbers = NumericColumn::new(column.as_ref()).ok_or(IoError::Cell {
            variable: name.to_string(),
            observation: 0,
        })?;
        return Ok(numbers.values().map(dta_value).collect());
    }
    let texts: Vec<&str> = if let Some(array) = column.as_any().downcast_ref::<StringArray>() {
        array.iter().map(|text| text.unwrap_or("")).collect()
    } else if let Some(array) = column.as_any().downcast_ref::<LargeStringArray>() {
        array.iter().map(|text| text.unwrap_or("")).collect()
    } else {
        Vec::new()
    };
    Ok(texts
        .into_iter()
        .map(|text| Value::Str(text.to_string()))
        .collect())
}

fn dta_value(value: NumericValue) -> Value {
    match value.missing_code() {
        Some(code) => Value::Missing(match code.letter() {
            Some(letter) => Missing::Extended(letter),
            None => Missing::System,
        }),
        None => Value::Number(value.to_f64()),
    }
}

fn characteristics(dataset: &Dataset) -> Vec<Characteristic> {
    let mut owners = vec![(DATASET_OWNER, dataset.notes(), dataset.chars())];
    owners.extend(
        dataset
            .variables()
            .iter()
            .map(|variable| (variable.name(), variable.notes(), variable.chars())),
    );
    let mut found = Vec::new();
    for (owner, notes, chars) in owners {
        let mut push = |name: &str, text: &str| {
            found.push(Characteristic {
                variable: owner.to_string(),
                name: name.to_string(),
                text: text.to_string(),
            });
        };
        if !notes.is_empty() {
            push("note0", &notes.len().to_string());
        }
        for (index, note) in notes.iter().enumerate() {
            push(&format!("note{}", index + 1), note);
        }
        for (name, text) in chars {
            push(name, text);
        }
    }
    found
}
