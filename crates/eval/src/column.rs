use std::sync::Arc;

use arrow_array::{ArrayRef, LargeStringArray, StringArray};
use opendo_data::{numeric_array, MissingCode, NumericValue, StorageType};

use crate::EvalError;

#[derive(Debug, Clone, PartialEq)]
pub enum Column {
    Numeric(Vec<NumericValue>),
    Text(Vec<String>),
}

impl Column {
    pub fn len(&self) -> usize {
        match self {
            Column::Numeric(values) => values.len(),
            Column::Text(values) => values.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn default_storage(&self) -> StorageType {
        match self {
            Column::Numeric(_) => StorageType::Float,
            Column::Text(values) => string_storage(values, 1),
        }
    }

    pub fn storage_to_hold(&self, current: StorageType) -> StorageType {
        match self {
            Column::Numeric(_) if current.is_floating() => current,
            Column::Numeric(values) => PROMOTION_ORDER
                .iter()
                .skip_while(|candidate| **candidate != current)
                .filter(|candidate| {
                    !(current == StorageType::Long && **candidate == StorageType::Float)
                })
                .copied()
                .find(|candidate| values.iter().all(|value| fit(*value, *candidate) == *value))
                .unwrap_or(current),
            Column::Text(values) => match current {
                StorageType::Str(width) => string_storage(values, usize::from(width)),
                other => other,
            },
        }
    }

    pub fn into_array(self, storage_type: StorageType) -> Result<ArrayRef, EvalError> {
        match (self, storage_type) {
            (Column::Text(values), StorageType::Str(width)) => {
                let width = usize::from(width);
                let fitted = values.iter().map(|text| truncate(text, width));
                Ok(Arc::new(StringArray::from_iter_values(fitted)))
            }
            (Column::Text(values), StorageType::StrL) => {
                Ok(Arc::new(LargeStringArray::from_iter_values(values)))
            }
            (Column::Numeric(values), numeric) if numeric.is_numeric() => {
                let fitted: Vec<NumericValue> =
                    values.into_iter().map(|v| fit(v, numeric)).collect();
                Ok(numeric_array(numeric, &fitted)?)
            }
            _ => Err(EvalError::TypeMismatch),
        }
    }
}

const PROMOTION_ORDER: [StorageType; 5] = [
    StorageType::Byte,
    StorageType::Int,
    StorageType::Long,
    StorageType::Float,
    StorageType::Double,
];

const MAX_FIXED_STR: usize = 2045;

fn string_storage(values: &[String], minimum: usize) -> StorageType {
    let width = values
        .iter()
        .map(String::len)
        .max()
        .unwrap_or(0)
        .max(minimum);
    u16::try_from(width)
        .ok()
        .filter(|&width| usize::from(width) <= MAX_FIXED_STR)
        .map_or(StorageType::StrL, StorageType::Str)
}

pub(crate) fn system_missing() -> NumericValue {
    NumericValue::missing(MissingCode::SYSTEM)
}

pub(crate) fn number(value: f64) -> NumericValue {
    match MissingCode::from_double(value.abs()) {
        Some(_) => system_missing(),
        None => NumericValue::from_f64(value),
    }
}

pub(crate) fn round_to_float(value: NumericValue) -> NumericValue {
    let Some(exact) = value.as_number() else {
        return value;
    };
    let narrowed = exact as f32;
    match MissingCode::from_float(narrowed.abs()) {
        Some(_) => system_missing(),
        None => NumericValue::from_f64(f64::from(narrowed)),
    }
}

fn fit(value: NumericValue, storage_type: StorageType) -> NumericValue {
    match (value.as_number(), storage_type) {
        (None, _) | (_, StorageType::Double) => value,
        (_, StorageType::Float) => round_to_float(value),
        (Some(exact), integer) => fit_integer(exact.trunc(), integer),
    }
}

fn fit_integer(whole: f64, storage_type: StorageType) -> NumericValue {
    let (low, high) = match storage_type {
        StorageType::Byte => (-127.0, 100.0),
        StorageType::Int => (-32_767.0, 32_740.0),
        _ => (-2_147_483_647.0, 2_147_483_620.0),
    };
    if (low..=high).contains(&whole) {
        number(whole)
    } else {
        system_missing()
    }
}

fn truncate(text: &str, width: usize) -> &str {
    let mut end = text.len().min(width);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}
