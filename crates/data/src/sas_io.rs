use std::collections::BTreeMap;
use std::ops::ControlFlow;
use std::path::Path;

use sas7bdat::catalog::normalize_format_name;
use sas7bdat::{CellValue, ColumnMeta, Dataset as SasDataset, LabelSet, LogicalType, ValueKey};

use crate::dataset::Dataset;
use crate::foreign_io::{
    build_dataset, missing_number, number, require_existing, whole_number_key, ForeignColumn,
    Temporal, Values,
};
use crate::io_error::IoError;

const MILLIS: f64 = 1000.0;

fn sas_error(error: impl std::fmt::Display) -> IoError {
    IoError::Foreign(format!("SAS file: {error}"))
}

fn temporal_of(meta: &ColumnMeta) -> Temporal {
    match meta.logical_type {
        LogicalType::Date => Temporal::Days,
        LogicalType::DateTime => Temporal::Millis,
        LogicalType::Time => Temporal::TimeOfDay,
        _ => Temporal::Plain,
    }
}

fn empty_column(meta: &ColumnMeta) -> ForeignColumn {
    let values = if meta.logical_type.is_numeric() {
        Values::Numbers(Vec::new(), temporal_of(meta))
    } else {
        Values::Strings(Vec::new())
    };
    ForeignColumn {
        name: meta.name.clone(),
        label: meta.label.clone().unwrap_or_default(),
        values,
        value_labels: None,
    }
}

fn push_cell(column: &mut ForeignColumn, cell: &CellValue<'_>) {
    match &mut column.values {
        Values::Numbers(values, _) => values.push(match cell {
            CellValue::Int32(n) => number(f64::from(*n)),
            CellValue::Int64(n) => number(*n as f64),
            CellValue::Float64(x) => number(*x),
            CellValue::Date(d) => number(f64::from(d.days_since_sas_epoch)),
            CellValue::DateTime(t) => number(t.seconds_since_sas_epoch as f64 * MILLIS),
            CellValue::Time(t) => number(f64::from(t.seconds_since_midnight) * MILLIS),
            _ => missing_number(),
        }),
        Values::Strings(values) => values.push(match cell {
            CellValue::Str(text) => text.trim_end().to_string(),
            CellValue::Bytes(bytes) => String::from_utf8_lossy(bytes).trim_end().to_string(),
            _ => String::new(),
        }),
    }
}

fn label_entries(set: &LabelSet) -> BTreeMap<i32, String> {
    set.labels
        .iter()
        .filter_map(|entry| match entry.key {
            ValueKey::Integer(n) => Some((n, entry.label.clone())),
            ValueKey::Numeric(x) => whole_number_key(x).map(|n| (n, entry.label.clone())),
            _ => None,
        })
        .collect()
}

fn attach_value_labels(sas: &SasDataset, columns: &mut [ForeignColumn]) {
    for (meta, column) in sas.columns().iter().zip(columns.iter_mut()) {
        let Some(format) = meta.format.as_deref() else {
            continue;
        };
        let key = normalize_format_name(format);
        let Some(set) = sas.metadata().label_sets.get(&key) else {
            continue;
        };
        let entries = label_entries(set);
        let table = key.trim_start_matches('$').to_lowercase();
        column.value_labels = Some((table, entries));
    }
}

pub fn read_sas7bdat(path: &Path, catalog: Option<&Path>) -> Result<Dataset, IoError> {
    require_existing(path)?;
    let mut sas = SasDataset::open(path).map_err(sas_error)?;
    if let Some(catalog) = catalog {
        require_existing(catalog)?;
        sas.attach_catalog(catalog).map_err(sas_error)?;
    }
    let mut columns: Vec<ForeignColumn> = sas.columns().iter().map(empty_column).collect();
    let mut n_obs = 0usize;
    sas.visit_rows(|row| {
        for (column, cell) in columns.iter_mut().zip(row.iter()) {
            push_cell(column, cell);
        }
        n_obs += 1;
        Ok(ControlFlow::Continue(()))
    })
    .map_err(sas_error)?;
    attach_value_labels(&sas, &mut columns);
    let label = sas.metadata().file_label.clone().unwrap_or_default();
    build_dataset(columns, n_obs, &label)
}
