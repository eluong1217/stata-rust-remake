use std::io::{Read, Seek, SeekFrom};

use crate::bytes::{read_array, read_u32, read_u64, read_u8, read_vec};
use crate::error::DtaError;
use crate::header::{read_header, ByteOrder, Layout, Release};
use crate::metadata::{decode_text, expect_tag, read_metadata, Metadata, VarType};

const MAP_VALUE_LABELS_INDEX: usize = 11;
const MAP_ENTRY_COUNT: usize = 14;
const NARROW_NAME_LEN: usize = 33;
const WIDE_NAME_LEN: usize = 129;
const LABEL_NAME_PADDING: usize = 3;
const EXPANSION_CHARACTERISTIC: u8 = 1;
const STRL_REF_LEN: u64 = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Characteristic {
    pub variable: String,
    pub name: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueLabelTable {
    pub name: String,
    pub entries: Vec<(i32, String)>,
}

fn name_len(release: Release) -> usize {
    match release {
        Release::V118 | Release::V119 => WIDE_NAME_LEN,
        _ => NARROW_NAME_LEN,
    }
}

fn read_i32<R: Read>(reader: &mut R, order: ByteOrder) -> Result<i32, DtaError> {
    Ok(read_u32(reader, order)? as i32)
}

fn read_count<R: Read>(reader: &mut R, order: ByteOrder) -> Result<usize, DtaError> {
    usize::try_from(read_i32(reader, order)?).map_err(|_| DtaError::Truncated)
}

fn split_characteristic(release: Release, body: &[u8]) -> Result<Characteristic, DtaError> {
    let width = name_len(release);
    if body.len() < 2 * width {
        return Err(DtaError::Truncated);
    }
    Ok(Characteristic {
        variable: decode_text(release, &body[..width]),
        name: decode_text(release, &body[width..2 * width]),
        text: decode_text(release, &body[2 * width..]),
    })
}

fn open_at_start<R: Read + Seek>(reader: &mut R) -> Result<Metadata, DtaError> {
    reader.seek(SeekFrom::Start(0))?;
    read_metadata(reader)
}

pub fn read_characteristics<R: Read + Seek>(
    reader: &mut R,
) -> Result<Vec<Characteristic>, DtaError> {
    let metadata = open_at_start(reader)?;
    let order = metadata.header.byte_order;
    let release = metadata.header.release;
    match release.layout() {
        Layout::Tagged => tagged_characteristics(reader, order, release),
        Layout::Binary => expansion_characteristics(reader, order, release),
    }
}

fn tagged_characteristics<R: Read>(
    reader: &mut R,
    order: ByteOrder,
    release: Release,
) -> Result<Vec<Characteristic>, DtaError> {
    expect_tag(reader, "<characteristics>")?;
    let mut found = Vec::new();
    loop {
        let opening = read_array::<4, R>(reader)?;
        if &opening == b"</ch" {
            expect_tag(reader, "aracteristics>")?;
            return Ok(found);
        }
        if &opening != b"<ch>" {
            return Err(DtaError::UnexpectedTag {
                expected: "<ch>".to_string(),
                found: String::from_utf8_lossy(&opening).into_owned(),
            });
        }
        let len = read_u32(reader, order)? as usize;
        found.push(split_characteristic(release, &read_vec(reader, len)?)?);
        expect_tag(reader, "</ch>")?;
    }
}

fn expansion_characteristics<R: Read>(
    reader: &mut R,
    order: ByteOrder,
    release: Release,
) -> Result<Vec<Characteristic>, DtaError> {
    let mut found = Vec::new();
    loop {
        let data_type = read_u8(reader)?;
        let len = read_u32(reader, order)? as usize;
        if data_type == 0 && len == 0 {
            return Ok(found);
        }
        let body = read_vec(reader, len)?;
        if data_type == EXPANSION_CHARACTERISTIC {
            found.push(split_characteristic(release, &body)?);
        }
    }
}

pub fn read_value_labels<R: Read + Seek>(reader: &mut R) -> Result<Vec<ValueLabelTable>, DtaError> {
    let metadata = open_at_start(reader)?;
    let order = metadata.header.byte_order;
    let release = metadata.header.release;
    match release.layout() {
        Layout::Tagged => {
            seek_to_value_labels(reader, order)?;
            tagged_tables(reader, order, release)
        }
        Layout::Binary => {
            expansion_characteristics(reader, order, release)?;
            skip_binary_data(reader, &metadata)?;
            binary_tables(reader, order, release)
        }
    }
}

fn seek_to_value_labels<R: Read + Seek>(reader: &mut R, order: ByteOrder) -> Result<(), DtaError> {
    reader.seek(SeekFrom::Start(0))?;
    read_header(reader)?;
    expect_tag(reader, "<map>")?;
    let mut offsets = [0u64; MAP_ENTRY_COUNT];
    for offset in &mut offsets {
        *offset = read_u64(reader, order)?;
    }
    reader.seek(SeekFrom::Start(offsets[MAP_VALUE_LABELS_INDEX]))?;
    Ok(())
}

fn skip_binary_data<R: Seek>(reader: &mut R, metadata: &Metadata) -> Result<(), DtaError> {
    let row_width: u64 = metadata
        .variables
        .iter()
        .map(|variable| match variable.var_type {
            VarType::Byte => 1,
            VarType::Int => 2,
            VarType::Long | VarType::Float => 4,
            VarType::Double | VarType::StrL => STRL_REF_LEN,
            VarType::Str(width) => u64::from(width),
        })
        .sum();
    let skip = row_width.saturating_mul(metadata.header.observation_count);
    let skip = i64::try_from(skip).map_err(|_| DtaError::Truncated)?;
    reader.seek(SeekFrom::Current(skip))?;
    Ok(())
}

fn tagged_tables<R: Read>(
    reader: &mut R,
    order: ByteOrder,
    release: Release,
) -> Result<Vec<ValueLabelTable>, DtaError> {
    expect_tag(reader, "<value_labels>")?;
    let mut tables = Vec::new();
    loop {
        let opening = read_vec(reader, 5)?;
        if opening == b"</val" {
            expect_tag(reader, "ue_labels>")?;
            return Ok(tables);
        }
        if opening != b"<lbl>" {
            return Err(DtaError::UnexpectedTag {
                expected: "<lbl>".to_string(),
                found: String::from_utf8_lossy(&opening).into_owned(),
            });
        }
        tables.push(read_table(reader, order, release)?);
        expect_tag(reader, "</lbl>")?;
    }
}

fn binary_tables<R: Read + Seek>(
    reader: &mut R,
    order: ByteOrder,
    release: Release,
) -> Result<Vec<ValueLabelTable>, DtaError> {
    let start = reader.stream_position()?;
    let end = reader.seek(SeekFrom::End(0))?;
    reader.seek(SeekFrom::Start(start))?;
    let mut tables = Vec::new();
    while reader.stream_position()? < end {
        tables.push(read_table(reader, order, release)?);
    }
    Ok(tables)
}

fn read_table<R: Read>(
    reader: &mut R,
    order: ByteOrder,
    release: Release,
) -> Result<ValueLabelTable, DtaError> {
    let len = read_u32(reader, order)? as usize;
    let body = read_vec(reader, len)?;
    let width = name_len(release);
    let name = decode_text(release, body.get(..width).ok_or(DtaError::Truncated)?);
    let mut table = body
        .get(width + LABEL_NAME_PADDING..)
        .ok_or(DtaError::Truncated)?;
    let count = read_count(&mut table, order)?;
    let text_len = read_count(&mut table, order)?;
    let offsets = read_i32s(&mut table, order, count)?;
    let values = read_i32s(&mut table, order, count)?;
    let text = table.get(..text_len).ok_or(DtaError::Truncated)?;
    let entries = values
        .into_iter()
        .zip(offsets)
        .map(|(value, offset)| {
            let start = usize::try_from(offset).map_err(|_| DtaError::Truncated)?;
            let label = text.get(start..).ok_or(DtaError::Truncated)?;
            Ok((value, decode_text(release, label)))
        })
        .collect::<Result<_, DtaError>>()?;
    Ok(ValueLabelTable { name, entries })
}

fn read_i32s(table: &mut &[u8], order: ByteOrder, count: usize) -> Result<Vec<i32>, DtaError> {
    (0..count).map(|_| read_i32(table, order)).collect()
}
