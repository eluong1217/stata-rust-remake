use std::path::PathBuf;

use arrow_array::Array;
use arrow_array::StringArray;
use opendo_data::{read_sas7bdat, read_spss, Dataset, NumericColumn, StorageType};

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join(name)
}

fn numbers(data: &Dataset, name: &str) -> Vec<Option<f64>> {
    let column = data.column(name).expect("column");
    let numeric = NumericColumn::new(column.as_ref()).expect("numeric");
    numeric.values().map(|v| v.as_number()).collect()
}

fn strings(data: &Dataset, name: &str) -> Vec<String> {
    let column = data.column(name).expect("column");
    let array = column
        .as_any()
        .downcast_ref::<StringArray>()
        .expect("strings");
    (0..array.len())
        .map(|i| array.value(i).to_string())
        .collect()
}

fn check_common(data: &Dataset) {
    assert_eq!(data.n_obs(), 4);
    assert_eq!(data.n_vars(), 6);
    assert_eq!(data.label(), "Sample file");
    assert_eq!(
        numbers(data, "id"),
        vec![Some(1.0), Some(2.0), Some(3.0), Some(4.0)]
    );
    assert_eq!(data.storage_type("id").expect("type"), StorageType::Byte);
    assert_eq!(
        numbers(data, "score"),
        vec![Some(1.5), None, Some(3.25), Some(-4.0)]
    );
    assert_eq!(
        data.storage_type("score").expect("type"),
        StorageType::Double
    );
    assert_eq!(strings(data, "name"), vec!["alpha", "beta", "", "delta"]);
    assert_eq!(
        data.storage_type("name").expect("type"),
        StorageType::Str(5)
    );
    assert_eq!(
        numbers(data, "sex"),
        vec![Some(1.0), Some(2.0), Some(1.0), None]
    );
    assert_eq!(
        numbers(data, "born"),
        vec![Some(0.0), Some(14609.0), None, Some(14669.0)]
    );
    assert_eq!(data.variable("born").expect("born").format(), "%td");
    assert_eq!(
        numbers(data, "seen"),
        vec![Some(1000.0), Some(1_315_619_200_000.0), None, Some(-1000.0)]
    );
    assert_eq!(data.variable("seen").expect("seen").format(), "%tc");
    assert_eq!(data.variable("id").expect("id").label(), "Identifier");
    assert_eq!(data.variable("sex").expect("sex").label(), "Sex of person");
}

#[test]
fn reads_sav() {
    let data = read_spss(&fixture("sample.sav")).expect("read");
    check_common(&data);
    let table = data
        .variable("sex")
        .expect("sex")
        .value_label()
        .expect("labels");
    let entries = &data.value_labels()[table];
    assert_eq!(entries[&1], "male");
    assert_eq!(entries[&2], "female");
}

#[test]
fn reads_zsav() {
    let data = read_spss(&fixture("sample.zsav")).expect("read");
    check_common(&data);
    assert_eq!(data.value_labels().len(), 1);
}

#[test]
fn reads_sas7bdat() {
    let data = read_sas7bdat(&fixture("sample.sas7bdat"), None).expect("read");
    check_common(&data);
}

#[test]
fn missing_files_give_return_code_601() {
    let error = read_spss(&fixture("absent.sav")).expect_err("missing");
    assert_eq!(error.return_code(), 601);
    let error = read_sas7bdat(&fixture("absent.sas7bdat"), None).expect_err("missing");
    assert_eq!(error.return_code(), 601);
}

#[test]
fn non_data_files_are_rejected() {
    let script = fixture("gen_fixtures.py");
    assert_eq!(read_spss(&script).expect_err("bad").return_code(), 610);
    assert_eq!(
        read_sas7bdat(&script, None).expect_err("bad").return_code(),
        610
    );
}

#[test]
fn reads_rle_sas7bdat() {
    let data = read_sas7bdat(&fixture("sample_rle.sas7bdat"), None).expect("read");
    check_common(&data);
}
