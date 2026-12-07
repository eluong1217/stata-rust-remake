use std::io::{Read, Seek, Write};
use std::sync::Arc;

use arrow_array::builder::{LargeStringBuilder, StringBuilder};
use arrow_array::{Array, ArrayRef, LargeStringArray, StringArray};
use opendo_dta::{
    read_dta_with, write_dta_with, ByteOrder, CellSink, CellSource, Characteristic, DtaFile,
    Metadata, Missing, Release, Value, ValueLabelTable, VarType, Variable as DtaVariable,
};

use crate::dataset::Dataset;
use crate::io_error::IoError;
use crate::missing::{numeric_array, MissingCode, NumericBuilder, NumericColumn, NumericValue};
use crate::storage::StorageType;

const DATASET_OWNER: &str = "_dta";

pub fn dataset_from_dta(dta: &DtaFile) -> Result<Dataset, IoError> {
    let mut columns = Vec::new();
    for (index, variable) in dta.variables.iter().enumerate() {
        let storage = storage_type(variable.var_type)?;
        columns.push(column_from_rows(dta, index, storage)?);
    }
    assemble(dta, dta.rows.len(), columns)
}

pub fn read_dataset_dta<R: Read + Seek>(reader: &mut R) -> Result<(Dataset, String), IoError> {
    let mut sink = DatasetSink::default();
    let dta = read_dta_with(reader, &mut sink)?;
    let dataset = assemble(&dta, sink.observations, sink.finish())?;
    Ok((dataset, dta.timestamp))
}

pub fn write_dataset_dta<W: Write>(
    writer: &mut W,
    dataset: &Dataset,
    release: Release,
) -> Result<(), IoError> {
    let dta = dta_header(dataset, release)?;
    let cells = DatasetCells::new(dataset)?;
    write_dta_with(writer, &dta, &cells)?;
    Ok(())
}

enum ColumnBuilder {
    Numeric(NumericBuilder),
    Text(StringBuilder),
    LargeText(LargeStringBuilder),
}

#[derive(Default)]
struct DatasetSink {
    names: Vec<String>,
    builders: Vec<ColumnBuilder>,
    observations: usize,
}

impl DatasetSink {
    fn finish(self) -> Vec<ArrayRef> {
        self.builders
            .into_iter()
            .map(|builder| match builder {
                ColumnBuilder::Numeric(builder) => builder.finish(),
                ColumnBuilder::Text(mut builder) => Arc::new(builder.finish()) as ArrayRef,
                ColumnBuilder::LargeText(mut builder) => Arc::new(builder.finish()) as ArrayRef,
            })
            .collect()
    }
}

impl CellSink for DatasetSink {
    type Error = IoError;

    fn begin(&mut self, metadata: &Metadata, capacity: usize) -> Result<(), IoError> {
        self.observations = metadata.header.observation_count as usize;
        for variable in &metadata.variables {
            let storage = storage_type(variable.var_type)?;
            self.names.push(variable.name.clone());
            self.builders.push(match storage {
                StorageType::Str(_) => {
                    ColumnBuilder::Text(StringBuilder::with_capacity(capacity, 0))
                }
                StorageType::StrL => {
                    ColumnBuilder::LargeText(LargeStringBuilder::with_capacity(capacity, 0))
                }
                _ => ColumnBuilder::Numeric(NumericBuilder::new(storage, capacity)?),
            });
        }
        Ok(())
    }

    fn cell(&mut self, row: usize, column: usize, value: Value) -> Result<(), IoError> {
        let bad_cell = || IoError::Cell {
            variable: self.names[column].clone(),
            observation: row,
        };
        match (&mut self.builders[column], value) {
            (ColumnBuilder::Numeric(builder), value) => {
                let number = numeric_value(&value).ok_or_else(bad_cell)?;
                builder.push(number)?;
            }
            (ColumnBuilder::Text(builder), Value::Str(text)) => builder.append_value(text),
            (ColumnBuilder::LargeText(builder), Value::Str(text)) => builder.append_value(text),
            (_, Value::Binary(_)) => return Err(IoError::BinaryStrL(self.names[column].clone())),
            _ => return Err(bad_cell()),
        }
        Ok(())
    }
}

fn assemble(dta: &DtaFile, n_obs: usize, columns: Vec<ArrayRef>) -> Result<Dataset, IoError> {
    let mut dataset = Dataset::with_observations(n_obs);
    dataset.set_label(&dta.dataset_label);
    for (variable, column) in dta.variables.iter().zip(columns) {
        let storage = storage_type(variable.var_type)?;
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
    let mut dta = dta_header(dataset, release)?;
    let cells = DatasetCells::new(dataset)?;
    dta.rows = (0..cells.observations())
        .map(|row| {
            (0..cells.columns.len())
                .map(|c| cells.cell(row, c))
                .collect()
        })
        .collect();
    Ok(dta)
}

enum CellColumn<'a> {
    Numeric(NumericColumn<'a>),
    Text(&'a StringArray),
    LargeText(&'a LargeStringArray),
}

struct DatasetCells<'a> {
    columns: Vec<CellColumn<'a>>,
    n_obs: usize,
}

impl<'a> DatasetCells<'a> {
    fn new(dataset: &'a Dataset) -> Result<Self, IoError> {
        let mut columns = Vec::new();
        for variable in dataset.variables() {
            let name = variable.name();
            let array = dataset.column(name)?;
            let bad_cell = || IoError::Cell {
                variable: name.to_string(),
                observation: 0,
            };
            let column = if variable.storage_type().is_numeric() {
                CellColumn::Numeric(NumericColumn::new(array.as_ref()).ok_or_else(bad_cell)?)
            } else if let Some(text) = array.as_any().downcast_ref::<StringArray>() {
                CellColumn::Text(text)
            } else if let Some(text) = array.as_any().downcast_ref::<LargeStringArray>() {
                CellColumn::LargeText(text)
            } else {
                return Err(bad_cell());
            };
            columns.push(column);
        }
        Ok(DatasetCells {
            columns,
            n_obs: dataset.n_obs(),
        })
    }
}

impl CellSource for DatasetCells<'_> {
    fn observations(&self) -> usize {
        self.n_obs
    }

    fn row_width(&self, _row: usize) -> usize {
        self.columns.len()
    }

    fn cell(&self, row: usize, column: usize) -> Value {
        match &self.columns[column] {
            CellColumn::Numeric(numbers) => dta_value(numbers.value(row)),
            CellColumn::Text(texts) => Value::Str(texts.value(row).to_string()),
            CellColumn::LargeText(texts) => Value::Str(texts.value(row).to_string()),
        }
    }
}

fn dta_header(dataset: &Dataset, release: Release) -> Result<DtaFile, IoError> {
    let mut variables = Vec::new();
    for variable in dataset.variables() {
        let storage = variable.storage_type();
        variables.push(DtaVariable {
            name: variable.name().to_string(),
            var_type: var_type(storage),
            format: variable.format().to_string(),
            value_label: variable.value_label().unwrap_or("").to_string(),
            label: variable.label().to_string(),
        });
    }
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
        rows: Vec::new(),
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
