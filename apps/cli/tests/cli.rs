use std::path::PathBuf;
use std::sync::Arc;

use arrow_array::{ArrayRef, StringArray};
use opendo_cli::{describe, list, run};
use opendo_data::{dataset_to_dta, numeric_array, Dataset, MissingCode, NumericValue, StorageType};
use opendo_dta::{write_dta, Release};

fn corpus_log() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus/dta_data_missing/expected.log");
    std::fs::read_to_string(path).unwrap()
}

fn between(text: &str, start: &str, end: &str) -> String {
    let from = text.find(start).unwrap() + start.len();
    let to = from + text[from..].find(end).unwrap();
    text[from..to].to_string()
}

fn column(storage: StorageType, values: &[NumericValue]) -> ArrayRef {
    numeric_array(storage, values).unwrap()
}

fn number(value: f64) -> NumericValue {
    NumericValue::from_f64(value)
}

fn missing(letter: Option<char>) -> NumericValue {
    NumericValue::missing(letter.map_or(MissingCode::SYSTEM, |l| {
        MissingCode::from_letter(l).unwrap()
    }))
}

fn mixed(values: [f64; 2], tail: [Option<char>; 4], storage: StorageType) -> ArrayRef {
    let mut all = vec![number(values[0]), number(values[1])];
    all.extend(tail.map(missing));
    column(storage, &all)
}

fn sample() -> Dataset {
    let tail = [None, Some('a'), Some('m'), Some('z')];
    let mut data = Dataset::with_observations(6);
    let numerics = [
        ("b", StorageType::Byte, [100.0, -127.0]),
        ("i", StorageType::Int, [32740.0, -32767.0]),
        ("l", StorageType::Long, [2147483620.0, -2147483647.0]),
        ("f", StorageType::Float, [1.5, -0.25]),
        ("d", StorageType::Double, [-2.25, 1e300]),
    ];
    for (name, storage, values) in numerics {
        data.add_variable(name, storage, mixed(values, tail, storage))
            .unwrap();
    }
    let strings = StringArray::from(vec!["abc", "hello", "", "a", "m", "z"]);
    data.add_variable("s", StorageType::Str(5), Arc::new(strings))
        .unwrap();
    data.variable_mut("s").unwrap().set_format("%9s");
    data
}

#[test]
fn describe_matches_stata_log() {
    let expected = between(&corpus_log(), ". describe\n", "\n. list, nolabel");
    let actual = describe("input.dta", &sample(), "6 Dec 2026 04:08");
    assert_eq!(format!("{actual}\n"), format!("{expected}\n"));
}

#[test]
fn list_matches_stata_log() {
    let log = corpus_log();
    let expected = between(&log, ". list, nolabel\n", "\n. list if");
    assert_eq!(
        format!("{}\n", list(&sample(), None)),
        format!("{expected}\n")
    );
}

#[test]
fn list_rows_limits_output() {
    let text = list(&sample(), Some(2));
    assert_eq!(text.lines().filter(|l| l.contains(". |")).count(), 2);
    assert!(!text.contains("hello\n") || text.contains("  2. |"));
    assert!(!text.contains("  3. |"));
}

fn temp_dta(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("opendo_cli_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("input.dta");
    let dta = dataset_to_dta(&sample(), Release::V118).unwrap();
    write_dta(&mut std::fs::File::create(&path).unwrap(), &dta).unwrap();
    path
}

fn args(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn run_describe_and_list_read_dta_files() {
    let path = temp_dta("describe");
    let file = path.to_str().unwrap();
    let text = run(&args(&["describe", file])).unwrap();
    assert!(text.contains("  obs:             6"));
    let text = run(&args(&["list", file, "--rows", "1"])).unwrap();
    assert!(text.contains("  1. | 100"));
    assert!(!text.contains("  2. |"));
}

#[test]
fn run_export_writes_csv_and_parquet() {
    let path = temp_dta("export");
    let file = path.to_str().unwrap();
    run(&args(&["export", file, "--to", "csv"])).unwrap();
    let csv = std::fs::read_to_string(path.with_extension("csv")).unwrap();
    assert!(csv.starts_with("b,i,l,f,d,s\n100,32740,2147483620,1.5,-2.25,abc\n"));
    run(&args(&["export", file, "--to", "parquet"])).unwrap();
    let bytes = std::fs::read(path.with_extension("parquet")).unwrap();
    assert_eq!(&bytes[..4], b"PAR1");
}

#[test]
fn errors_carry_stata_return_codes() {
    assert_eq!(
        run(&args(&["describe", "/nonexistent.dta"]))
            .unwrap_err()
            .return_code(),
        601
    );
    assert_eq!(run(&args(&["bogus"])).unwrap_err().return_code(), 198);
    assert_eq!(
        run(&args(&["export", "x.dta", "--to", "xls"]))
            .unwrap_err()
            .return_code(),
        198
    );
}
