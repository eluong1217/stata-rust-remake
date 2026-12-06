use std::io::Read;

use crate::bytes::{read_u16, read_u32, read_vec};
use crate::error::DtaError;
use crate::header::{read_header, ByteOrder, Header, Layout, Release};

const TAGGED_MAP_LEN: usize = 112;
const BINARY_BYTE: u8 = 251;
const BINARY_INT: u8 = 252;
const BINARY_LONG: u8 = 253;
const BINARY_FLOAT: u8 = 254;
const BINARY_DOUBLE: u8 = 255;
pub(crate) const TAGGED_STRL: u16 = 32768;
pub(crate) const TAGGED_DOUBLE: u16 = 65526;
pub(crate) const TAGGED_FLOAT: u16 = 65527;
pub(crate) const TAGGED_LONG: u16 = 65528;
pub(crate) const TAGGED_INT: u16 = 65529;
pub(crate) const TAGGED_BYTE: u16 = 65530;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarType {
    Byte,
    Int,
    Long,
    Float,
    Double,
    Str(u16),
    StrL,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    pub name: String,
    pub var_type: VarType,
    pub format: String,
    pub value_label: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Metadata {
    pub header: Header,
    pub dataset_label: String,
    pub timestamp: String,
    pub variables: Vec<Variable>,
    pub sort_order: Vec<usize>,
}

struct Widths {
    name: usize,
    format: usize,
    label: usize,
    sort_entry: usize,
}

fn widths(release: Release) -> Widths {
    let (name, format, label, sort_entry) = match release {
        Release::V113 => (33, 12, 81, 2),
        Release::V114 | Release::V115 | Release::V117 => (33, 49, 81, 2),
        Release::V118 => (129, 57, 321, 2),
        Release::V119 => (129, 57, 321, 4),
    };
    Widths {
        name,
        format,
        label,
        sort_entry,
    }
}

pub fn read_metadata<R: Read>(reader: &mut R) -> Result<Metadata, DtaError> {
    let header = read_header(reader)?;
    let order = header.byte_order;
    let release = header.release;
    let count = header.variable_count as usize;
    let widths = widths(release);
    let tagged = release.layout() == Layout::Tagged;

    if tagged {
        skip_tagged_map(reader)?;
    }
    section_open(reader, tagged, "variable_types")?;
    let types = read_types(reader, release, order, count)?;
    section_close(reader, tagged, "variable_types")?;
    section_open(reader, tagged, "varnames")?;
    let names = read_strings(reader, release, count, widths.name)?;
    section_close(reader, tagged, "varnames")?;
    section_open(reader, tagged, "sortlist")?;
    let sort_order = read_sort_order(reader, order, count, widths.sort_entry)?;
    section_close(reader, tagged, "sortlist")?;
    section_open(reader, tagged, "formats")?;
    let formats = read_strings(reader, release, count, widths.format)?;
    section_close(reader, tagged, "formats")?;
    section_open(reader, tagged, "value_label_names")?;
    let value_labels = read_strings(reader, release, count, widths.name)?;
    section_close(reader, tagged, "value_label_names")?;
    section_open(reader, tagged, "variable_labels")?;
    let labels = read_strings(reader, release, count, widths.label)?;
    section_close(reader, tagged, "variable_labels")?;

    let variables = types
        .into_iter()
        .zip(names)
        .zip(formats)
        .zip(value_labels)
        .zip(labels)
        .map(
            |((((var_type, name), format), value_label), label)| Variable {
                name,
                var_type,
                format,
                value_label,
                label,
            },
        )
        .collect();
    Ok(Metadata {
        dataset_label: decode_text(release, &header.label),
        timestamp: decode_text(release, &header.timestamp),
        header,
        variables,
        sort_order,
    })
}

fn section_open<R: Read>(reader: &mut R, tagged: bool, name: &str) -> Result<(), DtaError> {
    if tagged {
        expect_tag(reader, &format!("<{name}>"))?;
    }
    Ok(())
}

fn section_close<R: Read>(reader: &mut R, tagged: bool, name: &str) -> Result<(), DtaError> {
    if tagged {
        expect_tag(reader, &format!("</{name}>"))?;
    }
    Ok(())
}

pub(crate) fn expect_tag<R: Read>(reader: &mut R, expected: &str) -> Result<(), DtaError> {
    let found = read_vec(reader, expected.len())?;
    if found == expected.as_bytes() {
        Ok(())
    } else {
        Err(DtaError::UnexpectedTag {
            expected: expected.to_string(),
            found: String::from_utf8_lossy(&found).into_owned(),
        })
    }
}

fn skip_tagged_map<R: Read>(reader: &mut R) -> Result<(), DtaError> {
    expect_tag(reader, "<map>")?;
    read_vec(reader, TAGGED_MAP_LEN)?;
    expect_tag(reader, "</map>")
}

fn read_types<R: Read>(
    reader: &mut R,
    release: Release,
    order: ByteOrder,
    count: usize,
) -> Result<Vec<VarType>, DtaError> {
    match release.layout() {
        Layout::Binary => read_vec(reader, count)?
            .into_iter()
            .map(binary_type)
            .collect(),
        Layout::Tagged => read_vec(reader, count.saturating_mul(2))?
            .chunks_exact(2)
            .map(|pair| tagged_type(decode_u16(order, [pair[0], pair[1]])))
            .collect(),
    }
}

fn binary_type(code: u8) -> Result<VarType, DtaError> {
    match code {
        BINARY_BYTE => Ok(VarType::Byte),
        BINARY_INT => Ok(VarType::Int),
        BINARY_LONG => Ok(VarType::Long),
        BINARY_FLOAT => Ok(VarType::Float),
        BINARY_DOUBLE => Ok(VarType::Double),
        1..=244 => Ok(VarType::Str(u16::from(code))),
        other => Err(DtaError::InvalidVariableType(u16::from(other))),
    }
}

fn tagged_type(code: u16) -> Result<VarType, DtaError> {
    match code {
        TAGGED_BYTE => Ok(VarType::Byte),
        TAGGED_INT => Ok(VarType::Int),
        TAGGED_LONG => Ok(VarType::Long),
        TAGGED_FLOAT => Ok(VarType::Float),
        TAGGED_DOUBLE => Ok(VarType::Double),
        TAGGED_STRL => Ok(VarType::StrL),
        1..=2045 => Ok(VarType::Str(code)),
        other => Err(DtaError::InvalidVariableType(other)),
    }
}

fn decode_u16(order: ByteOrder, raw: [u8; 2]) -> u16 {
    match order {
        ByteOrder::Msf => u16::from_be_bytes(raw),
        ByteOrder::Lsf => u16::from_le_bytes(raw),
    }
}

fn read_strings<R: Read>(
    reader: &mut R,
    release: Release,
    count: usize,
    width: usize,
) -> Result<Vec<String>, DtaError> {
    let raw = read_vec(reader, count.saturating_mul(width))?;
    Ok(raw
        .chunks_exact(width)
        .map(|field| decode_text(release, field))
        .collect())
}

fn read_sort_order<R: Read>(
    reader: &mut R,
    order: ByteOrder,
    count: usize,
    entry_width: usize,
) -> Result<Vec<usize>, DtaError> {
    let mut sort_order = Vec::new();
    let mut terminated = false;
    for _ in 0..=count {
        let entry = if entry_width == 4 {
            read_u32(reader, order)?
        } else {
            u32::from(read_u16(reader, order)?)
        };
        if terminated || entry == 0 {
            terminated = true;
            continue;
        }
        if entry as usize > count {
            return Err(DtaError::InvalidSortOrder(entry));
        }
        sort_order.push(entry as usize - 1);
    }
    Ok(sort_order)
}

pub(crate) fn decode_text(release: Release, field: &[u8]) -> String {
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    let text = &field[..end];
    match release {
        Release::V118 | Release::V119 => String::from_utf8_lossy(text).into_owned(),
        _ => text.iter().map(|&b| char::from(b)).collect(),
    }
}
