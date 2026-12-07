use std::fmt;
use std::io::Read;

use crate::bytes::{read_array, read_u16, read_u32, read_u64, read_u8, read_vec};
use crate::error::DtaError;
use crate::header::{ByteOrder, Layout, Release};
use crate::metadata::{decode_text, expect_tag, Metadata, VarType};

const EXTENDED_CODES: u8 = 26;
pub(crate) const BYTE_MISSING: i8 = 101;
pub(crate) const INT_MISSING: i16 = 32741;
pub(crate) const LONG_MISSING: i32 = 2_147_483_621;
pub(crate) const FLOAT_MISSING_BITS: u32 = 0x7f00_0000;
pub(crate) const FLOAT_STEP: u32 = 0x0000_0800;
pub(crate) const DOUBLE_MISSING_BITS: u64 = 0x7fe0_0000_0000_0000;
pub(crate) const DOUBLE_STEP: u64 = 0x0000_0100_0000_0000;
const STRL_REF_LEN: usize = 8;
const MAX_ROWS_WITHOUT_VARIABLES: u64 = 1 << 24;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Missing {
    System,
    Extended(char),
}

impl Missing {
    fn from_offset(offset: u64) -> Missing {
        match u8::try_from(offset) {
            Ok(index @ 1..=EXTENDED_CODES) => Missing::Extended(char::from(b'a' + index - 1)),
            _ => Missing::System,
        }
    }
}

impl fmt::Display for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Missing::System => f.write_str("."),
            Missing::Extended(letter) => write!(f, ".{letter}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(f64),
    Missing(Missing),
    Str(String),
    StrL([u8; STRL_REF_LEN]),
    Binary(Vec<u8>),
}

pub fn read_data<R: Read>(
    reader: &mut R,
    metadata: &Metadata,
) -> Result<Vec<Vec<Value>>, DtaError> {
    let observations = begin_data(reader, metadata)?;
    let mut rows = Vec::new();
    for _ in 0..observations {
        rows.push(read_row(reader, metadata)?);
    }
    end_data(reader, metadata)?;
    Ok(rows)
}

pub(crate) fn begin_data<R: Read>(reader: &mut R, metadata: &Metadata) -> Result<u64, DtaError> {
    let order = metadata.header.byte_order;
    if metadata.header.release.layout() == Layout::Tagged {
        skip_characteristics(reader, order)?;
        expect_tag(reader, "<data>")?;
    } else {
        skip_expansion_fields(reader, order)?;
    }
    let observations = metadata.header.observation_count;
    if metadata.variables.is_empty() && observations > MAX_ROWS_WITHOUT_VARIABLES {
        return Err(DtaError::ImplausibleObservationCount(observations));
    }
    Ok(observations)
}

pub(crate) fn end_data<R: Read>(reader: &mut R, metadata: &Metadata) -> Result<(), DtaError> {
    if metadata.header.release.layout() == Layout::Tagged {
        expect_tag(reader, "</data>")?;
    }
    Ok(())
}

pub(crate) fn row_width(metadata: &Metadata) -> u64 {
    metadata
        .variables
        .iter()
        .map(|variable| match variable.var_type {
            VarType::Byte => 1,
            VarType::Int => 2,
            VarType::Long | VarType::Float => 4,
            VarType::Double | VarType::StrL => 8,
            VarType::Str(width) => u64::from(width),
        })
        .sum()
}

pub(crate) fn stream_rows<R: Read, E: From<DtaError>>(
    reader: &mut R,
    metadata: &Metadata,
    observations: u64,
    mut cell: impl FnMut(usize, usize, Value) -> Result<(), E>,
) -> Result<(), E> {
    let order = metadata.header.byte_order;
    let release = metadata.header.release;
    let mut buffer = vec![0u8; row_width(metadata) as usize];
    for row in 0..observations as usize {
        reader.read_exact(&mut buffer).map_err(DtaError::from)?;
        let mut cursor = buffer.as_slice();
        for (column, variable) in metadata.variables.iter().enumerate() {
            let value = read_value(&mut cursor, variable.var_type, order, release)?;
            cell(row, column, value)?;
        }
    }
    Ok(())
}

fn skip_characteristics<R: Read>(reader: &mut R, order: ByteOrder) -> Result<(), DtaError> {
    expect_tag(reader, "<characteristics>")?;
    loop {
        let opening = read_array::<4, R>(reader)?;
        if &opening == b"</ch" {
            return expect_tag(reader, "aracteristics>");
        }
        if &opening != b"<ch>" {
            return Err(DtaError::UnexpectedTag {
                expected: "<ch>".to_string(),
                found: String::from_utf8_lossy(&opening).into_owned(),
            });
        }
        let len = read_u32(reader, order)?;
        read_vec(reader, len as usize)?;
        expect_tag(reader, "</ch>")?;
    }
}

fn skip_expansion_fields<R: Read>(reader: &mut R, order: ByteOrder) -> Result<(), DtaError> {
    loop {
        let data_type = read_u8(reader)?;
        let len = read_u32(reader, order)?;
        if data_type == 0 && len == 0 {
            return Ok(());
        }
        read_vec(reader, len as usize)?;
    }
}

fn read_row<R: Read>(reader: &mut R, metadata: &Metadata) -> Result<Vec<Value>, DtaError> {
    let order = metadata.header.byte_order;
    let release = metadata.header.release;
    metadata
        .variables
        .iter()
        .map(|variable| read_value(reader, variable.var_type, order, release))
        .collect()
}

fn read_value<R: Read>(
    reader: &mut R,
    var_type: VarType,
    order: ByteOrder,
    release: Release,
) -> Result<Value, DtaError> {
    Ok(match var_type {
        VarType::Byte => byte_value(read_u8(reader)? as i8),
        VarType::Int => int_value(read_u16(reader, order)? as i16),
        VarType::Long => long_value(read_u32(reader, order)? as i32),
        VarType::Float => float_value(f32::from_bits(read_u32(reader, order)?)),
        VarType::Double => double_value(f64::from_bits(read_u64(reader, order)?)),
        VarType::Str(width) => {
            Value::Str(decode_text(release, &read_vec(reader, usize::from(width))?))
        }
        VarType::StrL => Value::StrL(read_array::<STRL_REF_LEN, R>(reader)?),
    })
}

fn integer_value(value: i64, missing_base: i64) -> Value {
    if value < missing_base {
        Value::Number(value as f64)
    } else {
        Value::Missing(Missing::from_offset((value - missing_base) as u64))
    }
}

fn byte_value(value: i8) -> Value {
    integer_value(i64::from(value), i64::from(BYTE_MISSING))
}

fn int_value(value: i16) -> Value {
    integer_value(i64::from(value), i64::from(INT_MISSING))
}

fn long_value(value: i32) -> Value {
    integer_value(i64::from(value), i64::from(LONG_MISSING))
}

fn stepped_missing(offset: u64, step: u64) -> Value {
    if offset % step == 0 {
        Value::Missing(Missing::from_offset(offset / step))
    } else {
        Value::Missing(Missing::System)
    }
}

fn float_value(value: f32) -> Value {
    if value.is_nan() {
        return Value::Missing(Missing::System);
    }
    if value < f32::from_bits(FLOAT_MISSING_BITS) {
        return Value::Number(f64::from(value));
    }
    stepped_missing(
        u64::from(value.to_bits() - FLOAT_MISSING_BITS),
        u64::from(FLOAT_STEP),
    )
}

fn double_value(value: f64) -> Value {
    if value.is_nan() {
        return Value::Missing(Missing::System);
    }
    if value < f64::from_bits(DOUBLE_MISSING_BITS) {
        return Value::Number(value);
    }
    stepped_missing(value.to_bits() - DOUBLE_MISSING_BITS, DOUBLE_STEP)
}
