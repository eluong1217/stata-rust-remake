use std::fs;
use std::io::Cursor;
use std::path::Path;

use opendo_dta::{read_characteristics, read_data, read_metadata, read_strls, read_value_labels};

const CORPUS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/corpus");
const MUTATIONS_PER_FILE: usize = 3000;

fn read_everything(bytes: &[u8]) {
    let mut cursor = Cursor::new(bytes);
    if let Ok(metadata) = read_metadata(&mut cursor) {
        let _ = read_data(&mut cursor, &metadata);
        let _ = read_strls(&mut cursor, &metadata);
    }
    let _ = read_characteristics(&mut Cursor::new(bytes));
    let _ = read_value_labels(&mut Cursor::new(bytes));
}

fn corpus_files() -> Vec<Vec<u8>> {
    let mut files = Vec::new();
    for case in fs::read_dir(Path::new(CORPUS_DIR))
        .into_iter()
        .flatten()
        .flatten()
    {
        for name in ["input.dta", "expected.dta"] {
            if let Ok(bytes) = fs::read(case.path().join(name)) {
                files.push(bytes);
            }
        }
    }
    files
}

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

#[test]
fn truncated_corpus_files_do_not_panic() {
    for bytes in corpus_files() {
        for length in 0..bytes.len() {
            read_everything(&bytes[..length]);
        }
    }
}

#[test]
fn mutated_corpus_files_do_not_panic() {
    let mut rng = Lcg(0x5eed);
    for bytes in corpus_files() {
        for _ in 0..MUTATIONS_PER_FILE {
            let mut mutated = bytes.clone();
            for _ in 0..1 + rng.next() % 4 {
                let index = rng.next() as usize % mutated.len();
                mutated[index] = rng.next() as u8;
            }
            read_everything(&mutated);
        }
    }
}

#[test]
fn arbitrary_bytes_do_not_panic() {
    let mut rng = Lcg(7);
    for length in 0..512 {
        let bytes: Vec<u8> = (0..length).map(|_| rng.next() as u8).collect();
        read_everything(&bytes);
    }
}

#[test]
fn zero_variable_file_with_a_huge_observation_count_is_rejected() {
    let mut bytes = vec![113, 1, 1, 0, 0, 0, 60, 60, 60, 33, 60, 60];
    bytes.resize(118, 0);
    bytes[39] = 112;
    bytes[117] = 65;
    let mut cursor = Cursor::new(bytes);
    let metadata = read_metadata(&mut cursor).unwrap();
    assert!(matches!(
        read_data(&mut cursor, &metadata),
        Err(opendo_dta::DtaError::ImplausibleObservationCount(_))
    ));
}
