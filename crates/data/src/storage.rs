use std::fmt;
use std::str::FromStr;

use arrow_schema::DataType;

use crate::error::DataError;

pub const MAX_STR_LEN: u16 = 2045;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StorageType {
    Byte,
    Int,
    Long,
    Float,
    Double,
    Str(u16),
    StrL,
}

impl StorageType {
    pub fn fixed_str(len: u16) -> Result<Self, DataError> {
        if (1..=MAX_STR_LEN).contains(&len) {
            Ok(StorageType::Str(len))
        } else {
            Err(DataError::InvalidStorageType(format!("str{len}")))
        }
    }

    pub fn is_numeric(self) -> bool {
        !self.is_string()
    }

    pub fn is_string(self) -> bool {
        matches!(self, StorageType::Str(_) | StorageType::StrL)
    }

    pub fn is_integer(self) -> bool {
        matches!(
            self,
            StorageType::Byte | StorageType::Int | StorageType::Long
        )
    }

    pub fn is_floating(self) -> bool {
        matches!(self, StorageType::Float | StorageType::Double)
    }

    pub fn arrow_type(self) -> DataType {
        match self {
            StorageType::Byte => DataType::Int8,
            StorageType::Int => DataType::Int16,
            StorageType::Long => DataType::Int32,
            StorageType::Float => DataType::Float32,
            StorageType::Double => DataType::Float64,
            StorageType::Str(_) => DataType::Utf8,
            StorageType::StrL => DataType::LargeUtf8,
        }
    }

    pub fn default_format(self) -> String {
        match self {
            StorageType::Byte | StorageType::Int => "%8.0g".to_string(),
            StorageType::Long => "%12.0g".to_string(),
            StorageType::Float => "%9.0g".to_string(),
            StorageType::Double => "%10.0g".to_string(),
            StorageType::Str(len) => format!("%{}s", len.max(9)),
            StorageType::StrL => "%9s".to_string(),
        }
    }
}

impl fmt::Display for StorageType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StorageType::Byte => f.write_str("byte"),
            StorageType::Int => f.write_str("int"),
            StorageType::Long => f.write_str("long"),
            StorageType::Float => f.write_str("float"),
            StorageType::Double => f.write_str("double"),
            StorageType::Str(len) => write!(f, "str{len}"),
            StorageType::StrL => f.write_str("strL"),
        }
    }
}

impl FromStr for StorageType {
    type Err = DataError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "byte" => Ok(StorageType::Byte),
            "int" => Ok(StorageType::Int),
            "long" => Ok(StorageType::Long),
            "float" => Ok(StorageType::Float),
            "double" => Ok(StorageType::Double),
            "strL" => Ok(StorageType::StrL),
            _ => parse_fixed_str(text),
        }
    }
}

fn parse_fixed_str(text: &str) -> Result<StorageType, DataError> {
    let invalid = || DataError::InvalidStorageType(text.to_string());
    let digits = text.strip_prefix("str").ok_or_else(invalid)?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(invalid());
    }
    let len: u16 = digits.parse().map_err(|_| invalid())?;
    StorageType::fixed_str(len).map_err(|_| invalid())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_displays_round_trip() {
        for name in [
            "byte", "int", "long", "float", "double", "str1", "str2045", "strL",
        ] {
            let parsed: StorageType = name.parse().unwrap();
            assert_eq!(parsed.to_string(), name);
        }
    }

    #[test]
    fn rejects_invalid_storage_types() {
        for name in ["str0", "str2046", "str", "strl", "str+5", "Byte", "real"] {
            assert!(name.parse::<StorageType>().is_err(), "{name}");
        }
    }

    #[test]
    fn classifies_types() {
        assert!(StorageType::Byte.is_numeric());
        assert!(StorageType::Byte.is_integer());
        assert!(!StorageType::Byte.is_floating());
        assert!(StorageType::Double.is_floating());
        assert!(!StorageType::Double.is_integer());
        assert!(StorageType::Str(5).is_string());
        assert!(StorageType::StrL.is_string());
        assert!(!StorageType::StrL.is_numeric());
    }

    #[test]
    fn maps_to_arrow_types() {
        assert_eq!(StorageType::Byte.arrow_type(), DataType::Int8);
        assert_eq!(StorageType::Int.arrow_type(), DataType::Int16);
        assert_eq!(StorageType::Long.arrow_type(), DataType::Int32);
        assert_eq!(StorageType::Float.arrow_type(), DataType::Float32);
        assert_eq!(StorageType::Double.arrow_type(), DataType::Float64);
        assert_eq!(StorageType::Str(10).arrow_type(), DataType::Utf8);
        assert_eq!(StorageType::StrL.arrow_type(), DataType::LargeUtf8);
    }

    #[test]
    fn has_default_formats() {
        assert_eq!(StorageType::Float.default_format(), "%9.0g");
        assert_eq!(StorageType::Str(12).default_format(), "%12s");
    }
}
