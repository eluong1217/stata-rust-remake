use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::RangeInclusive;
use std::str::FromStr;
use std::sync::Arc;

use arrow_array::types::{Float32Type, Float64Type, Int16Type, Int32Type, Int8Type};
use arrow_array::{Array, ArrayRef, ArrowPrimitiveType, PrimitiveArray};
use arrow_buffer::{BooleanBufferBuilder, NullBuffer, ScalarBuffer};
use thiserror::Error;

use crate::storage::StorageType;

const CODE_COUNT: u8 = 27;
const BYTE_MISSING: i8 = 101;
const INT_MISSING: i16 = 32741;
const LONG_MISSING: i32 = 2_147_483_621;
const FLOAT_MISSING_BITS: u32 = 0x7f00_0000;
const FLOAT_STEP: u32 = 0x0000_0800;
const DOUBLE_MISSING_BITS: u64 = 0x7fe0_0000_0000_0000;
const DOUBLE_STEP: u64 = 0x0000_0100_0000_0000;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MissingError {
    #[error("{0} invalid missing value code")]
    InvalidCode(String),
    #[error("storage type {0} is not numeric")]
    NotNumeric(StorageType),
    #[error("{value} cannot be stored as {storage_type}")]
    NotRepresentable {
        value: NumericValue,
        storage_type: StorageType,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MissingCode(u8);

impl MissingCode {
    pub const SYSTEM: MissingCode = MissingCode(0);

    pub fn new(index: u8) -> Option<Self> {
        (index < CODE_COUNT).then_some(MissingCode(index))
    }

    pub fn from_letter(letter: char) -> Option<Self> {
        letter
            .is_ascii_lowercase()
            .then(|| MissingCode(letter as u8 - b'a' + 1))
    }

    pub fn all() -> impl Iterator<Item = MissingCode> {
        (0..CODE_COUNT).map(MissingCode)
    }

    pub fn index(self) -> u8 {
        self.0
    }

    pub fn letter(self) -> Option<char> {
        (self.0 > 0).then(|| char::from(b'a' + self.0 - 1))
    }

    pub fn is_extended(self) -> bool {
        self.0 > 0
    }

    pub fn byte_sentinel(self) -> i8 {
        BYTE_MISSING + self.0 as i8
    }

    pub fn int_sentinel(self) -> i16 {
        INT_MISSING + i16::from(self.0)
    }

    pub fn long_sentinel(self) -> i32 {
        LONG_MISSING + i32::from(self.0)
    }

    pub fn float_sentinel(self) -> f32 {
        f32::from_bits(FLOAT_MISSING_BITS + u32::from(self.0) * FLOAT_STEP)
    }

    pub fn double_sentinel(self) -> f64 {
        f64::from_bits(DOUBLE_MISSING_BITS + u64::from(self.0) * DOUBLE_STEP)
    }

    pub fn from_byte(value: i8) -> Option<Self> {
        offset_code(i64::from(value) - i64::from(BYTE_MISSING))
    }

    pub fn from_int(value: i16) -> Option<Self> {
        offset_code(i64::from(value) - i64::from(INT_MISSING))
    }

    pub fn from_long(value: i32) -> Option<Self> {
        offset_code(i64::from(value) - i64::from(LONG_MISSING))
    }

    pub fn from_float(value: f32) -> Option<Self> {
        if value.is_nan() || value.is_infinite() {
            return Some(MissingCode::SYSTEM);
        }
        let bits = value.to_bits();
        if value.is_sign_negative() || bits < FLOAT_MISSING_BITS {
            return None;
        }
        Some(stepped_code(
            u64::from(bits - FLOAT_MISSING_BITS),
            u64::from(FLOAT_STEP),
        ))
    }

    pub fn from_double(value: f64) -> Option<Self> {
        if value.is_nan() || value.is_infinite() {
            return Some(MissingCode::SYSTEM);
        }
        let bits = value.to_bits();
        if value.is_sign_negative() || bits < DOUBLE_MISSING_BITS {
            return None;
        }
        Some(stepped_code(bits - DOUBLE_MISSING_BITS, DOUBLE_STEP))
    }
}

fn offset_code(offset: i64) -> Option<MissingCode> {
    if offset < 0 {
        return None;
    }
    Some(
        u8::try_from(offset)
            .ok()
            .and_then(MissingCode::new)
            .unwrap_or(MissingCode::SYSTEM),
    )
}

fn stepped_code(offset: u64, step: u64) -> MissingCode {
    if offset % step != 0 {
        return MissingCode::SYSTEM;
    }
    u8::try_from(offset / step)
        .ok()
        .and_then(MissingCode::new)
        .unwrap_or(MissingCode::SYSTEM)
}

impl fmt::Display for MissingCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.letter() {
            Some(letter) => write!(f, ".{letter}"),
            None => f.write_str("."),
        }
    }
}

impl FromStr for MissingCode {
    type Err = MissingError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let invalid = || MissingError::InvalidCode(text.to_string());
        let rest = text.strip_prefix('.').ok_or_else(invalid)?;
        let mut letters = rest.chars();
        match (letters.next(), letters.next()) {
            (None, _) => Ok(MissingCode::SYSTEM),
            (Some(letter), None) => MissingCode::from_letter(letter).ok_or_else(invalid),
            _ => Err(invalid()),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct NumericValue(f64);

impl NumericValue {
    pub fn from_f64(value: f64) -> Self {
        match MissingCode::from_double(value) {
            Some(code) => Self::missing(code),
            None if value == 0.0 => NumericValue(0.0),
            None => NumericValue(value),
        }
    }

    pub fn missing(code: MissingCode) -> Self {
        NumericValue(code.double_sentinel())
    }

    pub fn from_byte(value: i8) -> Self {
        MissingCode::from_byte(value).map_or(NumericValue(f64::from(value)), Self::missing)
    }

    pub fn from_int(value: i16) -> Self {
        MissingCode::from_int(value).map_or(NumericValue(f64::from(value)), Self::missing)
    }

    pub fn from_long(value: i32) -> Self {
        MissingCode::from_long(value).map_or(NumericValue(f64::from(value)), Self::missing)
    }

    pub fn from_float(value: f32) -> Self {
        MissingCode::from_float(value).map_or(Self::from_f64(f64::from(value)), Self::missing)
    }

    pub fn is_missing(self) -> bool {
        self.missing_code().is_some()
    }

    pub fn missing_code(self) -> Option<MissingCode> {
        MissingCode::from_double(self.0)
    }

    pub fn as_number(self) -> Option<f64> {
        (!self.is_missing()).then_some(self.0)
    }

    pub fn to_f64(self) -> f64 {
        self.0
    }
}

impl From<MissingCode> for NumericValue {
    fn from(code: MissingCode) -> Self {
        Self::missing(code)
    }
}

impl From<f64> for NumericValue {
    fn from(value: f64) -> Self {
        Self::from_f64(value)
    }
}

impl PartialEq for NumericValue {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for NumericValue {}

impl PartialOrd for NumericValue {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for NumericValue {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl Hash for NumericValue {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.to_bits().hash(state);
    }
}

impl fmt::Display for NumericValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.missing_code() {
            Some(code) => code.fmt(f),
            None => self.0.fmt(f),
        }
    }
}

pub fn compare_strings(left: &str, right: &str) -> Ordering {
    left.as_bytes().cmp(right.as_bytes())
}

#[derive(Debug, Clone, Copy)]
pub enum NumericColumn<'a> {
    Byte(&'a PrimitiveArray<Int8Type>),
    Int(&'a PrimitiveArray<Int16Type>),
    Long(&'a PrimitiveArray<Int32Type>),
    Float(&'a PrimitiveArray<Float32Type>),
    Double(&'a PrimitiveArray<Float64Type>),
}

impl<'a> NumericColumn<'a> {
    pub fn new(array: &'a dyn Array) -> Option<Self> {
        let any = array.as_any();
        any.downcast_ref()
            .map(NumericColumn::Byte)
            .or_else(|| any.downcast_ref().map(NumericColumn::Int))
            .or_else(|| any.downcast_ref().map(NumericColumn::Long))
            .or_else(|| any.downcast_ref().map(NumericColumn::Float))
            .or_else(|| any.downcast_ref().map(NumericColumn::Double))
    }

    pub fn len(&self) -> usize {
        self.array().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn value(&self, row: usize) -> NumericValue {
        let value = self.raw_value(row);
        if self.array().is_valid(row) || value.is_missing() {
            value
        } else {
            NumericValue::missing(MissingCode::SYSTEM)
        }
    }

    pub fn values(&self) -> impl Iterator<Item = NumericValue> + '_ {
        (0..self.len()).map(|row| self.value(row))
    }

    fn array(&self) -> &'a dyn Array {
        match *self {
            NumericColumn::Byte(array) => array,
            NumericColumn::Int(array) => array,
            NumericColumn::Long(array) => array,
            NumericColumn::Float(array) => array,
            NumericColumn::Double(array) => array,
        }
    }

    fn raw_value(&self, row: usize) -> NumericValue {
        match *self {
            NumericColumn::Byte(array) => NumericValue::from_byte(array.value(row)),
            NumericColumn::Int(array) => NumericValue::from_int(array.value(row)),
            NumericColumn::Long(array) => NumericValue::from_long(array.value(row)),
            NumericColumn::Float(array) => NumericValue::from_float(array.value(row)),
            NumericColumn::Double(array) => NumericValue::from_f64(array.value(row)),
        }
    }
}

pub fn numeric_array(
    storage_type: StorageType,
    values: &[NumericValue],
) -> Result<ArrayRef, MissingError> {
    let mut builder = NumericBuilder::new(storage_type, values.len())?;
    for &value in values {
        builder.push(value)?;
    }
    Ok(builder.finish())
}

pub struct TypedBuilder<T: ArrowPrimitiveType> {
    slots: Vec<T::Native>,
    validity: BooleanBufferBuilder,
    storage_type: StorageType,
    encode_one: fn(NumericValue) -> Option<T::Native>,
}

impl<T: ArrowPrimitiveType> TypedBuilder<T> {
    fn new(
        storage_type: StorageType,
        capacity: usize,
        encode_one: fn(NumericValue) -> Option<T::Native>,
    ) -> Self {
        TypedBuilder {
            slots: Vec::with_capacity(capacity),
            validity: BooleanBufferBuilder::new(capacity),
            storage_type,
            encode_one,
        }
    }

    fn push(&mut self, value: NumericValue) -> Result<(), MissingError> {
        let slot = (self.encode_one)(value).ok_or(MissingError::NotRepresentable {
            value,
            storage_type: self.storage_type,
        })?;
        self.slots.push(slot);
        self.validity.append(!value.is_missing());
        Ok(())
    }

    fn finish(mut self) -> ArrayRef {
        let nulls = NullBuffer::new(self.validity.finish());
        Arc::new(PrimitiveArray::<T>::new(
            ScalarBuffer::from(self.slots),
            Some(nulls),
        ))
    }
}

pub enum NumericBuilder {
    Byte(TypedBuilder<Int8Type>),
    Int(TypedBuilder<Int16Type>),
    Long(TypedBuilder<Int32Type>),
    Float(TypedBuilder<Float32Type>),
    Double(TypedBuilder<Float64Type>),
}

impl NumericBuilder {
    pub fn new(storage_type: StorageType, capacity: usize) -> Result<Self, MissingError> {
        Ok(match storage_type {
            StorageType::Byte => {
                NumericBuilder::Byte(TypedBuilder::new(storage_type, capacity, encode_byte))
            }
            StorageType::Int => {
                NumericBuilder::Int(TypedBuilder::new(storage_type, capacity, encode_int))
            }
            StorageType::Long => {
                NumericBuilder::Long(TypedBuilder::new(storage_type, capacity, encode_long))
            }
            StorageType::Float => {
                NumericBuilder::Float(TypedBuilder::new(storage_type, capacity, encode_float))
            }
            StorageType::Double => {
                NumericBuilder::Double(TypedBuilder::new(storage_type, capacity, encode_double))
            }
            StorageType::Str(_) | StorageType::StrL => {
                return Err(MissingError::NotNumeric(storage_type))
            }
        })
    }

    pub fn push(&mut self, value: NumericValue) -> Result<(), MissingError> {
        match self {
            NumericBuilder::Byte(builder) => builder.push(value),
            NumericBuilder::Int(builder) => builder.push(value),
            NumericBuilder::Long(builder) => builder.push(value),
            NumericBuilder::Float(builder) => builder.push(value),
            NumericBuilder::Double(builder) => builder.push(value),
        }
    }

    pub fn finish(self) -> ArrayRef {
        match self {
            NumericBuilder::Byte(builder) => builder.finish(),
            NumericBuilder::Int(builder) => builder.finish(),
            NumericBuilder::Long(builder) => builder.finish(),
            NumericBuilder::Float(builder) => builder.finish(),
            NumericBuilder::Double(builder) => builder.finish(),
        }
    }
}

fn encode_integer<N: TryFrom<i64>>(
    value: NumericValue,
    valid: RangeInclusive<i64>,
    sentinel: impl Fn(MissingCode) -> N,
) -> Option<N> {
    if let Some(code) = value.missing_code() {
        return Some(sentinel(code));
    }
    let number = value.to_f64();
    let in_range = number >= *valid.start() as f64 && number <= *valid.end() as f64;
    if number.fract() != 0.0 || !in_range {
        return None;
    }
    N::try_from(number as i64).ok()
}

fn encode_byte(value: NumericValue) -> Option<i8> {
    let max = i64::from(BYTE_MISSING) - 1;
    encode_integer(value, -127..=max, MissingCode::byte_sentinel)
}

fn encode_int(value: NumericValue) -> Option<i16> {
    let max = i64::from(INT_MISSING) - 1;
    encode_integer(value, -32_767..=max, MissingCode::int_sentinel)
}

fn encode_long(value: NumericValue) -> Option<i32> {
    let max = i64::from(LONG_MISSING) - 1;
    encode_integer(value, -2_147_483_647..=max, MissingCode::long_sentinel)
}

fn encode_float(value: NumericValue) -> Option<f32> {
    if let Some(code) = value.missing_code() {
        return Some(code.float_sentinel());
    }
    let narrowed = value.to_f64() as f32;
    (narrowed.is_finite() && MissingCode::from_float(narrowed).is_none()).then_some(narrowed)
}

fn encode_double(value: NumericValue) -> Option<f64> {
    Some(value.to_f64())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(text: &str) -> MissingCode {
        text.parse().unwrap()
    }

    #[test]
    fn parses_and_displays_codes() {
        assert_eq!(code("."), MissingCode::SYSTEM);
        assert_eq!(code(".a").index(), 1);
        assert_eq!(code(".z").index(), 26);
        assert_eq!(code(".q").to_string(), ".q");
        assert_eq!(MissingCode::SYSTEM.to_string(), ".");
        for bad in ["", "a", "..", ".A", ".aa", ".1", " ."] {
            assert!(bad.parse::<MissingCode>().is_err(), "{bad}");
        }
        assert_eq!(MissingCode::all().count(), 27);
        assert_eq!(MissingCode::new(27), None);
    }

    #[test]
    fn sentinels_follow_dta_layout() {
        assert_eq!(MissingCode::SYSTEM.byte_sentinel(), 101);
        assert_eq!(code(".z").byte_sentinel(), 127);
        assert_eq!(MissingCode::SYSTEM.int_sentinel(), 32741);
        assert_eq!(code(".z").int_sentinel(), 32767);
        assert_eq!(MissingCode::SYSTEM.long_sentinel(), 2_147_483_621);
        assert_eq!(code(".z").long_sentinel(), i32::MAX);
        assert_eq!(MissingCode::SYSTEM.float_sentinel().to_bits(), 0x7f00_0000);
        assert_eq!(code(".a").float_sentinel().to_bits(), 0x7f00_0800);
        assert_eq!(
            MissingCode::SYSTEM.double_sentinel().to_bits(),
            0x7fe0_0000_0000_0000
        );
        assert_eq!(
            code(".a").double_sentinel().to_bits(),
            0x7fe0_0100_0000_0000
        );
    }

    #[test]
    fn decodes_integer_boundaries() {
        assert_eq!(MissingCode::from_byte(100), None);
        assert_eq!(MissingCode::from_byte(-127), None);
        assert_eq!(MissingCode::from_byte(101), Some(MissingCode::SYSTEM));
        assert_eq!(MissingCode::from_int(32740), None);
        assert_eq!(MissingCode::from_int(32742), Some(code(".a")));
        assert_eq!(MissingCode::from_long(2_147_483_620), None);
        assert_eq!(MissingCode::from_long(i32::MAX), Some(code(".z")));
    }

    #[test]
    fn decodes_floating_values() {
        assert_eq!(MissingCode::from_double(8.988e307), None);
        assert_eq!(MissingCode::from_double(-1e308), None);
        assert_eq!(
            MissingCode::from_double(f64::NAN),
            Some(MissingCode::SYSTEM)
        );
        assert_eq!(
            MissingCode::from_double(f64::INFINITY),
            Some(MissingCode::SYSTEM)
        );
        assert_eq!(MissingCode::from_float(1.7e38), None);
        assert_eq!(MissingCode::from_float(f32::NAN), Some(MissingCode::SYSTEM));
        let between = f64::from_bits(0x7fe0_0000_0000_0001);
        assert_eq!(MissingCode::from_double(between), Some(MissingCode::SYSTEM));
    }

    #[test]
    fn orders_numbers_below_missing_codes() {
        let dot = NumericValue::missing(MissingCode::SYSTEM);
        let a = NumericValue::missing(code(".a"));
        let z = NumericValue::missing(code(".z"));
        let big = NumericValue::from_f64(8.988e307);
        assert!(NumericValue::from_f64(-1e300) < big);
        assert!(big < dot);
        assert!(dot < a);
        assert!(a < z);
        assert_eq!(NumericValue::from_f64(-0.0), NumericValue::from_f64(0.0));
        assert_eq!(NumericValue::from_f64(f64::NAN), dot);
        assert_eq!(
            NumericValue::from_float(code(".b").float_sentinel()),
            NumericValue::missing(code(".b"))
        );
    }

    #[test]
    fn displays_values() {
        assert_eq!(NumericValue::missing(code(".c")).to_string(), ".c");
        assert_eq!(NumericValue::from_f64(1.5).to_string(), "1.5");
        assert_eq!(NumericValue::from_f64(1.5).as_number(), Some(1.5));
        assert_eq!(NumericValue::missing(MissingCode::SYSTEM).as_number(), None);
    }

    #[test]
    fn compares_strings_bytewise_with_empty_first() {
        assert_eq!(compare_strings("", "A"), Ordering::Less);
        assert_eq!(compare_strings("Z", "a"), Ordering::Less);
        assert_eq!(compare_strings("ab", "b"), Ordering::Less);
        assert_eq!(compare_strings("a", "a"), Ordering::Equal);
    }

    #[test]
    fn null_slot_without_sentinel_reads_as_system_missing() {
        let array = PrimitiveArray::<Int8Type>::new(
            ScalarBuffer::from(vec![0_i8, 103, 5]),
            Some(NullBuffer::from(vec![false, false, true])),
        );
        let column = NumericColumn::new(&array).unwrap();
        let values: Vec<_> = column.values().collect();
        assert_eq!(values[0], NumericValue::missing(MissingCode::SYSTEM));
        assert_eq!(values[1], NumericValue::missing(code(".b")));
        assert_eq!(values[2], NumericValue::from_f64(5.0));
    }

    #[test]
    fn encodes_and_reads_back_every_numeric_type() {
        let values = [
            NumericValue::from_f64(-3.0),
            NumericValue::missing(code(".k")),
            NumericValue::from_f64(42.0),
            NumericValue::missing(MissingCode::SYSTEM),
        ];
        for storage_type in [
            StorageType::Byte,
            StorageType::Int,
            StorageType::Long,
            StorageType::Float,
            StorageType::Double,
        ] {
            let array = numeric_array(storage_type, &values).unwrap();
            assert_eq!(array.data_type(), &storage_type.arrow_type());
            assert_eq!(array.null_count(), 2);
            let column = NumericColumn::new(array.as_ref()).unwrap();
            assert_eq!(column.values().collect::<Vec<_>>(), values);
        }
    }

    #[test]
    fn rejects_unrepresentable_values() {
        let too_big = [NumericValue::from_f64(101.0)];
        assert!(matches!(
            numeric_array(StorageType::Byte, &too_big),
            Err(MissingError::NotRepresentable { .. })
        ));
        let fractional = [NumericValue::from_f64(1.5)];
        assert!(numeric_array(StorageType::Long, &fractional).is_err());
        let huge = [NumericValue::from_f64(1e39)];
        assert!(numeric_array(StorageType::Float, &huge).is_err());
        assert_eq!(
            numeric_array(StorageType::Str(3), &[]).unwrap_err(),
            MissingError::NotNumeric(StorageType::Str(3))
        );
    }
}
