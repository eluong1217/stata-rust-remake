use crate::error::DataError;

pub const MAX_NAME_LEN: usize = 32;

const RESERVED_NAMES: &[&str] = &[
    "_all", "_b", "byte", "_coef", "_cons", "double", "float", "if", "in", "int", "long", "_n",
    "_N", "_pi", "_pred", "_rc", "_se", "_skip", "strL", "using", "with",
];

pub fn validate_name(name: &str) -> Result<(), DataError> {
    if is_valid_name(name) {
        Ok(())
    } else {
        Err(DataError::InvalidName(name.to_string()))
    }
}

fn is_valid_name(name: &str) -> bool {
    has_valid_shape(name) && !is_reserved(name)
}

fn has_valid_shape(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    name.chars().count() <= MAX_NAME_LEN
        && (first.is_alphabetic() || first == '_')
        && chars.all(|c| c.is_alphanumeric() || c == '_')
}

fn is_reserved(name: &str) -> bool {
    RESERVED_NAMES.contains(&name) || is_str_type_keyword(name)
}

fn is_str_type_keyword(name: &str) -> bool {
    name.strip_prefix("str")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_valid_names() {
        for name in [
            "x",
            "_x",
            "price",
            "Var_2",
            "a234567890123456789012345678901",
        ] {
            assert!(validate_name(name).is_ok(), "{name}");
        }
        assert!(validate_name(&"a".repeat(MAX_NAME_LEN)).is_ok());
    }

    #[test]
    fn rejects_invalid_names() {
        let too_long = "a".repeat(MAX_NAME_LEN + 1);
        for name in ["", "1x", "x-y", "x y", "x.", too_long.as_str()] {
            assert!(validate_name(name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn rejects_reserved_names() {
        for name in [
            "_n", "_N", "byte", "double", "if", "in", "using", "str10", "strL",
        ] {
            assert!(validate_name(name).is_err(), "{name}");
        }
        assert!(validate_name("string").is_ok());
        assert!(validate_name("strl").is_ok());
    }
}
