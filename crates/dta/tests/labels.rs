use std::io::Cursor;

use opendo_dta::{
    read_characteristics, read_value_labels, ByteOrder, Characteristic, DtaError, Layout, Release,
    ValueLabelTable,
};

const ALL_RELEASES: [Release; 6] = [
    Release::V113,
    Release::V114,
    Release::V115,
    Release::V117,
    Release::V118,
    Release::V119,
];
const BOTH_ORDERS: [ByteOrder; 2] = [ByteOrder::Msf, ByteOrder::Lsf];
const OBSERVATIONS: u32 = 2;

fn encode<const N: usize>(order: ByteOrder, big_endian: [u8; N]) -> Vec<u8> {
    let mut bytes = big_endian.to_vec();
    if order == ByteOrder::Lsf {
        bytes.reverse();
    }
    bytes
}

fn text_bytes(release: Release, text: &str) -> Vec<u8> {
    match release {
        Release::V118 | Release::V119 => text.as_bytes().to_vec(),
        _ => text.chars().map(|c| c as u8).collect(),
    }
}

fn padded(release: Release, text: &str, width: usize) -> Vec<u8> {
    let mut bytes = text_bytes(release, text);
    bytes.resize(width, 0);
    bytes
}

fn name_width(release: Release) -> usize {
    match release {
        Release::V118 | Release::V119 => 129,
        _ => 33,
    }
}

fn characteristic_body(release: Release, item: &Characteristic) -> Vec<u8> {
    let width = name_width(release);
    let mut body = padded(release, &item.variable, width);
    body.extend(padded(release, &item.name, width));
    body.extend(text_bytes(release, &item.text));
    body.push(0);
    body
}

fn table_body(release: Release, order: ByteOrder, table: &ValueLabelTable) -> Vec<u8> {
    let mut text = Vec::new();
    let mut offsets = Vec::new();
    for (_, label) in &table.entries {
        offsets.push(text.len() as i32);
        text.extend(text_bytes(release, label));
        text.push(0);
    }
    let mut body = padded(release, &table.name, name_width(release));
    body.extend_from_slice(&[0; 3]);
    body.extend(encode(order, (table.entries.len() as i32).to_be_bytes()));
    body.extend(encode(order, (text.len() as i32).to_be_bytes()));
    for offset in offsets {
        body.extend(encode(order, offset.to_be_bytes()));
    }
    for (value, _) in &table.entries {
        body.extend(encode(order, value.to_be_bytes()));
    }
    body.extend(text);
    body
}

fn sized(order: ByteOrder, body: Vec<u8>) -> Vec<u8> {
    let mut bytes = encode(order, (body.len() as u32).to_be_bytes());
    bytes.extend(body);
    bytes
}

fn expected_characteristics() -> Vec<Characteristic> {
    let item = |variable: &str, name: &str, text: &str| Characteristic {
        variable: variable.to_string(),
        name: name.to_string(),
        text: text.to_string(),
    };
    vec![
        item("_dta", "note0", "1"),
        item("_dta", "note1", "first note caf\u{e9}"),
        item("b", "destring", "yes"),
    ]
}

fn expected_tables() -> Vec<ValueLabelTable> {
    let table = |name: &str, entries: &[(i32, &str)]| ValueLabelTable {
        name: name.to_string(),
        entries: entries
            .iter()
            .map(|(value, label)| (*value, label.to_string()))
            .collect(),
    };
    vec![
        table(
            "sex",
            &[(0, "male"), (1, "femme \u{e9}t\u{e9}"), (-3, "n\u{e9}g")],
        ),
        table("empty", &[]),
    ]
}

fn characteristics_bytes(release: Release, order: ByteOrder) -> Vec<u8> {
    let tagged = release.layout() == Layout::Tagged;
    let mut bytes = Vec::new();
    if tagged {
        bytes.extend_from_slice(b"<characteristics>");
    }
    for item in expected_characteristics() {
        if tagged {
            bytes.extend_from_slice(b"<ch>");
        } else {
            bytes.push(1);
        }
        bytes.extend(sized(order, characteristic_body(release, &item)));
        if tagged {
            bytes.extend_from_slice(b"</ch>");
        }
    }
    if tagged {
        bytes.extend_from_slice(b"</characteristics>");
    } else {
        bytes.push(2);
        bytes.extend(sized(order, b"xyz\0".to_vec()));
        bytes.push(0);
        bytes.extend(encode(order, 0u32.to_be_bytes()));
    }
    bytes
}

fn tables_bytes(release: Release, order: ByteOrder) -> Vec<u8> {
    let tagged = release.layout() == Layout::Tagged;
    let mut bytes = Vec::new();
    if tagged {
        bytes.extend_from_slice(b"<value_labels>");
    }
    for table in expected_tables() {
        if tagged {
            bytes.extend_from_slice(b"<lbl>");
        }
        let body = table_body(release, order, &table);
        let table_len = body.len() - name_width(release) - 3;
        bytes.extend(encode(order, (table_len as u32).to_be_bytes()));
        bytes.extend(body);
        if tagged {
            bytes.extend_from_slice(b"</lbl>");
        }
    }
    if tagged {
        bytes.extend_from_slice(b"</value_labels>");
    }
    bytes
}

fn file_bytes(release: Release, order: ByteOrder) -> Vec<u8> {
    let tagged = release.layout() == Layout::Tagged;
    let (name_len, format_len, label_len) = match release {
        Release::V113 => (33, 12, 81),
        Release::V114 | Release::V115 | Release::V117 => (33, 49, 81),
        Release::V118 | Release::V119 => (129, 57, 321),
    };
    let mut bytes = Vec::new();
    let mut map_at = 0;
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
            Release::V119 => bytes.extend(encode(order, 1u32.to_be_bytes())),
            _ => bytes.extend(encode(order, 1u16.to_be_bytes())),
        }
        bytes.extend_from_slice(b"</K><N>");
        match release {
            Release::V117 => bytes.extend(encode(order, OBSERVATIONS.to_be_bytes())),
            _ => bytes.extend(encode(order, u64::from(OBSERVATIONS).to_be_bytes())),
        }
        bytes.extend_from_slice(b"</N><label>");
        match release {
            Release::V117 => bytes.push(0),
            _ => bytes.extend_from_slice(&[0, 0]),
        }
        bytes.extend_from_slice(b"</label><timestamp>\0</timestamp></header><map>");
        map_at = bytes.len();
        bytes.extend(vec![0u8; 112]);
        bytes.extend_from_slice(b"</map><variable_types>");
        bytes.extend(encode(order, 65530u16.to_be_bytes()));
        bytes.extend_from_slice(b"</variable_types><varnames>");
    } else {
        bytes.push(release.number() as u8);
        bytes.push(if order == ByteOrder::Msf { 1 } else { 2 });
        bytes.extend_from_slice(&[1, 0]);
        bytes.extend(encode(order, 1u16.to_be_bytes()));
        bytes.extend(encode(order, OBSERVATIONS.to_be_bytes()));
        bytes.extend(vec![0u8; 81 + 18]);
        bytes.push(251);
    }
    bytes.extend(padded(release, "b", name_len));
    let sort_entry = if release == Release::V119 { 4 } else { 2 };
    let joins = [
        ("varnames", "sortlist", sort_entry * 2),
        ("sortlist", "formats", format_len),
        ("formats", "value_label_names", name_len),
        ("value_label_names", "variable_labels", label_len),
    ];
    for (close, open, fill) in joins {
        if tagged {
            bytes.extend_from_slice(format!("</{close}><{open}>").as_bytes());
        }
        bytes.extend(vec![0u8; fill]);
    }
    if tagged {
        bytes.extend_from_slice(b"</variable_labels>");
    }
    bytes.extend(characteristics_bytes(release, order));
    if tagged {
        bytes.extend_from_slice(b"<data>");
    }
    bytes.extend_from_slice(&[1, 2]);
    if tagged {
        bytes.extend_from_slice(b"</data><strls></strls>");
        let value_labels_at = bytes.len() as u64;
        bytes[map_at + 11 * 8..map_at + 12 * 8]
            .copy_from_slice(&encode(order, value_labels_at.to_be_bytes()));
    }
    bytes.extend(tables_bytes(release, order));
    if tagged {
        bytes.extend_from_slice(b"</stata_dta>");
    }
    bytes
}

#[test]
fn reads_characteristics_for_every_release_and_byte_order() {
    for release in ALL_RELEASES {
        for order in BOTH_ORDERS {
            let mut cursor = Cursor::new(file_bytes(release, order));
            let found = read_characteristics(&mut cursor)
                .unwrap_or_else(|error| panic!("{release:?} {order:?}: {error}"));
            assert_eq!(found, expected_characteristics(), "{release:?} {order:?}");
        }
    }
}

#[test]
fn reads_value_label_tables_for_every_release_and_byte_order() {
    for release in ALL_RELEASES {
        for order in BOTH_ORDERS {
            let mut cursor = Cursor::new(file_bytes(release, order));
            let found = read_value_labels(&mut cursor)
                .unwrap_or_else(|error| panic!("{release:?} {order:?}: {error}"));
            assert_eq!(found, expected_tables(), "{release:?} {order:?}");
        }
    }
}

#[test]
fn rejects_bad_label_tag() {
    let mut bytes = file_bytes(Release::V118, ByteOrder::Lsf);
    let position = bytes.windows(5).position(|w| w == b"<lbl>").unwrap();
    bytes[position + 1] = b'x';
    assert!(matches!(
        read_value_labels(&mut Cursor::new(bytes)),
        Err(DtaError::UnexpectedTag { .. })
    ));
}

#[test]
fn reports_truncated_label_tables() {
    for release in ALL_RELEASES {
        let bytes = file_bytes(release, ByteOrder::Msf);
        let cut = bytes.len() - 20;
        assert!(
            read_value_labels(&mut Cursor::new(&bytes[..cut])).is_err(),
            "{release:?}"
        );
    }
}
