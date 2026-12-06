use std::cmp::Ordering;

use arrow_array::{Array, LargeStringArray, StringArray};

use crate::dataset::Dataset;
use crate::error::DataError;
use crate::missing::{compare_strings, NumericColumn};

enum SortKey<'a> {
    Numeric(NumericColumn<'a>),
    Str(&'a StringArray),
    LargeStr(&'a LargeStringArray),
}

impl SortKey<'_> {
    fn compare(&self, left: usize, right: usize) -> Ordering {
        match self {
            SortKey::Numeric(column) => column.value(left).cmp(&column.value(right)),
            SortKey::Str(array) => compare_strings(string_at(array, left), string_at(array, right)),
            SortKey::LargeStr(array) => {
                compare_strings(large_string_at(array, left), large_string_at(array, right))
            }
        }
    }
}

fn string_at(array: &StringArray, row: usize) -> &str {
    if array.is_valid(row) {
        array.value(row)
    } else {
        ""
    }
}

fn large_string_at(array: &LargeStringArray, row: usize) -> &str {
    if array.is_valid(row) {
        array.value(row)
    } else {
        ""
    }
}

pub fn sort_order(dataset: &Dataset, keys: &[&str]) -> Result<Vec<usize>, DataError> {
    let sort_keys = keys
        .iter()
        .map(|name| sort_key(dataset, name))
        .collect::<Result<Vec<_>, _>>()?;
    let mut order: Vec<usize> = (0..dataset.n_obs()).collect();
    order.sort_by(|&left, &right| {
        sort_keys.iter().fold(Ordering::Equal, |ordering, key| {
            ordering.then_with(|| key.compare(left, right))
        })
    });
    Ok(order)
}

fn sort_key<'a>(dataset: &'a Dataset, name: &str) -> Result<SortKey<'a>, DataError> {
    let storage_type = dataset.storage_type(name)?;
    let column = dataset.column(name)?;
    let any = column.as_any();
    let key = NumericColumn::new(column.as_ref())
        .map(SortKey::Numeric)
        .or_else(|| any.downcast_ref().map(SortKey::Str))
        .or_else(|| any.downcast_ref().map(SortKey::LargeStr));
    key.ok_or_else(|| DataError::TypeMismatch {
        name: name.to_string(),
        storage_type,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::missing::{numeric_array, MissingCode, NumericValue};
    use crate::storage::StorageType;

    fn value(text: &str) -> NumericValue {
        match text.parse::<MissingCode>() {
            Ok(code) => NumericValue::missing(code),
            Err(_) => NumericValue::from_f64(text.parse().unwrap()),
        }
    }

    fn dataset() -> Dataset {
        let x: Vec<_> = [".b", "3", ".", "-1", ".a", "3", "."]
            .into_iter()
            .map(value)
            .collect();
        let mut ds = Dataset::new();
        let x = numeric_array(StorageType::Float, &x).unwrap();
        ds.add_variable("x", StorageType::Float, x).unwrap();
        let s = StringArray::from(vec!["b", "", "a", "B", "", "a", "a"]);
        ds.add_variable("s", StorageType::Str(1), Arc::new(s))
            .unwrap();
        ds
    }

    #[test]
    fn sorts_numbers_then_missing_codes() {
        assert_eq!(
            sort_order(&dataset(), &["x"]).unwrap(),
            [3, 1, 5, 2, 6, 4, 0]
        );
    }

    #[test]
    fn sorts_strings_bytewise_with_empty_first() {
        assert_eq!(
            sort_order(&dataset(), &["s"]).unwrap(),
            [1, 4, 3, 2, 5, 6, 0]
        );
    }

    #[test]
    fn sorts_by_several_keys_stably() {
        assert_eq!(
            sort_order(&dataset(), &["s", "x"]).unwrap(),
            [1, 4, 3, 5, 2, 6, 0]
        );
        assert_eq!(
            sort_order(&dataset(), &["x", "s"]).unwrap(),
            [3, 1, 5, 2, 6, 4, 0]
        );
    }

    #[test]
    fn reports_unknown_keys() {
        assert_eq!(
            sort_order(&dataset(), &["nope"]),
            Err(DataError::VariableNotFound("nope".into()))
        );
    }

    #[test]
    fn empty_key_list_keeps_order() {
        assert_eq!(sort_order(&dataset(), &[]).unwrap(), [0, 1, 2, 3, 4, 5, 6]);
    }
}
