use std::collections::HashSet;
use std::io::{Read, Write};
use std::sync::Arc;

use arrow_array::{Array, ArrayRef, LargeStringArray, StringArray};

use crate::dataset::Dataset;
use crate::io_error::IoError;
use crate::missing::{numeric_array, MissingCode, NumericColumn, NumericValue};
use crate::name::validate_name;
use crate::storage::{StorageType, MAX_STR_LEN};

const BYTE_RANGE: (f64, f64) = (-127.0, 100.0);
const INT_RANGE: (f64, f64) = (-32767.0, 32740.0);
const LONG_RANGE: (f64, f64) = (-2_147_483_647.0, 2_147_483_620.0);

pub fn read_csv<R: Read>(reader: R) -> Result<Dataset, IoError> {
    let mut csv = csv::Reader::from_reader(reader);
    let headers = csv.headers()?.iter().map(str::to_string).collect();
    let names = usable_names(headers);
    let mut cells: Vec<Vec<String>> = vec![Vec::new(); names.len()];
    let mut observations = 0;
    for record in csv.records() {
        let record = record?;
        for (column, cell) in cells.iter_mut().zip(record.iter()) {
            column.push(cell.to_string());
        }
        observations += 1;
    }
    let mut dataset = Dataset::with_observations(observations);
    for (name, column) in names.iter().zip(&cells) {
        let (storage, array) = infer_column(column)?;
        dataset.add_variable(name, storage, array)?;
    }
    Ok(dataset)
}

pub fn write_csv<W: Write>(writer: W, dataset: &Dataset) -> Result<(), IoError> {
    let mut csv = csv::Writer::from_writer(writer);
    csv.write_record(dataset.variable_names())?;
    let columns = dataset
        .variables()
        .iter()
        .map(|variable| column_text(dataset, variable.name(), variable.storage_type()))
        .collect::<Result<Vec<_>, _>>()?;
    for row in 0..dataset.n_obs() {
        csv.write_record(columns.iter().map(|column| &column[row]))?;
    }
    csv.flush()?;
    Ok(())
}

pub(crate) fn usable_names(raw: Vec<String>) -> Vec<String> {
    let mut used = HashSet::new();
    raw.into_iter()
        .enumerate()
        .map(|(index, name)| {
            let usable = validate_name(&name).is_ok() && !used.contains(&name);
            let name = if usable {
                name
            } else {
                format!("v{}", index + 1)
            };
            used.insert(name.clone());
            name
        })
        .collect()
}

pub(crate) fn string_column(texts: Vec<&str>) -> (StorageType, ArrayRef) {
    let longest = texts.iter().map(|text| text.len()).max().unwrap_or(0);
    match u16::try_from(longest) {
        Ok(len) if len <= MAX_STR_LEN => (
            StorageType::Str(len.max(1)),
            Arc::new(StringArray::from(texts)),
        ),
        _ => (StorageType::StrL, Arc::new(LargeStringArray::from(texts))),
    }
}

fn infer_column(cells: &[String]) -> Result<(StorageType, ArrayRef), IoError> {
    let numbers: Option<Vec<NumericValue>> = cells.iter().map(|cell| parse_numeric(cell)).collect();
    match numbers {
        Some(values) => {
            let storage = smallest_numeric(&values);
            Ok((storage, numeric_array(storage, &values)?))
        }
        None => Ok(string_column(cells.iter().map(String::as_str).collect())),
    }
}

fn parse_numeric(cell: &str) -> Option<NumericValue> {
    if cell.is_empty() || cell == "." {
        return Some(NumericValue::missing(MissingCode::SYSTEM));
    }
    if let Some(letter) = cell.strip_prefix('.').and_then(single_char) {
        return MissingCode::from_letter(letter).map(NumericValue::missing);
    }
    let plain = cell.bytes().all(|b| b"0123456789+-.eE".contains(&b));
    let number: f64 = cell.parse().ok().filter(|n: &f64| plain && n.is_finite())?;
    Some(NumericValue::from_f64(number))
}

fn single_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let first = chars.next()?;
    chars.next().is_none().then_some(first)
}

fn smallest_numeric(values: &[NumericValue]) -> StorageType {
    let numbers: Vec<f64> = values.iter().filter_map(|v| v.as_number()).collect();
    let fits = |(low, high): (f64, f64)| {
        numbers
            .iter()
            .all(|n| n.fract() == 0.0 && *n >= low && *n <= high)
    };
    if fits(BYTE_RANGE) {
        StorageType::Byte
    } else if fits(INT_RANGE) {
        StorageType::Int
    } else if fits(LONG_RANGE) {
        StorageType::Long
    } else {
        StorageType::Double
    }
}

fn column_text(
    dataset: &Dataset,
    name: &str,
    storage: StorageType,
) -> Result<Vec<String>, IoError> {
    let column = dataset.column(name)?;
    if storage.is_numeric() {
        let numbers = NumericColumn::new(column.as_ref()).ok_or(IoError::Cell {
            variable: name.to_string(),
            observation: 0,
        })?;
        return Ok(numbers
            .values()
            .map(|value| number_text(value, storage))
            .collect());
    }
    let texts = if let Some(array) = column.as_any().downcast_ref::<StringArray>() {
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
    Ok(texts)
}

fn number_text(value: NumericValue, storage: StorageType) -> String {
    match value.missing_code() {
        Some(code) => code
            .letter()
            .map(|letter| format!(".{letter}"))
            .unwrap_or_default(),
        None if storage == StorageType::Float => (value.to_f64() as f32).to_string(),
        None => value.to_f64().to_string(),
    }
}
