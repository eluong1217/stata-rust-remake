use std::io::{Read, Seek, SeekFrom};

use crate::data::{begin_data, end_data, read_data, row_width, stream_rows, Value};
use crate::error::DtaError;
use crate::header::{ByteOrder, Release};
use crate::labels::{read_characteristics, read_value_labels, Characteristic, ValueLabelTable};
use crate::metadata::{read_metadata, Metadata, VarType, Variable};
use crate::strl::{read_strls, StrL, StrLs};

#[derive(Debug, Clone, PartialEq)]
pub struct DtaFile {
    pub release: Release,
    pub byte_order: ByteOrder,
    pub dataset_label: String,
    pub timestamp: String,
    pub variables: Vec<Variable>,
    pub sort_order: Vec<usize>,
    pub characteristics: Vec<Characteristic>,
    pub rows: Vec<Vec<Value>>,
    pub value_labels: Vec<ValueLabelTable>,
}

pub fn read_dta<R: Read + Seek>(reader: &mut R) -> Result<DtaFile, DtaError> {
    let characteristics = read_characteristics(reader)?;
    let value_labels = read_value_labels(reader)?;
    reader.seek(SeekFrom::Start(0))?;
    let metadata = read_metadata(reader)?;
    let raw_rows = read_data(reader, &metadata)?;
    let strls = read_strls(reader, &metadata)?;
    let rows = raw_rows
        .into_iter()
        .map(|row| {
            row.into_iter()
                .map(|value| resolve_strl(value, &strls, &metadata))
                .collect()
        })
        .collect::<Result<_, _>>()?;
    Ok(DtaFile {
        release: metadata.header.release,
        byte_order: metadata.header.byte_order,
        dataset_label: metadata.dataset_label,
        timestamp: metadata.timestamp,
        variables: metadata.variables,
        sort_order: metadata.sort_order,
        characteristics,
        rows,
        value_labels,
    })
}

fn resolve_strl(value: Value, strls: &StrLs, metadata: &Metadata) -> Result<Value, DtaError> {
    let Value::StrL(reference) = value else {
        return Ok(value);
    };
    Ok(match strls.resolve(metadata, &reference)? {
        StrL::Text(text) => Value::Str(text.clone()),
        StrL::Binary(bytes) => Value::Binary(bytes.clone()),
    })
}

pub trait CellSink {
    type Error: From<DtaError>;

    fn begin(&mut self, metadata: &Metadata, capacity: usize) -> Result<(), Self::Error>;

    fn cell(&mut self, row: usize, column: usize, value: Value) -> Result<(), Self::Error>;
}

pub fn read_dta_with<R: Read + Seek, S: CellSink>(
    reader: &mut R,
    sink: &mut S,
) -> Result<DtaFile, S::Error> {
    let characteristics = read_characteristics(reader)?;
    let value_labels = read_value_labels(reader)?;
    reader.seek(SeekFrom::Start(0)).map_err(DtaError::from)?;
    let metadata = read_metadata(reader)?;
    let observations = begin_data(reader, &metadata)?;
    let width = row_width(&metadata);
    let data_start = reader.stream_position().map_err(DtaError::from)?;
    let has_strl = metadata
        .variables
        .iter()
        .any(|variable| variable.var_type == VarType::StrL);
    let strls = if has_strl {
        let data_len = observations.saturating_mul(width);
        let after = data_start.saturating_add(data_len);
        reader
            .seek(SeekFrom::Start(after))
            .map_err(DtaError::from)?;
        end_data(reader, &metadata)?;
        let strls = read_strls(reader, &metadata)?;
        reader
            .seek(SeekFrom::Start(data_start))
            .map_err(DtaError::from)?;
        Some(strls)
    } else {
        None
    };
    let end = reader.seek(SeekFrom::End(0)).map_err(DtaError::from)?;
    reader
        .seek(SeekFrom::Start(data_start))
        .map_err(DtaError::from)?;
    let plausible = end
        .saturating_sub(data_start)
        .checked_div(width)
        .map_or(observations, |fits| observations.min(fits));
    sink.begin(&metadata, plausible as usize)?;
    stream_rows(reader, &metadata, observations, |row, column, value| {
        let value = match &strls {
            Some(strls) => resolve_strl(value, strls, &metadata)?,
            None => value,
        };
        sink.cell(row, column, value)
    })?;
    Ok(DtaFile {
        release: metadata.header.release,
        byte_order: metadata.header.byte_order,
        dataset_label: metadata.dataset_label,
        timestamp: metadata.timestamp,
        variables: metadata.variables,
        sort_order: metadata.sort_order,
        characteristics,
        rows: Vec::new(),
        value_labels,
    })
}
