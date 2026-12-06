use std::io::Cursor;

use opendo_dta::{read_metadata, ByteOrder, DtaError, Layout, Release, VarType};

const ALL_RELEASES: [Release; 6] = [
    Release::V113,
    Release::V114,
    Release::V115,
    Release::V117,
    Release::V118,
    Release::V119,
];
const BOTH_ORDERS: [ByteOrder; 2] = [ByteOrder::Msf, ByteOrder::Lsf];

struct Column {
    name: &'static str,
    var_type: VarType,
    format: &'static str,
    value_label: &'static str,
    label: &'static str,
}

fn columns(release: Release) -> Vec<Column> {
    let mut columns = vec![
        Column {
            name: "id",
            var_type: VarType::Long,
            format: "%12.0g",
            value_label: "",
            label: "Identifier",
        },
        Column {
            name: "price",
            var_type: VarType::Double,
            format: "%9.2f",
            value_label: "",
            label: "Price in dollars",
        },
        Column {
            name: "grade",
            var_type: VarType::Byte,
            format: "%8.0g",
            value_label: "gradelbl",
            label: "",
        },
        Column {
            name: "name",
            var_type: VarType::Str(20),
            format: "%20s",
            value_label: "",
            label: "Name",
        },
        Column {
            name: "score",
            var_type: VarType::Float,
            format: "%9.0g",
            value_label: "",
            label: "Score",
        },
        Column {
            name: "year",
            var_type: VarType::Int,
            format: "%ty",
            value_label: "",
            label: "Year",
        },
    ];
    if release.layout() == Layout::Tagged {
        columns.push(Column {
            name: "notes",
            var_type: VarType::StrL,
            format: "%9s",
            value_label: "",
            label: "Free text",
        });
    }
    columns
}

const SORT_ORDER: [u32; 2] = [3, 1];

fn encode_u16(order: ByteOrder, value: u16) -> Vec<u8> {
    match order {
        ByteOrder::Msf => value.to_be_bytes().to_vec(),
        ByteOrder::Lsf => value.to_le_bytes().to_vec(),
    }
}

fn encode_u32(order: ByteOrder, value: u32) -> Vec<u8> {
    match order {
        ByteOrder::Msf => value.to_be_bytes().to_vec(),
        ByteOrder::Lsf => value.to_le_bytes().to_vec(),
    }
}

fn encode_u64(order: ByteOrder, value: u64) -> Vec<u8> {
    match order {
        ByteOrder::Msf => value.to_be_bytes().to_vec(),
        ByteOrder::Lsf => value.to_le_bytes().to_vec(),
    }
}

fn padded(text: &str, width: usize) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.resize(width, 0);
    bytes
}

fn binary_type_code(var_type: VarType) -> u8 {
    match var_type {
        VarType::Byte => 251,
        VarType::Int => 252,
        VarType::Long => 253,
        VarType::Float => 254,
        VarType::Double => 255,
        VarType::Str(width) => width as u8,
        VarType::StrL => unreachable!(),
    }
}

fn tagged_type_code(var_type: VarType) -> u16 {
    match var_type {
        VarType::Byte => 65530,
        VarType::Int => 65529,
        VarType::Long => 65528,
        VarType::Float => 65527,
        VarType::Double => 65526,
        VarType::Str(width) => width,
        VarType::StrL => 32768,
    }
}

struct Widths {
    name: usize,
    format: usize,
    label: usize,
}

fn widths(release: Release) -> Widths {
    let (name, format, label) = match release {
        Release::V113 => (33, 12, 81),
        Release::V114 | Release::V115 | Release::V117 => (33, 49, 81),
        Release::V118 | Release::V119 => (129, 57, 321),
    };
    Widths {
        name,
        format,
        label,
    }
}

fn sort_list(release: Release, order: ByteOrder) -> Vec<u8> {
    let count = columns(release).len();
    let mut entries: Vec<u32> = SORT_ORDER.to_vec();
    entries.resize(count + 1, 0);
    entries
        .into_iter()
        .flat_map(|entry| match release {
            Release::V119 => encode_u32(order, entry),
            _ => encode_u16(order, entry as u16),
        })
        .collect()
}

fn text_fields(
    columns: &[Column],
    width: usize,
    pick: impl Fn(&Column) -> &'static str,
) -> Vec<u8> {
    columns
        .iter()
        .flat_map(|column| padded(pick(column), width))
        .collect()
}

fn file_bytes(release: Release, order: ByteOrder) -> Vec<u8> {
    let columns = columns(release);
    let widths = widths(release);
    let label = "synthetic sample";
    let timestamp = " 6 Dec 2026 12:34";
    let count = columns.len() as u16;
    let mut bytes = Vec::new();
    match release.layout() {
        Layout::Binary => {
            bytes.push(release.number() as u8);
            bytes.push(if order == ByteOrder::Msf { 1 } else { 2 });
            bytes.extend_from_slice(&[1, 0]);
            bytes.extend(encode_u16(order, count));
            bytes.extend(encode_u32(order, 74));
            bytes.extend(padded(label, 81));
            bytes.extend(padded(timestamp, 18));
            bytes.extend(columns.iter().map(|c| binary_type_code(c.var_type)));
            bytes.extend(text_fields(&columns, widths.name, |c| c.name));
            bytes.extend(sort_list(release, order));
            bytes.extend(text_fields(&columns, widths.format, |c| c.format));
            bytes.extend(text_fields(&columns, widths.name, |c| c.value_label));
            bytes.extend(text_fields(&columns, widths.label, |c| c.label));
        }
        Layout::Tagged => {
            bytes.extend_from_slice(b"<stata_dta><header><release>");
            bytes.extend_from_slice(release.number().to_string().as_bytes());
            bytes.extend_from_slice(b"</release><byteorder>");
            bytes.extend_from_slice(if order == ByteOrder::Msf {
                b"MSF"
            } else {
                b"LSF"
            });
            bytes.extend_from_slice(b"</byteorder><K>");
            match release {
                Release::V119 => bytes.extend(encode_u32(order, u32::from(count))),
                _ => bytes.extend(encode_u16(order, count)),
            }
            bytes.extend_from_slice(b"</K><N>");
            match release {
                Release::V117 => bytes.extend(encode_u32(order, 74)),
                _ => bytes.extend(encode_u64(order, 74)),
            }
            bytes.extend_from_slice(b"</N><label>");
            match release {
                Release::V117 => bytes.push(label.len() as u8),
                _ => bytes.extend(encode_u16(order, label.len() as u16)),
            }
            bytes.extend_from_slice(label.as_bytes());
            bytes.extend_from_slice(b"</label><timestamp>");
            bytes.push(timestamp.len() as u8);
            bytes.extend_from_slice(timestamp.as_bytes());
            bytes.extend_from_slice(b"</timestamp></header><map>");
            bytes.extend(vec![0u8; 112]);
            bytes.extend_from_slice(b"</map><variable_types>");
            for column in &columns {
                bytes.extend(encode_u16(order, tagged_type_code(column.var_type)));
            }
            bytes.extend_from_slice(b"</variable_types><varnames>");
            bytes.extend(text_fields(&columns, widths.name, |c| c.name));
            bytes.extend_from_slice(b"</varnames><sortlist>");
            bytes.extend(sort_list(release, order));
            bytes.extend_from_slice(b"</sortlist><formats>");
            bytes.extend(text_fields(&columns, widths.format, |c| c.format));
            bytes.extend_from_slice(b"</formats><value_label_names>");
            bytes.extend(text_fields(&columns, widths.name, |c| c.value_label));
            bytes.extend_from_slice(b"</value_label_names><variable_labels>");
            bytes.extend(text_fields(&columns, widths.label, |c| c.label));
            bytes.extend_from_slice(b"</variable_labels><characteristics>");
        }
    }
    bytes
}

#[test]
fn reads_variable_metadata_for_every_release_and_byte_order() {
    for release in ALL_RELEASES {
        for order in BOTH_ORDERS {
            let metadata = read_metadata(&mut Cursor::new(file_bytes(release, order)))
                .unwrap_or_else(|error| panic!("{release:?} {order:?}: {error}"));
            let expected = columns(release);
            assert_eq!(metadata.header.release, release);
            assert_eq!(metadata.header.observation_count, 74);
            assert_eq!(metadata.header.variable_count as usize, expected.len());
            assert_eq!(metadata.dataset_label, "synthetic sample");
            assert_eq!(metadata.timestamp, " 6 Dec 2026 12:34");
            assert_eq!(metadata.sort_order, vec![2, 0]);
            assert_eq!(metadata.variables.len(), expected.len());
            for (variable, column) in metadata.variables.iter().zip(&expected) {
                assert_eq!(variable.name, column.name);
                assert_eq!(variable.var_type, column.var_type);
                assert_eq!(variable.format, column.format);
                assert_eq!(variable.value_label, column.value_label);
                assert_eq!(variable.label, column.label);
            }
        }
    }
}

#[test]
fn leaves_reader_at_the_following_section() {
    let mut bytes = file_bytes(Release::V114, ByteOrder::Lsf);
    bytes.extend_from_slice(b"NEXT");
    let mut cursor = Cursor::new(bytes);
    read_metadata(&mut cursor).unwrap();
    let position = cursor.position() as usize;
    assert_eq!(&cursor.get_ref()[position..], b"NEXT");
}

#[test]
fn decodes_legacy_text_as_latin1_and_modern_text_as_utf8() {
    let mut legacy = file_bytes(Release::V115, ByteOrder::Lsf);
    let label_pos = legacy
        .windows(10)
        .position(|window| window == b"Identifier")
        .unwrap();
    legacy[label_pos] = 0xe9;
    let metadata = read_metadata(&mut Cursor::new(legacy)).unwrap();
    assert!(metadata.variables[0].label.starts_with('\u{e9}'));

    let mut modern = file_bytes(Release::V118, ByteOrder::Lsf);
    let label_pos = modern
        .windows(10)
        .position(|window| window == b"Identifier")
        .unwrap();
    modern.splice(label_pos..label_pos + 1, "\u{e9}".bytes());
    modern.drain(label_pos + 2 + 9..label_pos + 2 + 10);
    let metadata = read_metadata(&mut Cursor::new(modern)).unwrap();
    assert!(metadata.variables[0].label.starts_with('\u{e9}'));
}

#[test]
fn rejects_unknown_variable_type() {
    let mut bytes = file_bytes(Release::V114, ByteOrder::Msf);
    bytes[109] = 250;
    assert!(matches!(
        read_metadata(&mut Cursor::new(bytes)),
        Err(DtaError::InvalidVariableType(250))
    ));
}

#[test]
fn rejects_sort_entry_beyond_variable_count() {
    let mut bytes = file_bytes(Release::V114, ByteOrder::Msf);
    let sort_start = 109 + 6 + 33 * 6;
    bytes[sort_start + 1] = 99;
    assert!(matches!(
        read_metadata(&mut Cursor::new(bytes)),
        Err(DtaError::InvalidSortOrder(99))
    ));
}

#[test]
fn rejects_missing_section_tag() {
    let mut bytes = file_bytes(Release::V117, ByteOrder::Msf);
    let position = bytes
        .windows(10)
        .position(|window| window == b"<varnames>")
        .unwrap();
    bytes[position + 1] = b'x';
    assert!(matches!(
        read_metadata(&mut Cursor::new(bytes)),
        Err(DtaError::UnexpectedTag { .. })
    ));
}

#[test]
fn reports_truncation_in_every_release() {
    for release in ALL_RELEASES {
        let bytes = file_bytes(release, ByteOrder::Lsf);
        let cut = bytes.len() - 40;
        assert!(matches!(
            read_metadata(&mut Cursor::new(&bytes[..cut])),
            Err(DtaError::Truncated)
        ));
    }
}
