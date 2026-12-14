use std::path::Path;

use ambers::{SpssMetadata, Value};
use arrow57::array::{
    Array, Date32Array, DurationMicrosecondArray, Float64Array, RecordBatch, StringViewArray,
    TimestampMicrosecondArray,
};
use arrow57::datatypes::DataType;

use crate::dataset::Dataset;
use crate::foreign_io::{
    build_dataset, missing_number, number, require_existing, whole_number_key, ForeignColumn,
    Temporal, Values,
};
use crate::io_error::IoError;

const SAS_TO_STATA_DAYS_OFFSET: i32 = 3653;
const MILLIS_PER_DAY: f64 = 86_400_000.0;

fn spss_error(error: impl std::fmt::Display) -> IoError {
    IoError::Foreign(format!("SPSS file: {error}"))
}

fn numbers_from<A: Array>(
    array: &A,
    value: impl Fn(&A, usize) -> f64,
) -> Vec<crate::missing::NumericValue> {
    (0..array.len())
        .map(|row| {
            if array.is_null(row) {
                missing_number()
            } else {
                number(value(array, row))
            }
        })
        .collect()
}

fn column_values(array: &dyn Array, data_type: &DataType) -> Result<Values, IoError> {
    let unsupported = || spss_error(format!("unsupported column type {data_type}"));
    Ok(match data_type {
        DataType::Float64 => {
            let array = array
                .as_any()
                .downcast_ref::<Float64Array>()
                .ok_or_else(unsupported)?;
            let plain = numbers_from(array, |a, i| a.value(i));
            let values = plain
                .into_iter()
                .map(|v| match v.as_number() {
                    Some(x) if x.is_finite() => v,
                    _ => missing_number(),
                })
                .collect();
            Values::Numbers(values, Temporal::Plain)
        }
        DataType::Date32 => {
            let array = array
                .as_any()
                .downcast_ref::<Date32Array>()
                .ok_or_else(unsupported)?;
            let days = |a: &Date32Array, i| f64::from(a.value(i) + SAS_TO_STATA_DAYS_OFFSET);
            Values::Numbers(numbers_from(array, days), Temporal::Days)
        }
        DataType::Timestamp(_, _) => {
            let array = array
                .as_any()
                .downcast_ref::<TimestampMicrosecondArray>()
                .ok_or_else(unsupported)?;
            let millis = |a: &TimestampMicrosecondArray, i| {
                a.value(i) as f64 / 1000.0 + f64::from(SAS_TO_STATA_DAYS_OFFSET) * MILLIS_PER_DAY
            };
            Values::Numbers(numbers_from(array, millis), Temporal::Millis)
        }
        DataType::Duration(_) => {
            let array = array
                .as_any()
                .downcast_ref::<DurationMicrosecondArray>()
                .ok_or_else(unsupported)?;
            let millis = |a: &DurationMicrosecondArray, i| a.value(i) as f64 / 1000.0;
            Values::Numbers(numbers_from(array, millis), Temporal::TimeOfDay)
        }
        DataType::Utf8View => {
            let array = array
                .as_any()
                .downcast_ref::<StringViewArray>()
                .ok_or_else(unsupported)?;
            Values::Strings(
                (0..array.len())
                    .map(|row| {
                        if array.is_null(row) {
                            String::new()
                        } else {
                            array.value(row).trim_end().to_string()
                        }
                    })
                    .collect(),
            )
        }
        _ => return Err(unsupported()),
    })
}

fn value_labels(
    meta: &SpssMetadata,
    name: &str,
) -> Option<(String, std::collections::BTreeMap<i32, String>)> {
    let labels = meta.value_labels(name)?;
    let entries = labels
        .iter()
        .filter_map(|(key, text)| match key {
            Value::Numeric(x) => whole_number_key(*x).map(|n| (n, text.clone())),
            Value::String(_) => None,
        })
        .collect();
    Some((name.to_string(), entries))
}

fn columns_from(batch: &RecordBatch, meta: &SpssMetadata) -> Result<Vec<ForeignColumn>, IoError> {
    let schema = batch.schema();
    schema
        .fields()
        .iter()
        .zip(batch.columns())
        .map(|(field, array)| {
            let name = field.name().clone();
            Ok(ForeignColumn {
                label: meta.label(&name).unwrap_or_default().to_string(),
                values: column_values(array.as_ref(), field.data_type())?,
                value_labels: value_labels(meta, &name),
                name,
            })
        })
        .collect()
}

pub fn read_spss(path: &Path) -> Result<Dataset, IoError> {
    require_existing(path)?;
    let (batch, meta) = ambers::read_sav(path).map_err(spss_error)?;
    let columns = columns_from(&batch, &meta)?;
    build_dataset(columns, batch.num_rows(), &meta.file_label)
}
