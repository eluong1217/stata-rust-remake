use std::io::{Read, Seek, SeekFrom};

use crate::data::{read_data, Value};
use crate::error::DtaError;
use crate::header::{ByteOrder, Release};
use crate::labels::{read_characteristics, read_value_labels, Characteristic, ValueLabelTable};
use crate::metadata::{read_metadata, Metadata, Variable};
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
