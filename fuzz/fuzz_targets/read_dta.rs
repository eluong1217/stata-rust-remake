#![no_main]

use std::io::Cursor;

use libfuzzer_sys::fuzz_target;
use opendo_dta::{read_characteristics, read_data, read_metadata, read_strls, read_value_labels};

fuzz_target!(|bytes: &[u8]| {
    let mut cursor = Cursor::new(bytes);
    if let Ok(metadata) = read_metadata(&mut cursor) {
        let _ = read_data(&mut cursor, &metadata);
        let _ = read_strls(&mut cursor, &metadata);
    }
    let _ = read_characteristics(&mut Cursor::new(bytes));
    let _ = read_value_labels(&mut Cursor::new(bytes));
});
