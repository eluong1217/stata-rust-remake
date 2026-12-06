use std::fs;
use std::io::Cursor;
use std::path::Path;

use opendo_dta::{read_data, read_metadata, Missing, Value};

const CASE_DIR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/corpus/dta_data_missing"
);
const PLACEHOLDER: &[u8] = b"NEEDS_STATA_OUTPUT";

fn number(value: f64) -> Value {
    Value::Number(value)
}

fn text(value: &str) -> Value {
    Value::Str(value.to_string())
}

fn missing_row(code: Missing, label: &str) -> Vec<Value> {
    let mut row = vec![Value::Missing(code); 5];
    row.push(text(label));
    row
}

fn expected_rows() -> Vec<Vec<Value>> {
    vec![
        vec![
            number(100.0),
            number(32740.0),
            number(2_147_483_620.0),
            number(1.5),
            number(-2.25),
            text("abc"),
        ],
        vec![
            number(-127.0),
            number(-32767.0),
            number(-2_147_483_647.0),
            number(-0.25),
            number(1e300),
            text("hello"),
        ],
        missing_row(Missing::System, ""),
        missing_row(Missing::Extended('a'), "a"),
        missing_row(Missing::Extended('m'), "m"),
        missing_row(Missing::Extended('z'), "z"),
    ]
}

#[test]
fn corpus_files_match_the_values_written_by_case_do() {
    for file in ["input.dta", "expected.dta"] {
        let path = Path::new(CASE_DIR).join(file);
        let bytes = fs::read(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
        if bytes.starts_with(PLACEHOLDER) {
            continue;
        }
        let mut cursor = Cursor::new(bytes);
        let metadata = read_metadata(&mut cursor).unwrap();
        let rows = read_data(&mut cursor, &metadata).unwrap();
        assert_eq!(rows, expected_rows(), "{path:?}");
    }
}
