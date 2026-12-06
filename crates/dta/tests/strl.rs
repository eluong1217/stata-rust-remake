use std::fs;
use std::io::Cursor;
use std::path::Path;

use opendo_dta::{
    read_data, read_metadata, read_strls, ByteOrder, DtaError, Header, Metadata, Release, StrL,
    Value,
};

const TAGGED_RELEASES: [Release; 3] = [Release::V117, Release::V118, Release::V119];
const BOTH_ORDERS: [ByteOrder; 2] = [ByteOrder::Msf, ByteOrder::Lsf];
const CASE_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/corpus/dta_strl");
const PLACEHOLDER: &[u8] = b"NEEDS_STATA_OUTPUT";

fn metadata(release: Release, order: ByteOrder) -> Metadata {
    Metadata {
        header: Header {
            release,
            byte_order: order,
            variable_count: 0,
            observation_count: 0,
            label: Vec::new(),
            timestamp: Vec::new(),
        },
        dataset_label: String::new(),
        timestamp: String::new(),
        variables: Vec::new(),
        sort_order: Vec::new(),
    }
}

fn encode<const N: usize>(order: ByteOrder, big_endian: [u8; N]) -> Vec<u8> {
    let mut bytes = big_endian.to_vec();
    if order == ByteOrder::Lsf {
        bytes.reverse();
    }
    bytes
}

fn gso(
    release: Release,
    order: ByteOrder,
    variable: u32,
    observation: u64,
    kind: u8,
    data: &[u8],
) -> Vec<u8> {
    let mut bytes = b"GSO".to_vec();
    bytes.extend(encode(order, variable.to_be_bytes()));
    match release {
        Release::V117 => bytes.extend(encode(order, (observation as u32).to_be_bytes())),
        _ => bytes.extend(encode(order, observation.to_be_bytes())),
    }
    bytes.push(kind);
    bytes.extend(encode(order, (data.len() as u32).to_be_bytes()));
    bytes.extend_from_slice(data);
    bytes
}

fn reference(release: Release, order: ByteOrder, variable: u32, observation: u64) -> [u8; 8] {
    let mut bytes = Vec::new();
    match release {
        Release::V117 => {
            bytes.extend(encode(order, variable.to_be_bytes()));
            bytes.extend(encode(order, (observation as u32).to_be_bytes()));
        }
        _ => {
            let variable_bytes = if release == Release::V118 { 2 } else { 3 };
            let mut variable = variable.to_be_bytes()[4 - variable_bytes..].to_vec();
            let mut observation = observation.to_be_bytes()[variable_bytes..].to_vec();
            if order == ByteOrder::Lsf {
                variable.reverse();
                observation.reverse();
            }
            bytes.extend(variable);
            bytes.extend(observation);
        }
    }
    bytes.try_into().unwrap()
}

fn section(blocks: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = b"<strls>".to_vec();
    blocks
        .iter()
        .for_each(|block| bytes.extend_from_slice(block));
    bytes.extend_from_slice(b"</strls>");
    bytes
}

#[test]
fn resolves_text_binary_and_empty_references_in_every_tagged_release() {
    for release in TAGGED_RELEASES {
        for order in BOTH_ORDERS {
            let meta = metadata(release, order);
            let mut bytes = section(&[
                gso(release, order, 1, 2, 130, b"hello\0"),
                gso(release, order, 3, 4, 129, &[0, 255, 7]),
            ]);
            bytes.extend_from_slice(b"NEXT");
            let mut cursor = Cursor::new(bytes);
            let strls = read_strls(&mut cursor, &meta).unwrap();
            let at = cursor.position() as usize;
            assert_eq!(&cursor.get_ref()[at..], b"NEXT");
            let get = |v, o| strls.resolve(&meta, &reference(release, order, v, o));
            assert_eq!(
                get(1, 2).unwrap(),
                &StrL::Text("hello".to_string()),
                "{release:?} {order:?}"
            );
            assert_eq!(get(3, 4).unwrap(), &StrL::Binary(vec![0, 255, 7]));
            assert_eq!(get(0, 0).unwrap(), &StrL::Text(String::new()));
            assert!(matches!(
                get(9, 9),
                Err(DtaError::MissingStrL {
                    variable: 9,
                    observation: 9
                })
            ));
        }
    }
}

#[test]
fn decodes_text_blocks_by_release_encoding() {
    let order = ByteOrder::Lsf;
    let utf8 = read_strls(
        &mut Cursor::new(section(&[gso(
            Release::V118,
            order,
            1,
            1,
            130,
            "é\0".as_bytes(),
        )])),
        &metadata(Release::V118, order),
    )
    .unwrap();
    let latin = read_strls(
        &mut Cursor::new(section(&[gso(Release::V117, order, 1, 1, 130, &[0xe9, 0])])),
        &metadata(Release::V117, order),
    )
    .unwrap();
    let text = |strls: &opendo_dta::StrLs, release| {
        strls
            .resolve(&metadata(release, order), &reference(release, order, 1, 1))
            .unwrap()
            .clone()
    };
    assert_eq!(text(&utf8, Release::V118), StrL::Text("é".to_string()));
    assert_eq!(text(&latin, Release::V117), StrL::Text("é".to_string()));
}

#[test]
fn old_formats_have_no_strl_section() {
    let meta = metadata(Release::V115, ByteOrder::Lsf);
    let mut cursor = Cursor::new(b"NEXT".to_vec());
    read_strls(&mut cursor, &meta).unwrap();
    assert_eq!(cursor.position(), 0);
}

#[test]
fn rejects_bad_tags_types_and_truncation() {
    let meta = metadata(Release::V118, ByteOrder::Msf);
    let mut bad_type = section(&[gso(Release::V118, ByteOrder::Msf, 1, 1, 128, b"x")]);
    assert!(matches!(
        read_strls(&mut Cursor::new(bad_type.clone()), &meta),
        Err(DtaError::InvalidStrLType(128))
    ));
    bad_type[7] = b'X';
    assert!(matches!(
        read_strls(&mut Cursor::new(bad_type), &meta),
        Err(DtaError::UnexpectedTag { .. })
    ));
    assert!(matches!(
        read_strls(&mut Cursor::new(b"<strl".to_vec()), &meta),
        Err(DtaError::Truncated)
    ));
    let whole = section(&[gso(Release::V118, ByteOrder::Msf, 1, 1, 130, b"abcdef")]);
    assert!(matches!(
        read_strls(&mut Cursor::new(whole[..whole.len() - 12].to_vec()), &meta),
        Err(DtaError::Truncated)
    ));
}

#[test]
fn corpus_strl_file_resolves_every_cell() {
    let path = Path::new(CASE_DIR).join("expected.dta");
    let bytes = fs::read(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
    if bytes.starts_with(PLACEHOLDER) {
        return;
    }
    let mut cursor = Cursor::new(bytes);
    let meta = read_metadata(&mut cursor).unwrap();
    let rows = read_data(&mut cursor, &meta).unwrap();
    let strls = read_strls(&mut cursor, &meta).unwrap();
    let texts: Vec<String> = rows
        .iter()
        .map(|row| match &row[0] {
            Value::StrL(reference) => match strls.resolve(&meta, reference).unwrap() {
                StrL::Text(text) => text.clone(),
                StrL::Binary(_) => panic!("unexpected binary strL"),
            },
            other => panic!("expected strL, found {other:?}"),
        })
        .collect();
    assert_eq!(
        texts,
        [
            "short",
            "a much longer string that does not fit in a str# variable",
            ""
        ]
    );
}
