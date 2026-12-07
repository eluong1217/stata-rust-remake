use std::cmp::Ordering;

use arrow_array::{Array, LargeStringArray, StringArray};
use opendo_data::{compare_strings, DataError, Dataset, MissingCode, NumericColumn, NumericValue};
use opendo_lang::{resolve_varlist, BinaryOp, Expr, UnaryOp};

use crate::column::{number, system_missing};
use crate::functions::{arithmetic, call, numbers, truth};
use crate::{Column, EvalError};

pub fn evaluate(expr: &Expr, data: &Dataset) -> Result<Column, EvalError> {
    Evaluator { data }.eval(expr)
}

fn is_sample_flag(name: &str, arguments: &[Expr]) -> bool {
    matches!((name, arguments), ("e", [Expr::Variable(item)]) if item == "sample")
}

struct Evaluator<'a> {
    data: &'a Dataset,
}

impl Evaluator<'_> {
    fn eval(&self, expr: &Expr) -> Result<Column, EvalError> {
        let rows = self.data.n_obs();
        let constant = |value: NumericValue| Column::Numeric(vec![value; rows]);
        Ok(match expr {
            Expr::Number(value) => constant(number(*value)),
            Expr::Missing(letter) => constant(missing_literal(*letter)),
            Expr::Text(text) => Column::Text(vec![text.clone(); rows]),
            Expr::Variable(name) if name == "_pi" && !self.data.has_variable(name) => {
                constant(number(std::f64::consts::PI))
            }
            Expr::Variable(name) => self.variable(name)?,
            Expr::ObservationNumber => Column::Numeric((1..=rows).map(count).collect()),
            Expr::ObservationCount => constant(count(rows)),
            Expr::Subscript { name, index } => self.subscript(name, index)?,
            Expr::Call { name, arguments } if is_sample_flag(name, arguments) => {
                let mask = self.data.estimation_sample();
                Column::Numeric(
                    (0..rows)
                        .map(|row| number(f64::from(mask.is_some_and(|m| m[row]))))
                        .collect(),
                )
            }
            Expr::Call { name, arguments } => {
                let arguments = arguments
                    .iter()
                    .map(|argument| self.eval(argument))
                    .collect::<Result<Vec<_>, _>>()?;
                call(name, arguments)?
            }
            Expr::Unary { op, operand } => unary(*op, self.eval(operand)?)?,
            Expr::Binary { op, left, right } => binary(*op, self.eval(left)?, self.eval(right)?)?,
        })
    }

    fn variable(&self, name: &str) -> Result<Column, EvalError> {
        let name = self.resolve(name)?;
        let array = self.data.column(&name)?;
        if let Some(values) = NumericColumn::new(array.as_ref()) {
            return Ok(Column::Numeric(values.values().collect()));
        }
        let any = array.as_any();
        let texts: Vec<String> = if let Some(strings) = any.downcast_ref::<StringArray>() {
            strings.iter().map(owned).collect()
        } else if let Some(strings) = any.downcast_ref::<LargeStringArray>() {
            strings.iter().map(owned).collect()
        } else {
            return Err(EvalError::TypeMismatch);
        };
        Ok(Column::Text(texts))
    }

    fn resolve(&self, name: &str) -> Result<String, EvalError> {
        if self.data.has_variable(name) {
            return Ok(name.to_string());
        }
        let names: Vec<&str> = self.data.variable_names().collect();
        resolve_varlist(name, &names)?
            .into_iter()
            .next()
            .ok_or_else(|| DataError::VariableNotFound(name.to_string()).into())
    }

    fn subscript(&self, name: &str, index: &Expr) -> Result<Column, EvalError> {
        let source = self.variable(name)?;
        let rows: Vec<Option<usize>> = numbers(self.eval(index)?)?
            .into_iter()
            .map(|position| row_at(position, source.len()))
            .collect();
        Ok(match source {
            Column::Numeric(values) => Column::Numeric(
                rows.iter()
                    .map(|row| row.map_or_else(system_missing, |r| values[r]))
                    .collect(),
            ),
            Column::Text(values) => Column::Text(
                rows.iter()
                    .map(|row| row.map_or_else(String::new, |r| values[r].clone()))
                    .collect(),
            ),
        })
    }
}

fn owned(text: Option<&str>) -> String {
    text.unwrap_or_default().to_string()
}

fn missing_literal(letter: Option<char>) -> NumericValue {
    let code = letter.and_then(MissingCode::from_letter);
    NumericValue::missing(code.unwrap_or(MissingCode::SYSTEM))
}

fn count(n: usize) -> NumericValue {
    number(n as f64)
}

fn row_at(position: NumericValue, len: usize) -> Option<usize> {
    let whole = position.as_number()?.trunc();
    (whole >= 1.0 && whole <= len as f64).then(|| whole as usize - 1)
}

fn unary(op: UnaryOp, operand: Column) -> Result<Column, EvalError> {
    let values = numbers(operand)?.into_iter().map(|value| match op {
        UnaryOp::Negate => arithmetic(value, value, |x, _| -x),
        UnaryOp::Not => truth(!is_true(value)),
    });
    Ok(Column::Numeric(values.collect()))
}

fn binary(op: BinaryOp, left: Column, right: Column) -> Result<Column, EvalError> {
    match (left, right) {
        (Column::Numeric(a), Column::Numeric(b)) => Ok(Column::Numeric(
            a.into_iter()
                .zip(b)
                .map(|(x, y)| numeric_op(op, x, y))
                .collect(),
        )),
        (Column::Text(a), Column::Text(b)) => text_op(op, a, b),
        _ => Err(EvalError::TypeMismatch),
    }
}

fn numeric_op(op: BinaryOp, a: NumericValue, b: NumericValue) -> NumericValue {
    match op {
        BinaryOp::Or => truth(is_true(a) || is_true(b)),
        BinaryOp::And => truth(is_true(a) && is_true(b)),
        BinaryOp::Add => arithmetic(a, b, |x, y| x + y),
        BinaryOp::Subtract => arithmetic(a, b, |x, y| x - y),
        BinaryOp::Multiply => arithmetic(a, b, |x, y| x * y),
        BinaryOp::Divide => arithmetic(a, b, |x, y| x / y),
        BinaryOp::Power => arithmetic(a, b, f64::powf),
        comparison => truth(holds(comparison, a.cmp(&b))),
    }
}

fn text_op(op: BinaryOp, a: Vec<String>, b: Vec<String>) -> Result<Column, EvalError> {
    let pairs = a.into_iter().zip(b);
    match op {
        BinaryOp::Add => Ok(Column::Text(pairs.map(|(x, y)| x + &y).collect())),
        BinaryOp::Equal
        | BinaryOp::NotEqual
        | BinaryOp::Greater
        | BinaryOp::Less
        | BinaryOp::GreaterEqual
        | BinaryOp::LessEqual => Ok(Column::Numeric(
            pairs
                .map(|(x, y)| truth(holds(op, compare_strings(&x, &y))))
                .collect(),
        )),
        _ => Err(EvalError::TypeMismatch),
    }
}

fn holds(op: BinaryOp, ordering: Ordering) -> bool {
    match op {
        BinaryOp::Equal => ordering == Ordering::Equal,
        BinaryOp::NotEqual => ordering != Ordering::Equal,
        BinaryOp::Greater => ordering == Ordering::Greater,
        BinaryOp::Less => ordering == Ordering::Less,
        BinaryOp::GreaterEqual => ordering != Ordering::Less,
        BinaryOp::LessEqual => ordering != Ordering::Greater,
        _ => false,
    }
}

fn is_true(value: NumericValue) -> bool {
    value.as_number() != Some(0.0)
}
