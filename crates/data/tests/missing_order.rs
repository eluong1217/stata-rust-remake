use std::cmp::Ordering;
use std::sync::Arc;

use arrow_array::StringArray;
use opendo_data::{
    compare_strings, numeric_array, sort_order, Dataset, MissingCode, NumericColumn, NumericValue,
    StorageType,
};
use proptest::prelude::*;

const STATA_MAX_DOUBLE: f64 = 8.988_465_674_311_579e307;

fn missing_code() -> impl Strategy<Value = MissingCode> {
    (0u8..27).prop_map(|index| MissingCode::new(index).unwrap())
}

fn number() -> impl Strategy<Value = f64> {
    prop_oneof![
        -STATA_MAX_DOUBLE..STATA_MAX_DOUBLE,
        (-1000i32..1000).prop_map(f64::from),
        Just(0.0),
        Just(-0.0),
    ]
}

fn value() -> impl Strategy<Value = NumericValue> {
    prop_oneof![
        3 => number().prop_map(NumericValue::from_f64),
        1 => missing_code().prop_map(NumericValue::missing),
    ]
}

fn byte_value() -> impl Strategy<Value = NumericValue> {
    prop_oneof![
        3 => (-127i32..=100).prop_map(|n| NumericValue::from_f64(f64::from(n))),
        1 => missing_code().prop_map(NumericValue::missing),
    ]
}

fn short_string() -> impl Strategy<Value = String> {
    prop_oneof![Just(String::new()), "[a-cA-C ]{0,3}"]
}

proptest! {
    #[test]
    fn order_is_antisymmetric(a in value(), b in value()) {
        prop_assert_eq!(a.cmp(&b), b.cmp(&a).reverse());
        prop_assert_eq!(a == b, a.cmp(&b) == Ordering::Equal);
    }

    #[test]
    fn order_is_transitive(a in value(), b in value(), c in value()) {
        let mut sorted = [a, b, c];
        sorted.sort();
        prop_assert!(sorted[0] <= sorted[1] && sorted[1] <= sorted[2]);
        prop_assert!(sorted[0] <= sorted[2]);
    }

    #[test]
    fn every_number_is_below_every_missing(n in number(), code in missing_code()) {
        let number = NumericValue::from_f64(n);
        let missing = NumericValue::missing(code);
        prop_assert!(!number.is_missing());
        prop_assert!(number < missing);
        prop_assert_eq!(number.as_number(), Some(if n == 0.0 { 0.0 } else { n }));
    }

    #[test]
    fn numbers_compare_numerically(a in number(), b in number()) {
        let expected = a.partial_cmp(&b).unwrap();
        prop_assert_eq!(NumericValue::from_f64(a).cmp(&NumericValue::from_f64(b)), expected);
    }

    #[test]
    fn missing_codes_order_by_letter(a in missing_code(), b in missing_code()) {
        prop_assert_eq!(
            NumericValue::missing(a).cmp(&NumericValue::missing(b)),
            a.index().cmp(&b.index())
        );
    }

    #[test]
    fn code_text_round_trips(code in missing_code()) {
        prop_assert_eq!(code.to_string().parse::<MissingCode>().unwrap(), code);
    }

    #[test]
    fn code_sentinels_round_trip(code in missing_code()) {
        prop_assert_eq!(MissingCode::from_byte(code.byte_sentinel()), Some(code));
        prop_assert_eq!(MissingCode::from_int(code.int_sentinel()), Some(code));
        prop_assert_eq!(MissingCode::from_long(code.long_sentinel()), Some(code));
        prop_assert_eq!(MissingCode::from_float(code.float_sentinel()), Some(code));
        prop_assert_eq!(MissingCode::from_double(code.double_sentinel()), Some(code));
    }

    #[test]
    fn integer_values_never_decode_as_missing(n in -127i8..=100, m in -32767i16..=32740) {
        prop_assert_eq!(MissingCode::from_byte(n), None);
        prop_assert_eq!(MissingCode::from_int(m), None);
    }

    #[test]
    fn double_columns_round_trip(values in prop::collection::vec(value(), 0..40)) {
        let array = numeric_array(StorageType::Double, &values).unwrap();
        let column = NumericColumn::new(array.as_ref()).unwrap();
        prop_assert_eq!(column.values().collect::<Vec<_>>(), values);
    }

    #[test]
    fn byte_columns_round_trip(values in prop::collection::vec(byte_value(), 0..40)) {
        let array = numeric_array(StorageType::Byte, &values).unwrap();
        let column = NumericColumn::new(array.as_ref()).unwrap();
        prop_assert_eq!(column.values().collect::<Vec<_>>(), values);
    }

    #[test]
    fn sort_is_ordered_stable_permutation(
        rows in prop::collection::vec((byte_value(), short_string()), 0..60)
    ) {
        let (xs, ss): (Vec<_>, Vec<_>) = rows.iter().cloned().unzip();
        let mut ds = Dataset::new();
        ds.add_variable("x", StorageType::Byte, numeric_array(StorageType::Byte, &xs).unwrap())
            .unwrap();
        let strings = StringArray::from(ss.iter().map(String::as_str).collect::<Vec<_>>());
        ds.add_variable("s", StorageType::Str(3), Arc::new(strings)).unwrap();

        let order = sort_order(&ds, &["x", "s"]).unwrap();
        let mut seen = order.clone();
        seen.sort_unstable();
        prop_assert_eq!(seen, (0..rows.len()).collect::<Vec<_>>());

        for pair in order.windows(2) {
            let (left, right) = (&rows[pair[0]], &rows[pair[1]]);
            let ordering = left.0.cmp(&right.0).then_with(|| compare_strings(&left.1, &right.1));
            prop_assert!(ordering.is_le());
            if ordering.is_eq() {
                prop_assert!(pair[0] < pair[1]);
            }
        }
    }
}
