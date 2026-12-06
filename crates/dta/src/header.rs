use std::io::Read;

use crate::bytes::{read_array, read_u16, read_u32, read_u64, read_u8, read_vec};
use crate::error::DtaError;

const BINARY_LABEL_LEN: usize = 81;
const BINARY_TIMESTAMP_LEN: usize = 18;
const BINARY_FILETYPE: u8 = 1;
const LEGACY_RELEASES: std::ops::RangeInclusive<u8> = 100..=116;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    V113,
    V114,
    V115,
    V117,
    V118,
    V119,
}

impl Release {
    pub fn from_number(number: u16) -> Result<Self, DtaError> {
        match number {
            113 => Ok(Release::V113),
            114 => Ok(Release::V114),
            115 => Ok(Release::V115),
            117 => Ok(Release::V117),
            118 => Ok(Release::V118),
            119 => Ok(Release::V119),
            other => Err(DtaError::UnsupportedRelease(other)),
        }
    }

    pub fn number(self) -> u16 {
        match self {
            Release::V113 => 113,
            Release::V114 => 114,
            Release::V115 => 115,
            Release::V117 => 117,
            Release::V118 => 118,
            Release::V119 => 119,
        }
    }

    pub fn layout(self) -> Layout {
        match self {
            Release::V113 | Release::V114 | Release::V115 => Layout::Binary,
            Release::V117 | Release::V118 | Release::V119 => Layout::Tagged,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Binary,
    Tagged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteOrder {
    Msf,
    Lsf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub release: Release,
    pub byte_order: ByteOrder,
    pub variable_count: u32,
    pub observation_count: u64,
    pub label: Vec<u8>,
    pub timestamp: Vec<u8>,
}

impl Header {
    pub fn layout(&self) -> Layout {
        self.release.layout()
    }
}

pub fn read_header<R: Read>(reader: &mut R) -> Result<Header, DtaError> {
    let first = read_u8(reader)?;
    if first == b'<' {
        read_tagged_header(reader)
    } else {
        read_binary_header(reader, first)
    }
}

fn read_binary_header<R: Read>(reader: &mut R, release_byte: u8) -> Result<Header, DtaError> {
    if !LEGACY_RELEASES.contains(&release_byte) {
        return Err(DtaError::NotDta(release_byte));
    }
    let release = Release::from_number(u16::from(release_byte))?;
    let byte_order = binary_byte_order(read_u8(reader)?)?;
    let filetype = read_u8(reader)?;
    if filetype != BINARY_FILETYPE {
        return Err(DtaError::UnsupportedFileType(filetype));
    }
    read_u8(reader)?;
    let variable_count = u32::from(read_u16(reader, byte_order)?);
    let observation_count = u64::from(read_u32(reader, byte_order)?);
    let label = read_vec(reader, BINARY_LABEL_LEN)?;
    let timestamp = read_vec(reader, BINARY_TIMESTAMP_LEN)?;
    Ok(Header {
        release,
        byte_order,
        variable_count,
        observation_count,
        label,
        timestamp,
    })
}

fn binary_byte_order(marker: u8) -> Result<ByteOrder, DtaError> {
    match marker {
        1 => Ok(ByteOrder::Msf),
        2 => Ok(ByteOrder::Lsf),
        other => Err(DtaError::UnknownByteOrder(other.to_string())),
    }
}

fn read_tagged_header<R: Read>(reader: &mut R) -> Result<Header, DtaError> {
    expect_tag(reader, "stata_dta>")?;
    expect_tag(reader, "<header>")?;
    expect_tag(reader, "<release>")?;
    let release = tagged_release(read_array::<3, R>(reader)?)?;
    expect_tag(reader, "</release>")?;
    expect_tag(reader, "<byteorder>")?;
    let byte_order = tagged_byte_order(read_array::<3, R>(reader)?)?;
    expect_tag(reader, "</byteorder>")?;
    expect_tag(reader, "<K>")?;
    let variable_count = read_variable_count(reader, release, byte_order)?;
    expect_tag(reader, "</K>")?;
    expect_tag(reader, "<N>")?;
    let observation_count = read_observation_count(reader, release, byte_order)?;
    expect_tag(reader, "</N>")?;
    expect_tag(reader, "<label>")?;
    let label_len = read_label_len(reader, release, byte_order)?;
    let label = read_vec(reader, label_len)?;
    expect_tag(reader, "</label>")?;
    expect_tag(reader, "<timestamp>")?;
    let timestamp_len = usize::from(read_u8(reader)?);
    let timestamp = read_vec(reader, timestamp_len)?;
    expect_tag(reader, "</timestamp>")?;
    expect_tag(reader, "</header>")?;
    Ok(Header {
        release,
        byte_order,
        variable_count,
        observation_count,
        label,
        timestamp,
    })
}

fn expect_tag<R: Read>(reader: &mut R, expected: &str) -> Result<(), DtaError> {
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

fn tagged_release(raw: [u8; 3]) -> Result<Release, DtaError> {
    let text = String::from_utf8_lossy(&raw).into_owned();
    if !raw.iter().all(u8::is_ascii_digit) {
        return Err(DtaError::InvalidRelease(text));
    }
    let number = text
        .parse::<u16>()
        .map_err(|_| DtaError::InvalidRelease(text.clone()))?;
    let release = Release::from_number(number)?;
    match release.layout() {
        Layout::Tagged => Ok(release),
        Layout::Binary => Err(DtaError::UnsupportedRelease(number)),
    }
}

fn tagged_byte_order(raw: [u8; 3]) -> Result<ByteOrder, DtaError> {
    match &raw {
        b"MSF" => Ok(ByteOrder::Msf),
        b"LSF" => Ok(ByteOrder::Lsf),
        _ => Err(DtaError::UnknownByteOrder(
            String::from_utf8_lossy(&raw).into_owned(),
        )),
    }
}

fn read_variable_count<R: Read>(
    reader: &mut R,
    release: Release,
    order: ByteOrder,
) -> Result<u32, DtaError> {
    match release {
        Release::V119 => read_u32(reader, order),
        _ => Ok(u32::from(read_u16(reader, order)?)),
    }
}

fn read_observation_count<R: Read>(
    reader: &mut R,
    release: Release,
    order: ByteOrder,
) -> Result<u64, DtaError> {
    match release {
        Release::V117 => Ok(u64::from(read_u32(reader, order)?)),
        _ => read_u64(reader, order),
    }
}

fn read_label_len<R: Read>(
    reader: &mut R,
    release: Release,
    order: ByteOrder,
) -> Result<usize, DtaError> {
    match release {
        Release::V117 => Ok(usize::from(read_u8(reader)?)),
        _ => Ok(usize::from(read_u16(reader, order)?)),
    }
}
