use std::io::Cursor;

use opendo_dta::{read_header, ByteOrder, DtaError, Header, Layout, Release};

const ALL_RELEASES: [Release; 6] = [
    Release::V113,
    Release::V114,
    Release::V115,
    Release::V117,
    Release::V118,
    Release::V119,
];
const BOTH_ORDERS: [ByteOrder; 2] = [ByteOrder::Msf, ByteOrder::Lsf];
const TRAILING_BYTES: &[u8] = b"<map>";

struct Sample {
    release: Release,
    byte_order: ByteOrder,
    variable_count: u32,
    observation_count: u64,
    label: Vec<u8>,
    timestamp: Vec<u8>,
}

impl Sample {
    fn new(release: Release, byte_order: ByteOrder) -> Self {
        Sample {
            release,
            byte_order,
            variable_count: variable_count_for(release),
            observation_count: observation_count_for(release),
            label: b"synthetic sample".to_vec(),
            timestamp: b" 6 Dec 2026 12:34".to_vec(),
        }
    }

    fn expected_header(&self) -> Header {
        let (label, timestamp) = match self.release.layout() {
            Layout::Binary => (padded(&self.label, 81), padded(&self.timestamp, 18)),
            Layout::Tagged => (self.label.clone(), self.timestamp.clone()),
        };
        Header {
            release: self.release,
            byte_order: self.byte_order,
            variable_count: self.variable_count,
            observation_count: self.observation_count,
            label,
            timestamp,
        }
    }

    fn header_bytes(&self) -> Vec<u8> {
        match self.release.layout() {
            Layout::Binary => self.binary_bytes(),
            Layout::Tagged => self.tagged_bytes(),
        }
    }

    fn file_bytes(&self) -> Vec<u8> {
        let mut bytes = self.header_bytes();
        bytes.extend_from_slice(TRAILING_BYTES);
        bytes
    }

    fn binary_bytes(&self) -> Vec<u8> {
        let mut bytes = vec![
            self.release.number() as u8,
            binary_order_marker(self.byte_order),
        ];
        bytes.extend_from_slice(&[1, 0]);
        bytes.extend(self.encode(&(self.variable_count as u16).to_be_bytes()));
        bytes.extend(self.encode(&(self.observation_count as u32).to_be_bytes()));
        bytes.extend(padded(&self.label, 81));
        bytes.extend(padded(&self.timestamp, 18));
        bytes
    }

    fn tagged_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"<stata_dta><header><release>");
        bytes.extend_from_slice(self.release.number().to_string().as_bytes());
        bytes.extend_from_slice(b"</release><byteorder>");
        bytes.extend_from_slice(tagged_order_marker(self.byte_order));
        bytes.extend_from_slice(b"</byteorder><K>");
        bytes.extend(self.encode_variable_count());
        bytes.extend_from_slice(b"</K><N>");
        bytes.extend(self.encode_observation_count());
        bytes.extend_from_slice(b"</N><label>");
        bytes.extend(self.encode_label_len());
        bytes.extend_from_slice(&self.label);
        bytes.extend_from_slice(b"</label><timestamp>");
        bytes.push(self.timestamp.len() as u8);
        bytes.extend_from_slice(&self.timestamp);
        bytes.extend_from_slice(b"</timestamp></header>");
        bytes
    }

    fn encode_variable_count(&self) -> Vec<u8> {
        match self.release {
            Release::V119 => self.encode(&self.variable_count.to_be_bytes()),
            _ => self.encode(&(self.variable_count as u16).to_be_bytes()),
        }
    }

    fn encode_observation_count(&self) -> Vec<u8> {
        match self.release {
            Release::V117 => self.encode(&(self.observation_count as u32).to_be_bytes()),
            _ => self.encode(&self.observation_count.to_be_bytes()),
        }
    }

    fn encode_label_len(&self) -> Vec<u8> {
        match self.release {
            Release::V117 => vec![self.label.len() as u8],
            _ => self.encode(&(self.label.len() as u16).to_be_bytes()),
        }
    }

    fn encode(&self, big_endian: &[u8]) -> Vec<u8> {
        match self.byte_order {
            ByteOrder::Msf => big_endian.to_vec(),
            ByteOrder::Lsf => big_endian.iter().rev().copied().collect(),
        }
    }
}

fn variable_count_for(release: Release) -> u32 {
    match release {
        Release::V119 => 0x0001_0203,
        _ => 0x0102,
    }
}

fn observation_count_for(release: Release) -> u64 {
    match release.layout() {
        Layout::Binary => 0x0102_0304,
        Layout::Tagged if release == Release::V117 => 0x0102_0304,
        Layout::Tagged => 0x0102_0304_0506_0708,
    }
}

fn padded(text: &[u8], len: usize) -> Vec<u8> {
    let mut bytes = text.to_vec();
    bytes.resize(len, 0);
    bytes
}

fn binary_order_marker(order: ByteOrder) -> u8 {
    match order {
        ByteOrder::Msf => 1,
        ByteOrder::Lsf => 2,
    }
}

fn tagged_order_marker(order: ByteOrder) -> &'static [u8] {
    match order {
        ByteOrder::Msf => b"MSF",
        ByteOrder::Lsf => b"LSF",
    }
}

fn parse(bytes: &[u8]) -> Result<Header, DtaError> {
    read_header(&mut Cursor::new(bytes))
}

fn tagged_with_release(release_text: &[u8]) -> Vec<u8> {
    let mut bytes = Sample::new(Release::V118, ByteOrder::Lsf).header_bytes();
    bytes.splice(28..31, release_text.iter().copied());
    bytes
}

#[test]
fn reads_header_for_every_supported_release_and_byte_order() -> Result<(), DtaError> {
    for release in ALL_RELEASES {
        for order in BOTH_ORDERS {
            let sample = Sample::new(release, order);
            let header = parse(&sample.file_bytes())?;
            assert_eq!(header, sample.expected_header(), "{release:?} {order:?}");
        }
    }
    Ok(())
}

#[test]
fn reports_layout_per_release() -> Result<(), DtaError> {
    for release in ALL_RELEASES {
        let header = parse(&Sample::new(release, ByteOrder::Lsf).header_bytes())?;
        let expected = if release.number() < 117 {
            Layout::Binary
        } else {
            Layout::Tagged
        };
        assert_eq!(header.layout(), expected);
    }
    Ok(())
}

#[test]
fn leaves_reader_just_past_the_header() -> Result<(), DtaError> {
    for release in ALL_RELEASES {
        for order in BOTH_ORDERS {
            let sample = Sample::new(release, order);
            let bytes = sample.file_bytes();
            let mut cursor = Cursor::new(bytes.as_slice());
            read_header(&mut cursor)?;
            assert_eq!(
                cursor.position() as usize,
                sample.header_bytes().len(),
                "{release:?} {order:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn binary_header_is_109_bytes() {
    let sample = Sample::new(Release::V114, ByteOrder::Msf);
    assert_eq!(sample.header_bytes().len(), 109);
}

#[test]
fn reads_empty_tagged_label_and_timestamp() -> Result<(), DtaError> {
    for release in [Release::V117, Release::V118, Release::V119] {
        let mut sample = Sample::new(release, ByteOrder::Msf);
        sample.label.clear();
        sample.timestamp.clear();
        let header = parse(&sample.header_bytes())?;
        assert!(header.label.is_empty());
        assert!(header.timestamp.is_empty());
    }
    Ok(())
}

#[test]
fn rejects_older_binary_releases() {
    for byte in [102u8, 105, 108, 110, 111, 112] {
        let mut bytes = Sample::new(Release::V113, ByteOrder::Lsf).header_bytes();
        bytes[0] = byte;
        let error = parse(&bytes).err();
        assert!(
            matches!(error, Some(DtaError::UnsupportedRelease(n)) if n == u16::from(byte)),
            "{error:?}"
        );
    }
}

#[test]
fn rejects_unsupported_tagged_releases() {
    for release in [&b"116"[..], b"120", b"121", b"115"] {
        let error = parse(&tagged_with_release(release)).err();
        let expected = String::from_utf8_lossy(release).parse::<u16>().ok();
        assert!(
            matches!(error, Some(DtaError::UnsupportedRelease(n)) if Some(n) == expected),
            "{error:?}"
        );
    }
}

#[test]
fn unsupported_release_message_names_the_release() {
    let message = DtaError::UnsupportedRelease(120).to_string();
    assert!(message.contains("120"), "{message}");
    assert!(message.contains("119"), "{message}");
}

#[test]
fn rejects_non_numeric_tagged_release() {
    let error = parse(&tagged_with_release(b"1x8")).err();
    assert!(
        matches!(&error, Some(DtaError::InvalidRelease(text)) if text == "1x8"),
        "{error:?}"
    );
}

#[test]
fn rejects_files_that_are_not_dta() {
    for bytes in [&b"PK\x03\x04"[..], b"\x00\x00", b"\xff"] {
        let error = parse(bytes).err();
        assert!(
            matches!(error, Some(DtaError::NotDta(b)) if b == bytes[0]),
            "{error:?}"
        );
    }
}

#[test]
fn rejects_unknown_binary_byte_order() {
    let mut bytes = Sample::new(Release::V115, ByteOrder::Lsf).header_bytes();
    bytes[1] = 3;
    let error = parse(&bytes).err();
    assert!(
        matches!(&error, Some(DtaError::UnknownByteOrder(marker)) if marker == "3"),
        "{error:?}"
    );
}

#[test]
fn rejects_unknown_tagged_byte_order() {
    let bytes = Sample::new(Release::V118, ByteOrder::Lsf).header_bytes();
    let text = String::from_utf8_lossy(&bytes).replace("LSF", "XYZ");
    let error = parse(text.as_bytes()).err();
    assert!(
        matches!(&error, Some(DtaError::UnknownByteOrder(marker)) if marker == "XYZ"),
        "{error:?}"
    );
}

#[test]
fn rejects_unsupported_binary_file_type() {
    let mut bytes = Sample::new(Release::V113, ByteOrder::Msf).header_bytes();
    bytes[2] = 2;
    let error = parse(&bytes).err();
    assert!(
        matches!(error, Some(DtaError::UnsupportedFileType(2))),
        "{error:?}"
    );
}

#[test]
fn rejects_wrong_closing_tag() {
    let mut bytes = Sample::new(Release::V117, ByteOrder::Msf).header_bytes();
    let end = bytes.len();
    bytes[end - 2] = b'X';
    let error = parse(&bytes).err();
    assert!(
        matches!(&error, Some(DtaError::UnexpectedTag { expected, found })
            if expected == "</header>" && found == "</headeX>"),
        "{error:?}"
    );
}

#[test]
fn rejects_wrong_opening_tag() {
    let error = parse(b"<stata_dtx><header>").err();
    assert!(
        matches!(&error, Some(DtaError::UnexpectedTag { expected, .. }) if expected == "stata_dta>"),
        "{error:?}"
    );
}

#[test]
fn reports_truncation_at_every_offset() {
    for release in ALL_RELEASES {
        let bytes = Sample::new(release, ByteOrder::Lsf).header_bytes();
        for len in 0..bytes.len() {
            let error = parse(&bytes[..len]).err();
            assert!(
                matches!(error, Some(DtaError::Truncated)),
                "{release:?} len {len}: {error:?}"
            );
        }
    }
}
