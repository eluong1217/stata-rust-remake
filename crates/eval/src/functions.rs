use opendo_data::{MissingCode, NumericValue};

use crate::column::{number, round_to_float, system_missing};
use crate::{Column, EvalError};

type MathFunction = fn(f64) -> f64;

const KEEPS_MISSING: [(&str, MathFunction); 4] = [
    ("floor", f64::floor),
    ("ceil", f64::ceil),
    ("int", f64::trunc),
    ("trunc", f64::trunc),
];

const MATH: [(&str, MathFunction); 13] = [
    ("abs", f64::abs),
    ("sqrt", f64::sqrt),
    ("exp", f64::exp),
    ("ln", f64::ln),
    ("log", f64::ln),
    ("log10", log10),
    ("sin", f64::sin),
    ("cos", f64::cos),
    ("tan", f64::tan),
    ("asin", f64::asin),
    ("acos", f64::acos),
    ("atan", f64::atan),
    ("sign", sign),
];

pub(crate) fn call(name: &str, arguments: Vec<Column>) -> Result<Column, EvalError> {
    if let Some(&(_, function)) = MATH.iter().find(|(known, _)| *known == name) {
        let [x] = exactly(name, arguments)?;
        return map_numbers(x, |v| arithmetic(v, v, |a, _| function(a)));
    }
    if let Some(&(_, function)) = KEEPS_MISSING.iter().find(|(known, _)| *known == name) {
        let [x] = exactly(name, arguments)?;
        return map_numbers(x, |v| match v.as_number() {
            None => v,
            Some(a) => number(function(a)),
        });
    }
    match name {
        "float" => {
            let [x] = exactly(name, arguments)?;
            map_numbers(x, round_to_float)
        }
        "round" => round(name, arguments),
        "mod" => {
            let [x, y] = exactly(name, arguments)?;
            zip_numbers(x, y, |a, b| {
                if b < 0.0 {
                    f64::NAN
                } else {
                    a - b * (a / b).floor()
                }
            })
        }
        "min" => extreme(name, arguments, f64::min),
        "max" => extreme(name, arguments, f64::max),
        "inlist" => in_list(name, arguments),
        "inrange" => in_range(name, arguments),
        "missing" => any_missing(name, arguments),
        "cond" => cond(name, arguments),
        "substr" => {
            let [text, start, length] = exactly(name, arguments)?;
            let rows = texts(text)?
                .iter()
                .zip(numbers(start)?)
                .zip(numbers(length)?)
                .map(|((text, start), length)| substr(text, start, length))
                .collect();
            Ok(Column::Text(rows))
        }
        "strlen" => measure(name, arguments, |text| number(text.len() as f64)),
        "real" => measure(name, arguments, real),
        "strupper" => transform(name, arguments, str::to_ascii_uppercase),
        "strlower" => transform(name, arguments, str::to_ascii_lowercase),
        "strtrim" => transform(name, arguments, |text| text.trim_matches(' ').to_string()),
        "strpos" => {
            let [haystack, needle] = exactly(name, arguments)?;
            let rows = texts(haystack)?
                .iter()
                .zip(texts(needle)?)
                .map(|(haystack, needle)| {
                    number(haystack.find(&needle).map_or(0.0, |at| (at + 1) as f64))
                })
                .collect();
            Ok(Column::Numeric(rows))
        }
        _ => Err(EvalError::UnknownFunction(name.to_string())),
    }
}

pub(crate) fn arithmetic(
    a: NumericValue,
    b: NumericValue,
    operation: impl Fn(f64, f64) -> f64,
) -> NumericValue {
    match (a.as_number(), b.as_number()) {
        (Some(x), Some(y)) => number(operation(x, y)),
        _ => system_missing(),
    }
}

pub(crate) fn truth(value: bool) -> NumericValue {
    NumericValue::from_f64(f64::from(u8::from(value)))
}

pub(crate) fn numbers(column: Column) -> Result<Vec<NumericValue>, EvalError> {
    match column {
        Column::Numeric(values) => Ok(values),
        Column::Text(_) => Err(EvalError::TypeMismatch),
    }
}

fn texts(column: Column) -> Result<Vec<String>, EvalError> {
    match column {
        Column::Text(values) => Ok(values),
        Column::Numeric(_) => Err(EvalError::TypeMismatch),
    }
}

fn exactly<const N: usize>(name: &str, arguments: Vec<Column>) -> Result<[Column; N], EvalError> {
    arguments
        .try_into()
        .map_err(|_| EvalError::WrongArgumentCount(name.to_string()))
}

fn log10(x: f64) -> f64 {
    x.ln() / std::f64::consts::LN_10
}

fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

fn map_numbers(
    column: Column,
    function: impl Fn(NumericValue) -> NumericValue,
) -> Result<Column, EvalError> {
    Ok(Column::Numeric(
        numbers(column)?.into_iter().map(function).collect(),
    ))
}

fn zip_numbers(
    left: Column,
    right: Column,
    operation: impl Fn(f64, f64) -> f64,
) -> Result<Column, EvalError> {
    let rows = numbers(left)?
        .into_iter()
        .zip(numbers(right)?)
        .map(|(a, b)| arithmetic(a, b, &operation))
        .collect();
    Ok(Column::Numeric(rows))
}

fn round(name: &str, mut arguments: Vec<Column>) -> Result<Column, EvalError> {
    if let [only] = arguments.as_slice() {
        let units = Column::Numeric(vec![number(1.0); only.len()]);
        arguments.push(units);
    }
    let [x, units] = exactly(name, arguments)?;
    rounded(x, units)
}

fn extreme(
    name: &str,
    arguments: Vec<Column>,
    pick: fn(f64, f64) -> f64,
) -> Result<Column, EvalError> {
    let columns = at_least_one(name, arguments)?
        .into_iter()
        .map(numbers)
        .collect::<Result<Vec<_>, _>>()?;
    let rows = (0..row_count(&columns))
        .map(|row| {
            columns
                .iter()
                .filter_map(|column| column[row].as_number())
                .reduce(pick)
                .map_or_else(system_missing, number)
        })
        .collect();
    Ok(Column::Numeric(rows))
}

const MAX_NUMERIC_LIST: usize = 255;
const MAX_STRING_LIST: usize = 9;

fn in_list(name: &str, arguments: Vec<Column>) -> Result<Column, EvalError> {
    let wrong_count = || EvalError::WrongArgumentCount(name.to_string());
    let limit = match arguments.first() {
        Some(Column::Text(_)) => MAX_STRING_LIST,
        _ => MAX_NUMERIC_LIST,
    };
    if arguments.len() < 2 || arguments.len() > limit + 1 {
        return Err(wrong_count());
    }
    if arguments.iter().all(|c| matches!(c, Column::Text(_))) {
        let columns = arguments
            .into_iter()
            .map(texts)
            .collect::<Result<Vec<_>, _>>()?;
        let rows = (0..columns[0].len())
            .map(|row| truth(columns[1..].iter().any(|c| c[row] == columns[0][row])))
            .collect();
        return Ok(Column::Numeric(rows));
    }
    let columns = arguments
        .into_iter()
        .map(numbers)
        .collect::<Result<Vec<_>, _>>()?;
    let rows = (0..row_count(&columns))
        .map(|row| truth(columns[1..].iter().any(|c| c[row] == columns[0][row])))
        .collect();
    Ok(Column::Numeric(rows))
}

fn in_range(name: &str, arguments: Vec<Column>) -> Result<Column, EvalError> {
    let [z, a, b] = exactly(name, arguments)?;
    if let (Column::Text(z), Column::Text(a), Column::Text(b)) = (&z, &a, &b) {
        let rows = (0..z.len())
            .map(|row| truth(a[row] <= z[row] && z[row] <= b[row]))
            .collect();
        return Ok(Column::Numeric(rows));
    }
    let (z, a, b) = (numbers(z)?, numbers(a)?, numbers(b)?);
    let rows = (0..z.len())
        .map(|row| {
            let (low, high) = (a[row].as_number(), b[row].as_number());
            truth(match z[row].as_number() {
                None => low.is_none() && high.is_none(),
                Some(z) => low.map_or(true, |low| low <= z) && high.map_or(true, |high| z <= high),
            })
        })
        .collect();
    Ok(Column::Numeric(rows))
}

fn any_missing(name: &str, arguments: Vec<Column>) -> Result<Column, EvalError> {
    let columns = at_least_one(name, arguments)?;
    let rows = columns.first().map_or(0, Column::len);
    let flags = (0..rows)
        .map(|row| truth(columns.iter().any(|column| is_blank(column, row))))
        .collect();
    Ok(Column::Numeric(flags))
}

fn is_blank(column: &Column, row: usize) -> bool {
    match column {
        Column::Numeric(values) => values[row].is_missing(),
        Column::Text(values) => values[row].is_empty(),
    }
}

fn cond(name: &str, arguments: Vec<Column>) -> Result<Column, EvalError> {
    if !(3..=4).contains(&arguments.len()) {
        return Err(EvalError::WrongArgumentCount(name.to_string()));
    }
    let mut arguments = arguments.into_iter();
    let tests = arguments
        .next()
        .map(numbers)
        .transpose()?
        .unwrap_or_default();
    let branches: Vec<Column> = arguments.collect();
    let has_missing_branch = branches.len() == 3;
    let branch_of = |test: NumericValue| match test.as_number() {
        None if has_missing_branch => 2,
        Some(0.0) => 1,
        _ => 0,
    };
    let chosen = tests.into_iter().map(branch_of).enumerate();
    if branches.iter().all(|b| matches!(b, Column::Text(_))) {
        let branches = branches
            .into_iter()
            .map(texts)
            .collect::<Result<Vec<_>, _>>()?;
        let rows = chosen.map(|(row, b)| branches[b][row].clone()).collect();
        return Ok(Column::Text(rows));
    }
    let branches = branches
        .into_iter()
        .map(numbers)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Column::Numeric(
        chosen.map(|(row, b)| branches[b][row]).collect(),
    ))
}

fn at_least_one(name: &str, arguments: Vec<Column>) -> Result<Vec<Column>, EvalError> {
    if arguments.is_empty() {
        return Err(EvalError::WrongArgumentCount(name.to_string()));
    }
    Ok(arguments)
}

fn row_count(columns: &[Vec<NumericValue>]) -> usize {
    columns.first().map_or(0, Vec::len)
}

fn measure(
    name: &str,
    arguments: Vec<Column>,
    function: impl Fn(&str) -> NumericValue,
) -> Result<Column, EvalError> {
    let [text] = exactly(name, arguments)?;
    let rows = texts(text)?.iter().map(|t| function(t)).collect();
    Ok(Column::Numeric(rows))
}

fn transform(
    name: &str,
    arguments: Vec<Column>,
    function: impl Fn(&str) -> String,
) -> Result<Column, EvalError> {
    let [text] = exactly(name, arguments)?;
    let rows = texts(text)?.iter().map(|t| function(t)).collect();
    Ok(Column::Text(rows))
}

fn substr(text: &str, start: NumericValue, length: NumericValue) -> String {
    let bytes = text.as_bytes();
    let len = bytes.len() as f64;
    let Some(start) = start.as_number().map(f64::trunc) else {
        return String::new();
    };
    let begin = if start < 0.0 {
        len + start
    } else {
        start - 1.0
    };
    if start == 0.0 || begin < 0.0 || begin >= len {
        return String::new();
    }
    let end = length
        .as_number()
        .map_or(len, |length| (begin + length.trunc()).min(len));
    if end <= begin {
        return String::new();
    }
    String::from_utf8_lossy(&bytes[begin as usize..end as usize]).into_owned()
}

fn real(text: &str) -> NumericValue {
    let trimmed = text.trim();
    trimmed
        .parse::<MissingCode>()
        .map(NumericValue::missing)
        .ok()
        .or_else(|| trimmed.parse::<f64>().ok().map(number))
        .unwrap_or_else(system_missing)
}

fn rounded(x: Column, units: Column) -> Result<Column, EvalError> {
    let rows = numbers(x)?
        .into_iter()
        .zip(numbers(units)?)
        .map(|(a, b)| match a.as_number() {
            None => a,
            Some(_) => arithmetic(a, b, |a, b| (a / b + 0.5).floor() * b),
        })
        .collect();
    Ok(Column::Numeric(rows))
}
