use std::collections::HashMap;
use std::io::Read;

use crate::bytes::{read_array, read_u32, read_u64, read_u8, read_vec};
use crate::error::DtaError;
use crate::header::{ByteOrder, Layout, Release};
use crate::metadata::{decode_text, expect_tag, Metadata};

const GSO_MAGIC: &[u8; 3] = b"GSO";
const GSO_BINARY: u8 = 129;
const GSO_TEXT: u8 = 130;
const V118_VARIABLE_BITS: u32 = 16;
const V119_VARIABLE_BITS: u32 = 24;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StrL {
    Text(String),
    Binary(Vec<u8>),
}

static EMPTY: StrL = StrL::Text(String::new());

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StrLs {
    entries: HashMap<(u32, u64), StrL>,
}

impl StrLs {
    pub fn resolve(&self, metadata: &Metadata, reference: &[u8; 8]) -> Result<&StrL, DtaError> {
        let key = split_reference(
            metadata.header.release,
            metadata.header.byte_order,
            reference,
        );
        if key == (0, 0) {
            return Ok(&EMPTY);
        }
        self.entries.get(&key).ok_or(DtaError::MissingStrL {
            variable: key.0,
            observation: key.1,
        })
    }
}

fn split_reference(release: Release, order: ByteOrder, reference: &[u8; 8]) -> (u32, u64) {
    let word = |bytes: &[u8]| {
        let mut word = [0u8; 4];
        word.copy_from_slice(bytes);
        match order {
            ByteOrder::Msf => u32::from_be_bytes(word),
            ByteOrder::Lsf => u32::from_le_bytes(word),
        }
    };
    let packed = |variable_bits: u32| {
        let raw = match order {
            ByteOrder::Msf => u64::from_be_bytes(*reference),
            ByteOrder::Lsf => u64::from_le_bytes(*reference),
        };
        (
            (raw & ((1 << variable_bits) - 1)) as u32,
            raw >> variable_bits,
        )
    };
    match release {
        Release::V118 => packed(V118_VARIABLE_BITS),
        Release::V119 => packed(V119_VARIABLE_BITS),
        _ => (word(&reference[..4]), u64::from(word(&reference[4..]))),
    }
}

pub fn read_strls<R: Read>(reader: &mut R, metadata: &Metadata) -> Result<StrLs, DtaError> {
    let release = metadata.header.release;
    let mut strls = StrLs::default();
    if release.layout() != Layout::Tagged {
        return Ok(strls);
    }
    let order = metadata.header.byte_order;
    expect_tag(reader, "<strls>")?;
    loop {
        let opening = read_array::<3, R>(reader)?;
        if &opening == b"</s" {
            expect_tag(reader, "trls>")?;
            return Ok(strls);
        }
        if &opening != GSO_MAGIC {
            return Err(DtaError::UnexpectedTag {
                expected: "GSO".to_string(),
                found: String::from_utf8_lossy(&opening).into_owned(),
            });
        }
        let variable = read_u32(reader, order)?;
        let observation = match release {
            Release::V117 => u64::from(read_u32(reader, order)?),
            _ => read_u64(reader, order)?,
        };
        let kind = read_u8(reader)?;
        let len = read_u32(reader, order)?;
        let bytes = read_vec(reader, len as usize)?;
        let entry = match kind {
            GSO_BINARY => StrL::Binary(bytes),
            GSO_TEXT => StrL::Text(decode_text(release, &bytes)),
            other => return Err(DtaError::InvalidStrLType(other)),
        };
        strls.entries.insert((variable, observation), entry);
    }
}
