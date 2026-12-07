use std::fs;
use std::io::Cursor;
use std::path::Path;

use opendo_dta::{
    read_dta, read_dta_with, write_dta, write_dta_with, ByteOrder, CellSink, CellSource,
    Characteristic, DtaError, DtaFile, Metadata, Missing, Release, Value, ValueLabelTable, VarType,
    Variable,
};

const RELEASES: [Release; 3] = [Release::V117, Release::V118, Release::V119];
const ORDERS: [ByteOrder; 2] = [ByteOrder::Msf, ByteOrder::Lsf];
const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/corpus");
const PLACEHOLDER: &[u8] = b"NEEDS_STATA_OUTPUT";
const MAP_TAGS: [&str; 13] = [
    "<stata_dta>",
    "<map>",
    "<variable_types>",
    "<varnames>",
    "<sortlist>",
    "<formats>",
    "<value_label_names>",
    "<variable_labels>",
    "<characteristics>",
    "<data>",
    "<strls>",
    "<value_labels>",
    "</stata_dta>",
];

fn variable(
    name: &str,
    var_type: VarType,
    format: &str,
    value_label: &str,
    label: &str,
) -> Variable {
    Variable {
        name: name.to_string(),
        var_type,
        format: format.to_string(),
        value_label: value_label.to_string(),
        label: label.to_string(),
    }
}

fn text(value: &str) -> Value {
    Value::Str(value.to_string())
}

fn numeric_row(values: [Value; 5], label: &str, long_text: Value) -> Vec<Value> {
    let mut row = values.to_vec();
    row.push(text(label));
    row.push(long_text);
    row
}

fn sample(release: Release, byte_order: ByteOrder) -> DtaFile {
    let number = Value::Number;
    let legacy = release == Release::V117;
    let naive = if legacy { "naive" } else { "na\u{ef}ve" };
    let long_text = if legacy {
        "a strL that is longer than nine bytes \u{e9}"
    } else {
        "a strL that is longer than nine bytes \u{263a}"
    };
    let missing = |code| std::array::from_fn(|_| Value::Missing(code));
    DtaFile {
        release,
        byte_order,
        dataset_label: "Writer test caf\u{e9}".to_string(),
        timestamp: "05 Dec 2026 10:30".to_string(),
        variables: vec![
            variable("b", VarType::Byte, "%8.0g", "yesno", "byte \u{e9}t\u{e9}"),
            variable("i", VarType::Int, "%8.0g", "", "int"),
            variable("l", VarType::Long, "%12.0g", "", "long"),
            variable("f", VarType::Float, "%9.0g", "", "float"),
            variable("d", VarType::Double, "%10.0g", "", "double"),
            variable(naive, VarType::Str(9), "%9s", "", "str9"),
            variable("note", VarType::StrL, "%9s", "", "strL"),
        ],
        sort_order: vec![1, 0],
        characteristics: vec![
            Characteristic {
                variable: "_dta".to_string(),
                name: "note0".to_string(),
                text: "1".to_string(),
            },
            Characteristic {
                variable: "_dta".to_string(),
                name: "note1".to_string(),
                text: "dataset note \u{fc}ber".to_string(),
            },
            Characteristic {
                variable: "b".to_string(),
                name: "source".to_string(),
                text: "survey".to_string(),
            },
        ],
        rows: vec![
            numeric_row(
                [
                    number(-127.0),
                    number(-32767.0),
                    number(-2_147_483_647.0),
                    number(-0.25),
                    number(1e300),
                ],
                "abcdefghi",
                Value::Binary(vec![0, 1, 2, 255]),
            ),
            numeric_row(
                [
                    number(100.0),
                    number(32740.0),
                    number(2_147_483_620.0),
                    number(1.5),
                    number(-2.25),
                ],
                "\u{e9}t\u{e9}",
                text(long_text),
            ),
            numeric_row(missing(Missing::System), "", text("")),
            numeric_row(missing(Missing::Extended('a')), "a", text("x")),
            numeric_row(missing(Missing::Extended('z')), "z", text("y")),
        ],
        value_labels: vec![
            ValueLabelTable {
                name: "yesno".to_string(),
                entries: vec![
                    (-3, "n/a".to_string()),
                    (0, "no".to_string()),
                    (1, "s\u{ed}".to_string()),
                ],
            },
            ValueLabelTable {
                name: "empty".to_string(),
                entries: Vec::new(),
            },
        ],
    }
}

fn written(dta: &DtaFile) -> Vec<u8> {
    let mut bytes = Vec::new();
    write_dta(&mut bytes, dta).unwrap();
    bytes
}

fn write_error(dta: &DtaFile) -> DtaError {
    write_dta(&mut Vec::new(), dta).unwrap_err()
}

#[test]
fn round_trip_is_lossless_for_every_writable_release_and_byte_order() {
    for release in RELEASES {
        for order in ORDERS {
            let source = sample(release, order);
            let bytes = written(&source);
            let read_back = read_dta(&mut Cursor::new(&bytes)).unwrap();
            assert_eq!(read_back, source, "{release:?} {order:?}");
            assert_eq!(written(&read_back), bytes, "{release:?} {order:?}");
        }
    }
}

#[test]
fn map_offsets_point_at_their_sections() {
    for release in RELEASES {
        for order in ORDERS {
            let bytes = written(&sample(release, order));
            let map_at = bytes.windows(5).position(|w| w == b"<map>").unwrap() + 5;
            let offset = |index: usize| {
                let raw: [u8; 8] = bytes[map_at + index * 8..map_at + index * 8 + 8]
                    .try_into()
                    .unwrap();
                let offset = match order {
                    ByteOrder::Msf => u64::from_be_bytes(raw),
                    ByteOrder::Lsf => u64::from_le_bytes(raw),
                };
                offset as usize
            };
            for (index, tag) in MAP_TAGS.iter().enumerate() {
                assert!(bytes[offset(index)..].starts_with(tag.as_bytes()), "{tag}");
            }
            assert_eq!(offset(13), bytes.len());
        }
    }
}

#[test]
fn value_label_length_counts_only_the_table() {
    let mut dta = sample(Release::V118, ByteOrder::Lsf);
    dta.value_labels.truncate(1);
    let bytes = written(&dta);
    let at = bytes.windows(5).position(|w| w == b"<lbl>").unwrap() + 5;
    let len = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let text_len = "n/a\0no\0s\u{ed}\0".len() as u32;
    assert_eq!(len, 8 + 8 * 3 + text_len);
}

#[test]
fn strl_references_store_variable_then_observation_in_file_byte_order() {
    let cases = [
        (Release::V117, ByteOrder::Msf, [0, 0, 0, 7, 0, 0, 0, 1]),
        (Release::V117, ByteOrder::Lsf, [7, 0, 0, 0, 1, 0, 0, 0]),
        (Release::V118, ByteOrder::Msf, [0, 7, 0, 0, 0, 0, 0, 1]),
        (Release::V118, ByteOrder::Lsf, [7, 0, 1, 0, 0, 0, 0, 0]),
        (Release::V119, ByteOrder::Msf, [0, 0, 7, 0, 0, 0, 0, 1]),
        (Release::V119, ByteOrder::Lsf, [7, 0, 0, 1, 0, 0, 0, 0]),
    ];
    for (release, order, reference) in cases {
        let bytes = written(&sample(release, order));
        let data_at = bytes.windows(6).position(|w| w == b"<data>").unwrap() + 6;
        let first_row_strl = data_at + 1 + 2 + 4 + 4 + 8 + 9;
        assert_eq!(
            bytes[first_row_strl..first_row_strl + 8],
            reference,
            "{release:?} {order:?}"
        );
    }
}

#[test]
fn rejects_unwritable_release() {
    let dta = sample(Release::V115, ByteOrder::Lsf);
    assert!(matches!(
        write_error(&dta),
        DtaError::UnsupportedWriteRelease(115)
    ));
}

#[test]
fn format_117_rejects_text_outside_latin_1() {
    let mut dta = sample(Release::V117, ByteOrder::Lsf);
    dta.dataset_label = "smile \u{263a}".to_string();
    assert!(matches!(write_error(&dta), DtaError::UnencodableText(_)));

    let mut dta = sample(Release::V117, ByteOrder::Lsf);
    dta.variables[0].name = "x".repeat(33);
    assert!(matches!(
        write_error(&dta),
        DtaError::TextTooLong { max: 32, .. }
    ));
}

#[test]
fn rejects_values_that_would_not_read_back() {
    let cases = [
        (0, Value::Number(101.0)),
        (1, Value::Number(1.5)),
        (3, Value::Number(f64::MAX)),
        (4, Value::Number(f64::NAN)),
        (0, Value::Missing(Missing::Extended('!'))),
        (5, text("ten bytes!")),
        (5, Value::Number(1.0)),
    ];
    for (column, value) in cases {
        let mut dta = sample(Release::V118, ByteOrder::Lsf);
        dta.rows[0][column] = value.clone();
        assert!(
            matches!(
                write_error(&dta),
                DtaError::InvalidCell { observation: 0, .. }
            ),
            "{value:?}"
        );
    }
}

#[test]
fn rejects_metadata_that_does_not_fit() {
    let mut dta = sample(Release::V119, ByteOrder::Msf);
    dta.variables[0].name = "x".repeat(129);
    assert!(matches!(
        write_error(&dta),
        DtaError::TextTooLong { max: 128, .. }
    ));

    let mut dta = sample(Release::V119, ByteOrder::Msf);
    dta.timestamp = "today".to_string();
    assert!(matches!(write_error(&dta), DtaError::InvalidTimestamp(_)));

    let mut dta = sample(Release::V119, ByteOrder::Msf);
    dta.rows[1].pop();
    assert!(matches!(
        write_error(&dta),
        DtaError::RowWidth {
            observation: 1,
            found: 6
        }
    ));

    let mut dta = sample(Release::V119, ByteOrder::Msf);
    dta.sort_order = vec![7];
    assert!(matches!(write_error(&dta), DtaError::InvalidSortOrder(8)));
}

fn corpus_cases() -> Vec<(DtaFile, std::path::PathBuf)> {
    let mut cases = Vec::new();
    for release in RELEASES {
        for (order, suffix) in [(ByteOrder::Lsf, ""), (ByteOrder::Msf, "_msf")] {
            let mut dta = sample(release, order);
            dta.value_labels.retain(|table| !table.entries.is_empty());
            let dir = format!("dta_writer_{}{suffix}", release.number());
            cases.push((dta, Path::new(CORPUS).join(dir)));
        }
    }
    cases
}

#[test]
fn corpus_inputs_are_current_writer_output() {
    for (dta, dir) in corpus_cases() {
        let path = dir.join("input.dta");
        let committed = fs::read(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
        assert_eq!(committed, written(&dta), "{path:?}");
    }
}

#[test]
fn stata_resaved_corpus_files_keep_the_content() {
    for (dta, dir) in corpus_cases() {
        let path = dir.join("expected.dta");
        let bytes = fs::read(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
        if bytes.starts_with(PLACEHOLDER) {
            continue;
        }
        let resaved = read_dta(&mut Cursor::new(bytes)).unwrap();
        assert_eq!(resaved.variables, dta.variables, "{path:?}");
        assert_eq!(resaved.rows, dta.rows, "{path:?}");
        assert_eq!(resaved.value_labels, dta.value_labels, "{path:?}");
        assert_eq!(resaved.dataset_label, dta.dataset_label, "{path:?}");
    }
}

#[test]
#[ignore = "rewrites tests/corpus/dta_writer_*/input.dta; run with --ignored, then cargo xtask corpus update"]
fn regenerate_corpus_inputs() {
    for (dta, dir) in corpus_cases() {
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("input.dta"), written(&dta)).unwrap();
    }
}

#[derive(Default)]
struct Collector(Vec<Vec<Value>>);

impl CellSink for Collector {
    type Error = DtaError;

    fn begin(&mut self, metadata: &Metadata, _capacity: usize) -> Result<(), DtaError> {
        self.0 = vec![Vec::new(); metadata.header.observation_count as usize];
        Ok(())
    }

    fn cell(&mut self, row: usize, _column: usize, value: Value) -> Result<(), DtaError> {
        self.0[row].push(value);
        Ok(())
    }
}

struct Cells(Vec<Vec<Value>>);

impl CellSource for Cells {
    fn observations(&self) -> usize {
        self.0.len()
    }

    fn row_width(&self, row: usize) -> usize {
        self.0[row].len()
    }

    fn cell(&self, row: usize, column: usize) -> Value {
        self.0[row][column].clone()
    }
}

#[test]
fn streaming_read_and_write_match_the_row_api() {
    for release in RELEASES {
        for order in ORDERS {
            let source = sample(release, order);
            let bytes = written(&source);
            let mut collector = Collector::default();
            let header = read_dta_with(&mut Cursor::new(&bytes), &mut collector).unwrap();
            assert_eq!(collector.0, source.rows, "{release:?} {order:?}");
            assert!(header.rows.is_empty());
            let mut streamed = Vec::new();
            write_dta_with(&mut streamed, &header, &Cells(collector.0)).unwrap();
            assert_eq!(streamed, bytes, "{release:?} {order:?}");
        }
    }
}
