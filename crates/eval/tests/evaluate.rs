use std::error::Error;

use opendo_data::{Dataset, MissingCode, NumericColumn, NumericValue, StorageType};
use opendo_eval::{evaluate, Column, EvalError};
use opendo_lang::parse_expression;

type TestResult = Result<(), Box<dyn Error>>;

fn n(value: f64) -> NumericValue {
    NumericValue::from_f64(value)
}

fn missing(letter: Option<char>) -> NumericValue {
    let code = letter.and_then(MissingCode::from_letter);
    NumericValue::missing(code.unwrap_or(MissingCode::SYSTEM))
}

fn dot() -> NumericValue {
    missing(None)
}

fn dataset() -> Result<Dataset, Box<dyn Error>> {
    let mut data = Dataset::new();
    let x = Column::Numeric(vec![n(0.1), n(2.5), missing(Some('a')), n(-1.0)]);
    data.add_variable("x", StorageType::Float, x.into_array(StorageType::Float)?)?;
    let count = Column::Numeric(vec![n(1.0), n(0.0), dot(), n(100.0)]);
    data.add_variable(
        "count",
        StorageType::Byte,
        count.into_array(StorageType::Byte)?,
    )?;
    let name = Column::Text(["ab", "", "Cd", " e "].map(String::from).to_vec());
    data.add_variable(
        "name",
        StorageType::Str(3),
        name.into_array(StorageType::Str(3))?,
    )?;
    Ok(data)
}

fn eval(text: &str) -> Result<Column, Box<dyn Error>> {
    Ok(evaluate(&parse_expression(text)?, &dataset()?)?)
}

fn numbers(text: &str) -> Result<Vec<NumericValue>, Box<dyn Error>> {
    match eval(text)? {
        Column::Numeric(values) => Ok(values),
        Column::Text(_) => Err(format!("{text} gave strings").into()),
    }
}

fn strings(text: &str) -> Result<Vec<String>, Box<dyn Error>> {
    match eval(text)? {
        Column::Text(values) => Ok(values),
        Column::Numeric(_) => Err(format!("{text} gave numbers").into()),
    }
}

fn first(text: &str) -> Result<NumericValue, Box<dyn Error>> {
    numbers(text)?
        .first()
        .copied()
        .ok_or_else(|| "empty".into())
}

fn error(text: &str) -> Result<EvalError, Box<dyn Error>> {
    match evaluate(&parse_expression(text)?, &dataset()?) {
        Err(error) => Ok(error),
        Ok(column) => Err(format!("{text} gave {column:?}").into()),
    }
}

#[test]
fn float_columns_are_compared_in_double() -> TestResult {
    assert_eq!(first("x == 0.1")?, n(0.0));
    assert_eq!(first("x == float(0.1)")?, n(1.0));
    assert_eq!(first("x")?, n(f64::from(0.1f32)));
    Ok(())
}

#[test]
fn arithmetic_propagates_system_missing() -> TestResult {
    assert_eq!(numbers("x + 1")?[2], dot());
    assert_eq!(first(".a + 1")?, dot());
    assert_eq!(first("-.b")?, dot());
    assert_eq!(first("1 / 0")?, dot());
    assert_eq!(first("0 / 0")?, dot());
    assert_eq!(first("1e300 * 1e300")?, dot());
    assert_eq!(first("(-8) ^ 0.5")?, dot());
    assert_eq!(first("2 ^ 10")?, n(1024.0));
    Ok(())
}

#[test]
fn comparisons_order_missing_above_numbers() -> TestResult {
    assert_eq!(numbers("x > 1e300")?, vec![n(0.0), n(0.0), n(1.0), n(0.0)]);
    assert_eq!(first(".a > .")?, n(1.0));
    assert_eq!(first(".z == .z")?, n(1.0));
    assert_eq!(first(". < .a")?, n(1.0));
    assert_eq!(numbers("x < .")?, vec![n(1.0), n(1.0), n(0.0), n(1.0)]);
    Ok(())
}

#[test]
fn logic_treats_missing_as_true() -> TestResult {
    assert_eq!(first(". & 1")?, n(1.0));
    assert_eq!(first("!.")?, n(0.0));
    assert_eq!(first("0 | 0")?, n(0.0));
    assert_eq!(numbers("!count")?, vec![n(0.0), n(1.0), n(0.0), n(0.0)]);
    Ok(())
}

#[test]
fn observation_numbers_and_subscripts() -> TestResult {
    assert_eq!(numbers("_n")?, vec![n(1.0), n(2.0), n(3.0), n(4.0)]);
    assert_eq!(numbers("_N")?, vec![n(4.0); 4]);
    assert_eq!(numbers("count[_n-1]")?, vec![dot(), n(1.0), n(0.0), dot()]);
    assert_eq!(numbers("count[_N]")?, vec![n(100.0); 4]);
    assert_eq!(strings("name[_n+1]")?, vec!["", "Cd", " e ", ""]);
    Ok(())
}

#[test]
fn string_operations() -> TestResult {
    assert_eq!(strings("name + \"!\"")?, vec!["ab!", "!", "Cd!", " e !"]);
    assert_eq!(
        numbers("name == \"\"")?,
        vec![n(0.0), n(1.0), n(0.0), n(0.0)]
    );
    assert_eq!(first("\"B\" < \"a\"")?, n(1.0));
    assert_eq!(strings("strupper(name)")?, vec!["AB", "", "CD", " E "]);
    assert_eq!(strings("strtrim(name)")?[3], "e");
    assert_eq!(strings("substr(\"hello\", 2, 3)")?[0], "ell");
    assert_eq!(strings("substr(\"hello\", -3, .)")?[0], "llo");
    assert_eq!(strings("substr(\"hello\", 0, 2)")?[0], "");
    assert_eq!(first("strlen(\"hello\")")?, n(5.0));
    assert_eq!(first("strpos(\"hello\", \"l\")")?, n(3.0));
    assert_eq!(first("strpos(\"hello\", \"z\")")?, n(0.0));
    assert_eq!(first("real(\" 1e3 \")")?, n(1000.0));
    assert_eq!(first("real(\"abc\")")?, dot());
    assert_eq!(first("real(\".b\")")?, missing(Some('b')));
    Ok(())
}

#[test]
fn math_functions() -> TestResult {
    assert_eq!(first("sqrt(-1)")?, dot());
    assert_eq!(first("ln(0)")?, dot());
    assert_eq!(first("abs(-2)")?, n(2.0));
    assert_eq!(first("int(-2.5)")?, n(-2.0));
    assert_eq!(first("floor(-2.5)")?, n(-3.0));
    assert_eq!(first("ceil(-2.5)")?, n(-2.0));
    assert_eq!(first("sign(0)")?, n(0.0));
    assert_eq!(first("round(2.4)")?, n(2.0));
    assert_eq!(first("round(17, 5)")?, n(15.0));
    assert_eq!(first("round(-2.5)")?, n(-2.0));
    assert_eq!(first("round(2.5)")?, n(3.0));
    assert_eq!(first("mod(7, 3)")?, n(1.0));
    assert_eq!(first("mod(7, 0)")?, dot());
    assert_eq!(numbers("max(x, count)")?[2], dot());
    assert_eq!(first("min(3, ., 1)")?, n(1.0));
    assert_eq!(first("max(., .a)")?, dot());
    assert_eq!(
        numbers("missing(x, name)")?,
        vec![n(0.0), n(1.0), n(1.0), n(0.0)]
    );
    assert_eq!(
        numbers("cond(count, 10, 20, 30)")?,
        vec![n(10.0), n(20.0), n(30.0), n(10.0)]
    );
    assert_eq!(numbers("cond(count, 10, 20)")?[2], n(10.0));
    assert_eq!(strings("cond(count, \"y\", \"n\")")?[1], "n");
    assert_eq!(first("float(1e39)")?, dot());
    assert!((first("_pi")?.to_f64() - std::f64::consts::PI).abs() < 1e-15);
    Ok(())
}

#[test]
fn inlist_and_inrange() -> TestResult {
    let flags = |text: &str| -> Result<Vec<f64>, Box<dyn Error>> {
        Ok(numbers(text)?
            .iter()
            .filter_map(|v| v.as_number())
            .collect())
    };
    assert_eq!(flags("inlist(count, 1, 100)")?, [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(flags("inlist(count, 1, .)")?, [1.0, 0.0, 1.0, 0.0]);
    assert_eq!(flags("inlist(name, \"ab\", \"Cd\")")?, [1.0, 0.0, 1.0, 0.0]);
    assert_eq!(error("inlist(count, \"a\")")?.return_code(), 109);
    assert_eq!(error("inlist(name, 1)")?.return_code(), 109);
    assert_eq!(error("inlist(count)")?.return_code(), 198);
    assert_eq!(flags("inrange(count, 0, 1)")?, [1.0, 1.0, 0.0, 0.0]);
    assert_eq!(flags("inrange(count, ., 1)")?, [1.0, 1.0, 0.0, 0.0]);
    assert_eq!(flags("inrange(count, 1, .)")?, [1.0, 0.0, 0.0, 1.0]);
    assert_eq!(flags("inrange(count, ., .)")?, [1.0, 1.0, 0.0, 1.0]);
    assert_eq!(flags("inrange(name, \"a\", \"b\")")?, [1.0, 0.0, 0.0, 0.0]);
    assert_eq!(error("inrange(count, \"a\", 1)")?.return_code(), 109);
    Ok(())
}

#[test]
fn variable_abbreviations_resolve() -> TestResult {
    assert_eq!(numbers("cou")?, numbers("count")?);
    assert_eq!(error("zzz")?.return_code(), 111);
    Ok(())
}

#[test]
fn errors_carry_return_codes() -> TestResult {
    assert_eq!(error("name + 1")?, EvalError::TypeMismatch);
    assert_eq!(error("name + 1")?.return_code(), 109);
    assert_eq!(error("-name")?.return_code(), 109);
    assert_eq!(error("name * name")?.return_code(), 109);
    assert_eq!(error("sqrt(name)")?.return_code(), 109);
    assert_eq!(
        error("nosuch(1)")?,
        EvalError::UnknownFunction("nosuch".to_string())
    );
    assert_eq!(
        error("sqrt(1, 2)")?,
        EvalError::WrongArgumentCount("sqrt".to_string())
    );
    Ok(())
}

#[test]
fn storage_rounds_and_bounds_values() -> TestResult {
    let values = Column::Numeric(vec![n(2.7), n(-2.7), n(101.0), missing(Some('c')), n(1e39)]);
    let read = |storage: StorageType| -> Result<Vec<NumericValue>, Box<dyn Error>> {
        let array = values.clone().into_array(storage)?;
        let column = NumericColumn::new(array.as_ref()).ok_or("not numeric")?;
        Ok(column.values().collect())
    };
    assert_eq!(
        read(StorageType::Byte)?,
        vec![n(2.0), n(-2.0), dot(), missing(Some('c')), dot()]
    );
    let floats = read(StorageType::Float)?;
    assert_eq!(floats[0], n(f64::from(2.7f32)));
    assert_eq!(floats[3], missing(Some('c')));
    assert_eq!(floats[4], dot());
    assert_eq!(read(StorageType::Double)?[0], n(2.7));
    let text = Column::Text(vec!["héllo".to_string()]);
    assert!(text.clone().into_array(StorageType::Str(2)).is_ok());
    assert_eq!(
        text.into_array(StorageType::Double).err(),
        Some(EvalError::TypeMismatch)
    );
    Ok(())
}
