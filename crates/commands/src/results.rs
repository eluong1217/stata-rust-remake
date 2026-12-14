use std::collections::BTreeMap;

use opendo_data::{Dataset, MissingCode, NumericValue};
use opendo_eval::{evaluate, Column};
use opendo_lang::{parse_expression, Expr, StataError};

use crate::display::format_number;
use crate::select::eval_error;

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Number(NumericValue),
    Text(String),
}

impl Value {
    pub fn number(value: f64) -> Self {
        Value::Number(NumericValue::from_f64(value))
    }

    pub fn display(&self) -> String {
        match self {
            Value::Number(number) => format_number(*number, "%18.0g").trim().to_string(),
            Value::Text(text) => text.clone(),
        }
    }

    fn into_expr(self) -> Expr {
        match self {
            Value::Text(text) => Expr::Text(text),
            Value::Number(value) => match value.as_number() {
                Some(number) => Expr::Number(number),
                None => Expr::Missing(value.missing_code().and_then(MissingCode::letter)),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Matrix {
    pub rows: usize,
    pub cols: usize,
    pub cells: Vec<f64>,
    pub row_names: Vec<String>,
    pub col_names: Vec<String>,
}

impl Matrix {
    pub fn new(rows: usize, cols: usize, cells: Vec<f64>) -> Self {
        Matrix {
            rows,
            cols,
            cells,
            row_names: (1..=rows).map(|i| format!("r{i}")).collect(),
            col_names: (1..=cols).map(|i| format!("c{i}")).collect(),
        }
    }

    pub fn at(&self, row: usize, col: usize) -> f64 {
        self.cells[row * self.cols + col]
    }
}

#[derive(Debug, Default, Clone)]
pub struct ReturnStore {
    pub scalars: Vec<(String, Value)>,
    pub macros: Vec<(String, String)>,
    pub matrices: Vec<(String, Matrix)>,
}

impl ReturnStore {
    pub fn scalar(&self, name: &str) -> Option<&Value> {
        self.scalars
            .iter()
            .find(|(candidate, _)| candidate == name)
            .map(|(_, value)| value)
    }

    pub fn set_scalar(&mut self, name: &str, value: Value) {
        self.scalars.retain(|(candidate, _)| candidate != name);
        self.scalars.push((name.to_string(), value));
    }

    pub fn clear(&mut self) {
        *self = ReturnStore::default();
    }
}

#[derive(Debug, Default, Clone)]
pub struct Results {
    pub scalars: BTreeMap<String, Value>,
    pub matrices: BTreeMap<String, Matrix>,
    pub r: ReturnStore,
    pub e: ReturnStore,
    pub returning: ReturnStore,
}

fn missing_value() -> Value {
    Value::Number(NumericValue::missing(MissingCode::SYSTEM))
}

fn bind_all(
    arguments: &[Expr],
    data: &Dataset,
    results: &Results,
) -> Result<Vec<Expr>, StataError> {
    arguments
        .iter()
        .map(|argument| bind(argument, data, results))
        .collect()
}

pub fn bind(expr: &Expr, data: &Dataset, results: &Results) -> Result<Expr, StataError> {
    Ok(match expr {
        Expr::Variable(name) if !data.has_variable(name) && results.scalars.contains_key(name) => {
            results.scalars[name].clone().into_expr()
        }
        Expr::Call { name, arguments } => match (name.as_str(), arguments.as_slice()) {
            ("scalar", [Expr::Variable(scalar)]) => results
                .scalars
                .get(scalar)
                .cloned()
                .ok_or_else(|| StataError::new(111, format!("scalar {scalar} not found")))?
                .into_expr(),
            ("e", [Expr::Variable(item)]) if item == "sample" => expr.clone(),
            ("r" | "e", [Expr::Variable(item)]) => {
                let store = if name == "r" { &results.r } else { &results.e };
                store
                    .scalar(item)
                    .cloned()
                    .unwrap_or_else(missing_value)
                    .into_expr()
            }
            _ => Expr::Call {
                name: name.clone(),
                arguments: bind_all(arguments, data, results)?,
            },
        },
        Expr::Subscript { name, index } => Expr::Subscript {
            name: name.clone(),
            index: Box::new(bind(index, data, results)?),
        },
        Expr::Unary { op, operand } => Expr::Unary {
            op: *op,
            operand: Box::new(bind(operand, data, results)?),
        },
        Expr::Binary { op, left, right } => Expr::Binary {
            op: *op,
            left: Box::new(bind(left, data, results)?),
            right: Box::new(bind(right, data, results)?),
        },
        other => other.clone(),
    })
}

pub fn parse_bound(text: &str, data: &Dataset, results: &Results) -> Result<Expr, StataError> {
    let expr = parse_expression(text).map_err(|error| StataError::new(198, error.to_string()))?;
    bind(&expr, data, results)
}

pub fn evaluate_scalar(text: &str, results: &Results) -> Result<Value, StataError> {
    let data = Dataset::with_observations(1);
    let expr = parse_bound(text, &data, results)?;
    match evaluate(&expr, &data).map_err(eval_error)? {
        Column::Numeric(values) => Ok(values
            .first()
            .copied()
            .map_or_else(missing_value, Value::Number)),
        Column::Text(values) => Ok(Value::Text(values.into_iter().next().unwrap_or_default())),
    }
}
