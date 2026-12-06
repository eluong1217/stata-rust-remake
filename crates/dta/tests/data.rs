use std::io::Cursor;

use opendo_dta::{read_data, read_metadata, ByteOrder, DtaError, Layout, Missing, Release, Value};

const ALL_RELEASES: [Release; 6] = [
    Release::V113,
    Release::V114,
    Release::V115,
    Release::V117,
    Release::V118,
    Release::V119,
];
const BOTH_ORDERS: [ByteOrder; 2] = [ByteOrder::Msf, ByteOrder::Lsf];
const STR_WIDTH: usize = 5;
const STRL_REF: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

#[derive(Clone, Copy)]
enum Cell {
    Byte(i8),
    Int(i16),
    Long(i32),
    Float(u32),
    Double(u64),
    Str(&'static str),
}

fn code_letter(code: u8) -> Missing {
    match code {
        0 => Missing::System,
        _ => Missing::Extended(char::from(b'a' + code - 1)),
    }
}

fn sentinel_row(code: u8) -> [Cell; 6] {
    [
        Cell::Byte(101 + code as i8),
        Cell::Int(32741 + i16::from(code)),
        Cell::Long(2_147_483_621 + i32::from(code)),
        Cell::Float(0x7f00_0000 + u32::from(code) * 0x800),
        Cell::Double(0x7fe0_0000_0000_0000 + u64::from(code) * 0x0100_0000_0000),
        Cell::Str(""),
    ]
}

fn rows() -> Vec<([Cell; 6], Vec<Value>)> {
    let mut rows = vec![
        (
            [
                Cell::Byte(100),
                Cell::Int(32740),
                Cell::Long(2_147_483_620),
                Cell::Float(1.5f32.to_bits()),
                Cell::Double((-2.25f64).to_bits()),
                Cell::Str("abc"),
            ],
            vec![
                Value::Number(100.0),
                Value::Number(32740.0),
                Value::Number(2_147_483_620.0),
                Value::Number(1.5),
                Value::Number(-2.25),
                Value::Str("abc".to_string()),
            ],
        ),
        (
            [
                Cell::Byte(-127),
                Cell::Int(-32767),
                Cell::Long(-2_147_483_647),
                Cell::Float(0x7eff_ffff),
                Cell::Double(0x7fdf_ffff_ffff_ffff),
                Cell::Str("hello"),
            ],
            vec![
                Value::Number(-127.0),
                Value::Number(-32767.0),
                Value::Number(-2_147_483_647.0),
                Value::Number(f64::from(f32::from_bits(0x7eff_ffff))),
                Value::Number(f64::from_bits(0x7fdf_ffff_ffff_ffff)),
                Value::Str("hello".to_string()),
            ],
        ),
    ];
    for code in 0..=26 {
        let missing = Value::Missing(code_letter(code));
        let mut expected = vec![missing; 5];
        expected.push(Value::Str(String::new()));
        rows.push((sentinel_row(code), expected));
    }
    rows
}

fn encode<const N: usize>(order: ByteOrder, big_endian: [u8; N]) -> Vec<u8> {
    let mut bytes = big_endian.to_vec();
    if order == ByteOrder::Lsf {
        bytes.reverse();
    }
    bytes
}

fn padded(text: &str, width: usize) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.resize(width, 0);
    bytes
}

fn encode_cell(order: ByteOrder, cell: Cell) -> Vec<u8> {
    match cell {
        Cell::Byte(value) => value.to_be_bytes().to_vec(),
        Cell::Int(value) => encode(order, value.to_be_bytes()),
        Cell::Long(value) => encode(order, value.to_be_bytes()),
        Cell::Float(bits) => encode(order, bits.to_be_bytes()),
        Cell::Double(bits) => encode(order, bits.to_be_bytes()),
        Cell::Str(text) => padded(text, STR_WIDTH),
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

fn file_bytes(release: Release, order: ByteOrder) -> Vec<u8> {
    let tagged = release.layout() == Layout::Tagged;
    let binary_types: Vec<u8> = vec![251, 252, 253, 254, 255, STR_WIDTH as u8];
    let mut tagged_types: Vec<u16> = vec![65530, 65529, 65528, 65527, 65526, STR_WIDTH as u16];
    if tagged {
        tagged_types.push(32768);
    }
    let count = tagged_types.len();
    let observations = rows().len();
    let widths = widths(release);
    let mut bytes = Vec::new();
    if tagged {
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
            Release::V119 => bytes.extend(encode(order, (count as u32).to_be_bytes())),
            _ => bytes.extend(encode(order, (count as u16).to_be_bytes())),
        }
        bytes.extend_from_slice(b"</K><N>");
        match release {
            Release::V117 => bytes.extend(encode(order, (observations as u32).to_be_bytes())),
            _ => bytes.extend(encode(order, (observations as u64).to_be_bytes())),
        }
        bytes.extend_from_slice(b"</N><label>");
        match release {
            Release::V117 => bytes.push(0),
            _ => bytes.extend_from_slice(&[0, 0]),
        }
        bytes.extend_from_slice(b"</label><timestamp>\0</timestamp></header><map>");
        bytes.extend(vec![0u8; 112]);
        bytes.extend_from_slice(b"</map><variable_types>");
        for code in &tagged_types {
            bytes.extend(encode(order, code.to_be_bytes()));
        }
        bytes.extend_from_slice(b"</variable_types><varnames>");
    } else {
        bytes.push(release.number() as u8);
        bytes.push(if order == ByteOrder::Msf { 1 } else { 2 });
        bytes.extend_from_slice(&[1, 0]);
        bytes.extend(encode(order, (count as u16).to_be_bytes()));
        bytes.extend(encode(order, (observations as u32).to_be_bytes()));
        bytes.extend(vec![0u8; 81 + 18]);
        bytes.extend(&binary_types);
    }
    let names = ["b", "i", "l", "f", "d", "s", "t"];
    for name in &names[..count] {
        bytes.extend(padded(name, widths.name));
    }
    let sort_entry = if release == Release::V119 { 4 } else { 2 };
    section(&mut bytes, tagged, "varnames", "sortlist");
    bytes.extend(vec![0u8; sort_entry * (count + 1)]);
    section(&mut bytes, tagged, "sortlist", "formats");
    bytes.extend(vec![0u8; widths.format * count]);
    section(&mut bytes, tagged, "formats", "value_label_names");
    bytes.extend(vec![0u8; widths.name * count]);
    section(&mut bytes, tagged, "value_label_names", "variable_labels");
    bytes.extend(vec![0u8; widths.label * count]);
    if tagged {
        bytes.extend_from_slice(b"</variable_labels><characteristics><ch>");
        bytes.extend(encode(order, 6u32.to_be_bytes()));
        bytes.extend_from_slice(b"_dta\0x");
        bytes.extend_from_slice(b"</ch></characteristics><data>");
    } else {
        bytes.push(1);
        bytes.extend(encode(order, 3u32.to_be_bytes()));
        bytes.extend_from_slice(b"abc");
        bytes.extend_from_slice(&[0, 0, 0, 0, 0]);
    }
    for (cells, _) in rows() {
        for cell in cells {
            bytes.extend(encode_cell(order, cell));
        }
        if tagged {
            bytes.extend_from_slice(&STRL_REF);
        }
    }
    if tagged {
        bytes.extend_from_slice(b"</data>");
    }
    bytes
}

fn section(bytes: &mut Vec<u8>, tagged: bool, close: &str, open: &str) {
    if tagged {
        bytes.extend_from_slice(format!("</{close}><{open}>").as_bytes());
    }
}

fn read_all(bytes: &[u8]) -> Result<Vec<Vec<Value>>, DtaError> {
    let mut cursor = Cursor::new(bytes);
    let metadata = read_metadata(&mut cursor)?;
    read_data(&mut cursor, &metadata)
}

#[test]
fn reads_values_and_every_missing_code_for_every_release_and_byte_order() {
    for release in ALL_RELEASES {
        for order in BOTH_ORDERS {
            let data = read_all(&file_bytes(release, order))
                .unwrap_or_else(|error| panic!("{release:?} {order:?}: {error}"));
            let expected = rows();
            assert_eq!(data.len(), expected.len());
            for (row, (_, mut values)) in data.into_iter().zip(expected) {
                if release.layout() == Layout::Tagged {
                    values.push(Value::StrL(STRL_REF));
                }
                assert_eq!(row, values, "{release:?} {order:?}");
            }
        }
    }
}

#[test]
fn leaves_reader_after_the_data_section() {
    for release in [Release::V115, Release::V118] {
        let mut bytes = file_bytes(release, ByteOrder::Lsf);
        bytes.extend_from_slice(b"NEXT");
        let mut cursor = Cursor::new(bytes);
        let metadata = read_metadata(&mut cursor).unwrap();
        read_data(&mut cursor, &metadata).unwrap();
        let position = cursor.position() as usize;
        assert_eq!(&cursor.get_ref()[position..], b"NEXT");
    }
}

#[test]
fn treats_nan_and_between_code_patterns_as_system_missing() {
    let mut bytes = file_bytes(Release::V114, ByteOrder::Msf);
    let row_len = 1 + 2 + 4 + 4 + 8 + STR_WIDTH;
    let float_at = bytes.len() - row_len + 1 + 2 + 4;
    bytes[float_at..float_at + 4].copy_from_slice(&0x7fc0_0000u32.to_be_bytes());
    let double_at = float_at + 4;
    bytes[double_at..double_at + 8].copy_from_slice(&0x7fe0_0000_0000_0001u64.to_be_bytes());
    let data = read_all(&bytes).unwrap();
    let last = &data[data.len() - 1];
    assert_eq!(last[3], Value::Missing(Missing::System));
    assert_eq!(last[4], Value::Missing(Missing::System));
}

#[test]
fn displays_missing_codes_like_stata() {
    assert_eq!(Missing::System.to_string(), ".");
    assert_eq!(Missing::Extended('q').to_string(), ".q");
}

#[test]
fn rejects_bad_characteristic_tag() {
    let mut bytes = file_bytes(Release::V117, ByteOrder::Lsf);
    let position = bytes.windows(4).position(|w| w == b"<ch>").unwrap();
    bytes[position + 1] = b'x';
    assert!(matches!(
        read_all(&bytes),
        Err(DtaError::UnexpectedTag { .. })
    ));
}

#[test]
fn rejects_missing_data_close_tag() {
    let mut bytes = file_bytes(Release::V119, ByteOrder::Msf);
    let len = bytes.len();
    bytes[len - 2] = b'x';
    assert!(matches!(
        read_all(&bytes),
        Err(DtaError::UnexpectedTag { .. })
    ));
}

#[test]
fn reports_truncated_data_in_every_release() {
    for release in ALL_RELEASES {
        let bytes = file_bytes(release, ByteOrder::Lsf);
        let cut = bytes.len() - 20;
        assert!(matches!(read_all(&bytes[..cut]), Err(DtaError::Truncated)));
    }
}
