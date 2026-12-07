use std::fs::{self, File};
use std::io::Cursor;
use std::path::PathBuf;

use arrow_array::Array;
use opendo_data::{
    dataset_from_dta, dataset_to_dta, read_csv, read_parquet, write_csv, write_parquet, Dataset,
    IoError, NumericColumn, NumericValue, StorageType,
};
use opendo_dta::{read_dta, write_dta, Characteristic, DtaFile, Value};

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/corpus");

fn sorted_characteristics(dta: &DtaFile) -> Vec<Characteristic> {
    let mut items = dta.characteristics.clone();
    items.sort_by(|a, b| (&a.variable, &a.name).cmp(&(&b.variable, &b.name)));
    items
}

fn sorted_value_labels(dta: &DtaFile) -> Vec<opendo_dta::ValueLabelTable> {
    let mut tables = dta.value_labels.clone();
    tables.sort_by(|a, b| a.name.cmp(&b.name));
    tables
}

fn assert_same_content(original: &DtaFile, again: &DtaFile) {
    assert_eq!(original.variables, again.variables);
    assert_eq!(original.rows, again.rows);
    assert_eq!(sorted_value_labels(original), sorted_value_labels(again));
    assert_eq!(original.sort_order, again.sort_order);
    assert_eq!(original.dataset_label, again.dataset_label);
    assert_eq!(
        sorted_characteristics(original),
        sorted_characteristics(again)
    );
}

fn corpus_dta_files() -> Vec<PathBuf> {
    let mut found = Vec::new();
    for case in fs::read_dir(CORPUS).expect("corpus directory") {
        let case = case.expect("case entry").path();
        for file in ["input.dta", "expected.dta"] {
            let path = case.join(file);
            if path.exists() {
                found.push(path);
            }
        }
    }
    found
}

#[test]
fn corpus_dta_round_trips_through_dataset() {
    let mut checked = 0;
    for path in corpus_dta_files() {
        let bytes = fs::read(&path).expect("corpus file");
        let Ok(original) = read_dta(&mut Cursor::new(bytes)) else {
            continue;
        };
        let dataset = match dataset_from_dta(&original) {
            Ok(dataset) => dataset,
            Err(IoError::BinaryStrL(_)) => continue,
            Err(error) => panic!("{path:?}: {error}"),
        };
        let again = dataset_to_dta(&dataset, original.release).expect("to dta");
        assert_same_content(&original, &again);
        let mut written = Vec::new();
        if write_dta(&mut written, &again).is_ok() {
            let reread = read_dta(&mut Cursor::new(written)).expect("reread");
            assert_same_content(&original, &reread);
        }
        checked += 1;
    }
    assert!(checked > 0, "no readable corpus .dta files");
}

#[test]
fn binary_strl_is_rejected() {
    let mut dta = read_dta(&mut Cursor::new(
        fs::read(PathBuf::from(CORPUS).join("dta_writer_117/expected.dta")).expect("corpus"),
    ))
    .expect("read");
    let strl = dta
        .variables
        .iter()
        .position(|v| v.var_type == opendo_dta::VarType::StrL)
        .expect("strL variable");
    dta.rows[0][strl] = Value::Binary(vec![0, 255]);
    let error = dataset_from_dta(&dta).unwrap_err();
    assert!(matches!(error, IoError::BinaryStrL(_)));
}

const CSV: &str = "id,price,name,big,flag\n1,1.5,ann,100000,.a\n2,,\"b, c\",3,\n-3,.,x,2.5,7\n";

fn numbers(dataset: &Dataset, name: &str) -> Vec<NumericValue> {
    let column = dataset.column(name).expect("column");
    NumericColumn::new(column.as_ref())
        .expect("numeric")
        .values()
        .collect()
}

#[test]
fn csv_infers_types_and_missing() {
    let dataset = read_csv(CSV.as_bytes()).expect("csv");
    assert_eq!(dataset.n_obs(), 3);
    assert_eq!(dataset.storage_type("id"), Ok(StorageType::Byte));
    assert_eq!(dataset.storage_type("price"), Ok(StorageType::Float));
    assert_eq!(dataset.storage_type("name"), Ok(StorageType::Str(4)));
    assert_eq!(dataset.storage_type("big"), Ok(StorageType::Float));
    assert_eq!(dataset.storage_type("flag"), Ok(StorageType::Byte));
    let flag = numbers(&dataset, "flag");
    assert_eq!(flag[0].missing_code().and_then(|c| c.letter()), Some('a'));
    assert!(flag[1].is_missing());
    assert_eq!(flag[2].as_number(), Some(7.0));
}

#[test]
fn csv_round_trips() {
    let dataset = read_csv(CSV.as_bytes()).expect("csv");
    let mut out = Vec::new();
    write_csv(&mut out, &dataset).expect("write");
    let again = read_csv(out.as_slice()).expect("reread");
    assert_eq!(dataset.n_obs(), again.n_obs());
    for variable in dataset.variables() {
        let name = variable.name();
        assert_eq!(dataset.storage_type(name), again.storage_type(name));
        assert_eq!(dataset.column(name).unwrap(), again.column(name).unwrap());
    }
}

#[test]
fn csv_renames_unusable_headers() {
    let dataset = read_csv("a b,x,x\n1,2,3\n".as_bytes()).expect("csv");
    assert_eq!(
        dataset.variable_names().collect::<Vec<_>>(),
        ["v1", "x", "v3"]
    );
}

#[test]
fn csv_long_text_becomes_strl() {
    let text = "y".repeat(3000);
    let dataset = read_csv(format!("t\n{text}\n").as_bytes()).expect("csv");
    assert_eq!(dataset.storage_type("t"), Ok(StorageType::StrL));
}

#[test]
fn parquet_round_trips() {
    let dataset = read_csv(CSV.as_bytes()).expect("csv");
    let path = std::env::temp_dir().join(format!("opendo_data_io_{}.parquet", std::process::id()));
    write_parquet(File::create(&path).expect("create"), &dataset).expect("write");
    let again = read_parquet(File::open(&path).expect("open")).expect("read");
    fs::remove_file(&path).expect("cleanup");
    assert_eq!(dataset.n_obs(), again.n_obs());
    for variable in dataset.variables() {
        let name = variable.name();
        assert_eq!(dataset.storage_type(name), again.storage_type(name));
        let before = dataset.column(name).unwrap();
        let after = again.column(name).unwrap();
        assert_eq!(before.null_count(), after.null_count());
    }
    assert!(numbers(&again, "flag")[0].is_missing());
    assert_eq!(numbers(&again, "price")[0].as_number(), Some(1.5));
}

#[test]
fn streaming_dataset_io_matches_row_based_io() {
    for path in corpus_dta_files() {
        let bytes = fs::read(&path).expect("corpus file");
        let Ok(original) = read_dta(&mut Cursor::new(&bytes)) else {
            continue;
        };
        let Ok(expected) = dataset_from_dta(&original) else {
            continue;
        };
        let (streamed, timestamp) =
            opendo_data::read_dataset_dta(&mut Cursor::new(&bytes)).expect("stream read");
        assert_eq!(timestamp, original.timestamp, "{path:?}");
        let release = original.release;
        let rows = dataset_to_dta(&expected, release).expect("rows");
        assert_eq!(dataset_to_dta(&streamed, release).expect("rows"), rows);
        let mut row_bytes = Vec::new();
        let mut stream_bytes = Vec::new();
        let row_result = write_dta(&mut row_bytes, &rows);
        let stream_result = opendo_data::write_dataset_dta(&mut stream_bytes, &streamed, release);
        assert_eq!(row_result.is_ok(), stream_result.is_ok(), "{path:?}");
        assert_eq!(row_bytes, stream_bytes, "{path:?}");
    }
}
