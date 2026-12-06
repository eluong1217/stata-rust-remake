use std::io::Read;

use crate::error::DtaError;
use crate::header::ByteOrder;

pub(crate) fn read_array<const N: usize, R: Read>(reader: &mut R) -> Result<[u8; N], DtaError> {
    let mut buffer = [0u8; N];
    reader.read_exact(&mut buffer)?;
    Ok(buffer)
}

pub(crate) fn read_vec<R: Read>(reader: &mut R, len: usize) -> Result<Vec<u8>, DtaError> {
    let mut buffer = Vec::new();
    reader.take(len as u64).read_to_end(&mut buffer)?;
    if buffer.len() < len {
        return Err(DtaError::Truncated);
    }
    Ok(buffer)
}

pub(crate) fn read_u8<R: Read>(reader: &mut R) -> Result<u8, DtaError> {
    Ok(read_array::<1, R>(reader)?[0])
}

pub(crate) fn read_u16<R: Read>(reader: &mut R, order: ByteOrder) -> Result<u16, DtaError> {
    let raw = read_array::<2, R>(reader)?;
    Ok(match order {
        ByteOrder::Msf => u16::from_be_bytes(raw),
        ByteOrder::Lsf => u16::from_le_bytes(raw),
    })
}

pub(crate) fn read_u32<R: Read>(reader: &mut R, order: ByteOrder) -> Result<u32, DtaError> {
    let raw = read_array::<4, R>(reader)?;
    Ok(match order {
        ByteOrder::Msf => u32::from_be_bytes(raw),
        ByteOrder::Lsf => u32::from_le_bytes(raw),
    })
}

pub(crate) fn read_u64<R: Read>(reader: &mut R, order: ByteOrder) -> Result<u64, DtaError> {
    let raw = read_array::<8, R>(reader)?;
    Ok(match order {
        ByteOrder::Msf => u64::from_be_bytes(raw),
        ByteOrder::Lsf => u64::from_le_bytes(raw),
    })
}
