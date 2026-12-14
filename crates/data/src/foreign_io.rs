use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use arrow_array::{ArrayRef, LargeStringArray, StringArray};

use crate::csv_io::usable_names;
use crate::dataset::Dataset;
use crate::io_error::IoError;
use crate::missing::{numeric_array, MissingCode, NumericValue};
use crate::name::validate_name;
use crate::storage::{StorageType, MAX_STR_LEN};

const MAX_LABEL_LEN: usize = 80;
const DAYS_FORMAT: &str = "%td";
const CLOCK_FORMAT: &str = "%tc";
const TIME_FORMAT: &str = "%tcHH:MM:SS";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Temporal {
    Plain,
    Days,
    Millis,
    TimeOfDay,
}

impl Temporal {
    fn format(self) -> Option<&'static str> {
        match self {
            Temporal::Plain => None,
            Temporal::Days => Some(DAYS_FORMAT),
            Temporal::Millis => Some(CLOCK_FORMAT),
            Temporal::TimeOfDay => Some(TIME_FORMAT),
        }
    }
}

pub(crate) enum Values {
    Numbers(Vec<NumericValue>, Temporal),
    Strings(Vec<String>),
}

pub(crate) struct ForeignColumn {
    pub name: String,
    pub label: String,
    pub values: Values,
    pub value_labels: Option<(String, BTreeMap<i32, String>)>,
}

pub(crate) fn missing_number() -> NumericValue {
    NumericValue::missing(MissingCode::SYSTEM)
}

pub(crate) fn number(value: f64) -> NumericValue {
    NumericValue::from_f64(value)
}

fn integer_storage(numbers: &[f64]) -> StorageType {
    let fits = |low: f64, high: f64| {
        numbers
            .iter()
            .all(|n| n.fract() == 0.0 && *n >= low && *n <= high)
    };
    if fits(-127.0, 100.0) {
        StorageType::Byte
    } else if fits(-32767.0, 32740.0) {
        StorageType::Int
    } else if fits(-2_147_483_647.0, 2_147_483_620.0) {
        StorageType::Long
    } else {
        StorageType::Double
    }
}

fn numeric_storage(values: &[NumericValue], temporal: Temporal) -> StorageType {
    let numbers: Vec<f64> = values.iter().filter_map(|v| v.as_number()).collect();
    match temporal {
        Temporal::Millis | Temporal::TimeOfDay => StorageType::Double,
        Temporal::Days => match integer_storage(&numbers) {
            StorageType::Byte | StorageType::Int => StorageType::Long,
            other => other,
        },
        Temporal::Plain => integer_storage(&numbers),
    }
}

fn string_array(texts: &[String]) -> (StorageType, ArrayRef) {
    let longest = texts.iter().map(String::len).max().unwrap_or(0);
    match u16::try_from(longest) {
        Ok(len) if len <= MAX_STR_LEN => (
            StorageType::Str(len.max(1)),
            Arc::new(StringArray::from_iter_values(texts)),
        ),
        _ => (
            StorageType::StrL,
            Arc::new(LargeStringArray::from_iter_values(texts)),
        ),
    }
}

fn truncate_chars(text: &str, limit: usize) -> String {
    text.chars().take(limit).collect()
}

pub(crate) fn build_dataset(
    columns: Vec<ForeignColumn>,
    n_obs: usize,
    dataset_label: &str,
) -> Result<Dataset, IoError> {
    let names = usable_names(columns.iter().map(|c| c.name.clone()).collect());
    let mut dataset = Dataset::with_observations(n_obs);
    dataset.set_label(truncate_chars(dataset_label, MAX_LABEL_LEN));
    for (column, name) in columns.into_iter().zip(names) {
        let (storage, array, format) = match &column.values {
            Values::Numbers(values, temporal) => {
                let storage = numeric_storage(values, *temporal);
                (
                    storage,
                    numeric_array(storage, values)?,
                    temporal.format().map(str::to_string),
                )
            }
            Values::Strings(texts) => {
                let (storage, array) = string_array(texts);
                (storage, array, None)
            }
        };
        dataset.add_variable(&name, storage, array)?;
        let variable = dataset.variable_mut(&name)?;
        variable.set_label(truncate_chars(&column.label, MAX_LABEL_LEN));
        if let Some(format) = format {
            variable.set_format(format);
        }
        if let Some((table, entries)) = column.value_labels {
            if validate_name(&table).is_ok() && storage.is_numeric() && !entries.is_empty() {
                variable.set_value_label(Some(table.clone()));
                dataset.set_value_label_table(table, entries);
            }
        }
    }
    Ok(dataset)
}

pub(crate) fn whole_number_key(value: f64) -> Option<i32> {
    let in_range = value.fract() == 0.0 && (-2_147_483_647.0..=2_147_483_620.0).contains(&value);
    in_range.then_some(value as i32)
}

pub(crate) fn require_existing(path: &Path) -> Result<(), IoError> {
    std::fs::metadata(path)?;
    Ok(())
}
