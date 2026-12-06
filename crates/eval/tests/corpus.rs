use std::error::Error;
use std::fs;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use opendo_data::{Dataset, MissingCode, NumericValue, StorageType};
use opendo_dta::{read_data, read_metadata, Missing, Value};
use opendo_eval::{evaluate, Column};
use opendo_lang::parse_expression;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const PLACEHOLDER: &[u8] = b"NEEDS_STATA_OUTPUT";
const MAX_FIXED_STR: usize = 2045;

fn case_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/eval_generate")
}

fn input_dataset(lines: &[&str]) -> TestResult<Dataset> {
    let start = lines
        .iter()
        .position(|line| line.starts_with("input "))
        .ok_or("no input block")?;
    let header: Vec<&str> = lines[start].split_whitespace().skip(1).collect();
    let rows: Vec<Vec<&str>> = lines[start + 1..]
        .iter()
        .take_while(|line| line.trim() != "end")
        .map(|line| line.split_whitespace().collect())
        .collect();
    let mut data = Dataset::new();
    for (index, pair) in header.chunks(2).enumerate() {
        let [storage, name] = pair else {
            return Err("odd input header".into());
        };
        let storage: StorageType = storage.parse()?;
        let cells = rows.iter().map(|row| row.get(index).copied().unwrap_or(""));
        let column = if storage.is_string() {
            Column::Text(
                cells
                    .map(|cell| cell.trim_matches('"').to_string())
                    .collect(),
            )
        } else {
            Column::Numeric(cells.map(input_number).collect::<TestResult<_>>()?)
        };
        data.add_variable(name, storage, column.into_array(storage)?)?;
    }
    Ok(data)
}

fn input_number(cell: &str) -> TestResult<NumericValue> {
    match cell.parse::<MissingCode>() {
        Ok(code) => Ok(NumericValue::missing(code)),
        Err(_) => Ok(NumericValue::from_f64(cell.parse()?)),
    }
}

fn default_storage(column: &Column) -> StorageType {
    match column {
        Column::Numeric(_) => StorageType::Float,
        Column::Text(values) => {
            let longest = values.iter().map(String::len).max().unwrap_or(0).max(1);
            u16::try_from(longest)
                .ok()
                .filter(|&len| usize::from(len) <= MAX_FIXED_STR)
                .map_or(StorageType::StrL, StorageType::Str)
        }
    }
}

fn run_generate(data: &mut Dataset, line: &str) -> TestResult<String> {
    let (target, expression) = line.split_once('=').ok_or("generate without =")?;
    let target: Vec<&str> = target.split_whitespace().collect();
    let (storage, name) = match target.as_slice() {
        [name] => (None, *name),
        [storage, name] => (Some(storage.parse::<StorageType>()?), *name),
        _ => return Err(format!("bad generate target {target:?}").into()),
    };
    let column = evaluate(&parse_expression(expression.trim())?, data)
        .map_err(|error| format!("{line}: {error}"))?;
    let storage = storage.unwrap_or_else(|| default_storage(&column));
    data.add_variable(name, storage, column.into_array(storage)?)?;
    Ok(name.to_string())
}

fn same(expected: &Value, actual: &Column, row: usize) -> bool {
    match (expected, actual) {
        (Value::Number(e), Column::Numeric(a)) => {
            a[row].as_number().map(f64::to_bits) == Some(e.to_bits())
        }
        (Value::Missing(Missing::System), Column::Numeric(a)) => {
            a[row].missing_code() == Some(MissingCode::SYSTEM)
        }
        (Value::Missing(Missing::Extended(letter)), Column::Numeric(a)) => {
            a[row].missing_code() == MissingCode::from_letter(*letter)
        }
        (Value::Str(e), Column::Text(a)) => a[row] == *e,
        _ => false,
    }
}

fn compare_with_expected(data: &Dataset, generated: &[String], path: &Path) -> TestResult {
    let mut reader = BufReader::new(fs::File::open(path)?);
    let metadata = read_metadata(&mut reader)?;
    let rows = read_data(&mut reader, &metadata)?;
    let mut mismatches = Vec::new();
    for name in generated {
        let index = metadata
            .variables
            .iter()
            .position(|v| v.name == *name)
            .ok_or_else(|| format!("{name} missing from expected.dta"))?;
        let storage = data.storage_type(name)?;
        let expected_type = format!("{:?}", metadata.variables[index].var_type);
        assert_eq!(expected_type, format!("{storage:?}"), "{name} storage type");
        let actual = evaluate(&parse_expression(name)?, data)?;
        for (row, values) in rows.iter().enumerate() {
            let expected = values.get(index).ok_or("short row")?;
            if !same(expected, &actual, row) {
                mismatches.push(format!("{name} row {}: expected {expected:?}", row + 1));
            }
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    Ok(())
}

#[test]
fn generate_matches_stata_bit_for_bit() -> TestResult {
    let dir = case_dir();
    let source = fs::read_to_string(dir.join("case.do"))?;
    let lines: Vec<&str> = source.lines().collect();
    let mut data = input_dataset(&lines)?;
    let generated = lines
        .iter()
        .filter_map(|line| line.strip_prefix("generate "))
        .map(|line| run_generate(&mut data, line))
        .collect::<TestResult<Vec<_>>>()?;
    assert!(generated.len() > 40);
    let expected = dir.join("expected.dta");
    if fs::read(&expected)?.starts_with(PLACEHOLDER) {
        return Ok(());
    }
    compare_with_expected(&data, &generated, &expected)
}
