use opendo_lang::{Command, Context, StataError};

use crate::display::format_number;
use crate::results::{evaluate_scalar, Matrix, Results, Value};
use crate::scalar::valid_name;
use crate::select::{invalid_syntax, reject_options};
use crate::state::DataState;
use crate::{Registry, StataCommand};

pub fn register_matrix(registry: &mut Registry<DataState>) {
    registry.register(Box::new(MatrixCommand));
}

fn conformability() -> StataError {
    StataError::new(503, "conformability error")
}

fn not_found(name: &str) -> StataError {
    StataError::new(111, format!("matrix {name} not found"))
}

enum Operand {
    Scalar(f64),
    Matrix(Matrix),
}

struct Parser<'a> {
    chars: Vec<char>,
    pos: usize,
    results: &'a Results,
}

fn parse_expression(text: &str, results: &Results) -> Result<Matrix, StataError> {
    let mut parser = Parser {
        chars: text.chars().collect(),
        pos: 0,
        results,
    };
    let operand = parser.sum()?;
    parser.skip_blanks();
    if parser.pos < parser.chars.len() {
        return Err(invalid_syntax());
    }
    match operand {
        Operand::Matrix(matrix) => Ok(matrix),
        Operand::Scalar(value) => Ok(Matrix::new(1, 1, vec![value])),
    }
}

impl Parser<'_> {
    fn skip_blanks(&mut self) {
        while self.chars.get(self.pos).is_some_and(|c| c.is_whitespace()) {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.skip_blanks();
        self.chars.get(self.pos).copied()
    }

    fn sum(&mut self) -> Result<Operand, StataError> {
        let mut left = self.product()?;
        while let Some(op @ ('+' | '-')) = self.peek() {
            self.pos += 1;
            let right = self.product()?;
            left = combine(left, right, op)?;
        }
        Ok(left)
    }

    fn product(&mut self) -> Result<Operand, StataError> {
        let mut left = self.unary()?;
        while let Some(op @ ('*' | '/')) = self.peek() {
            self.pos += 1;
            let right = self.unary()?;
            left = combine(left, right, op)?;
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Operand, StataError> {
        if self.peek() == Some('-') {
            self.pos += 1;
            return combine(Operand::Scalar(-1.0), self.unary()?, '*');
        }
        let mut operand = self.primary()?;
        while self.peek() == Some('\'') {
            self.pos += 1;
            operand = match operand {
                Operand::Matrix(matrix) => Operand::Matrix(transpose(&matrix)),
                scalar => scalar,
            };
        }
        Ok(operand)
    }

    fn primary(&mut self) -> Result<Operand, StataError> {
        match self.peek() {
            Some('(') => self.parenthesized(),
            Some(c) if c.is_ascii_alphabetic() || c == '_' => self.named(),
            Some(c) if c.is_ascii_digit() || c == '.' => {
                let start = self.pos;
                while self.chars.get(self.pos).is_some_and(|c| {
                    c.is_ascii_alphanumeric() || *c == '.' || self.exponent_sign(*c)
                }) {
                    self.pos += 1;
                }
                self.scalar_text(start, self.pos)
            }
            _ => Err(invalid_syntax()),
        }
    }

    fn exponent_sign(&self, c: char) -> bool {
        (c == '+' || c == '-')
            && matches!(self.chars.get(self.pos.wrapping_sub(1)), Some('e' | 'E'))
    }

    fn matching_paren(&self, open: usize) -> Result<usize, StataError> {
        let mut depth = 0;
        for (offset, c) in self.chars[open..].iter().enumerate() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(open + offset);
                    }
                }
                _ => {}
            }
        }
        Err(StataError::new(198, "unmatched parenthesis"))
    }

    fn slice(&self, start: usize, end: usize) -> String {
        self.chars[start..end].iter().collect()
    }

    fn scalar_text(&self, start: usize, end: usize) -> Result<Operand, StataError> {
        match evaluate_scalar(&self.slice(start, end), self.results)? {
            Value::Number(number) => Ok(Operand::Scalar(number.as_number().unwrap_or(f64::NAN))),
            Value::Text(_) => Err(StataError::new(109, "type mismatch")),
        }
    }

    fn parenthesized(&mut self) -> Result<Operand, StataError> {
        let open = self.pos;
        let close = self.matching_paren(open)?;
        let inner = self.slice(open + 1, close);
        self.pos = close + 1;
        if has_top_level_separator(&inner) {
            return literal(&inner, self.results).map(Operand::Matrix);
        }
        let mut nested = Parser {
            chars: inner.chars().collect(),
            pos: 0,
            results: self.results,
        };
        let operand = nested.sum()?;
        nested.skip_blanks();
        if nested.pos < nested.chars.len() {
            return Err(invalid_syntax());
        }
        Ok(operand)
    }

    fn named(&mut self) -> Result<Operand, StataError> {
        let start = self.pos;
        while self
            .chars
            .get(self.pos)
            .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
        {
            self.pos += 1;
        }
        let name = self.slice(start, self.pos);
        if self.chars.get(self.pos) == Some(&'(') {
            let close = self.matching_paren(self.pos)?;
            let arguments = self.slice(self.pos + 1, close);
            self.pos = close + 1;
            let stored = stored_matrix(self.results, &self.slice(start, self.pos));
            if let Some(matrix) = stored {
                return Ok(Operand::Matrix(matrix.clone()));
            }
            return match name.as_str() {
                "I" => identity(&arguments, self.results),
                "J" => constant(&arguments, self.results),
                _ => self.scalar_text(start, self.pos),
            };
        }
        match self.results.matrices.get(&name) {
            Some(matrix) => Ok(Operand::Matrix(matrix.clone())),
            None => self.scalar_text(start, self.pos),
        }
    }
}

fn has_top_level_separator(text: &str) -> bool {
    let mut depth = 0;
    text.chars().any(|c| match c {
        '(' => {
            depth += 1;
            false
        }
        ')' => {
            depth -= 1;
            false
        }
        ',' | '\\' => depth == 0,
        _ => false,
    })
}

fn split_top_level(text: &str, separator: char) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut depth = 0;
    for c in text.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        match parts.last_mut() {
            Some(_) if c == separator && depth == 0 => parts.push(String::new()),
            Some(part) => part.push(c),
            None => {}
        }
    }
    parts
}

fn number(text: &str, results: &Results) -> Result<f64, StataError> {
    match evaluate_scalar(text, results)? {
        Value::Number(value) => Ok(value.as_number().unwrap_or(f64::NAN)),
        Value::Text(_) => Err(StataError::new(109, "type mismatch")),
    }
}

fn literal(text: &str, results: &Results) -> Result<Matrix, StataError> {
    let rows: Vec<Vec<String>> = split_top_level(text, '\\')
        .iter()
        .map(|row| split_top_level(row, ','))
        .collect();
    let cols = rows.first().map_or(0, Vec::len);
    if rows.iter().any(|row| row.len() != cols) {
        return Err(conformability());
    }
    let cells = rows
        .iter()
        .flatten()
        .map(|cell| number(cell, results))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Matrix::new(rows.len(), cols, cells))
}

fn dimension(text: &str, results: &Results) -> Result<usize, StataError> {
    let value = number(text, results)?;
    if value.is_nan() || value < 1.0 {
        return Err(StataError::new(198, "invalid matrix dimension"));
    }
    Ok(value as usize)
}

fn identity(arguments: &str, results: &Results) -> Result<Operand, StataError> {
    let size = dimension(arguments, results)?;
    let mut cells = vec![0.0; size * size];
    for i in 0..size {
        cells[i * size + i] = 1.0;
    }
    Ok(Operand::Matrix(Matrix::new(size, size, cells)))
}

fn constant(arguments: &str, results: &Results) -> Result<Operand, StataError> {
    match split_top_level(arguments, ',').as_slice() {
        [rows, cols, value] => {
            let (rows, cols) = (dimension(rows, results)?, dimension(cols, results)?);
            let value = number(value, results)?;
            Ok(Operand::Matrix(Matrix::new(
                rows,
                cols,
                vec![value; rows * cols],
            )))
        }
        _ => Err(invalid_syntax()),
    }
}

fn transpose(matrix: &Matrix) -> Matrix {
    let mut cells = Vec::with_capacity(matrix.cells.len());
    for col in 0..matrix.cols {
        for row in 0..matrix.rows {
            cells.push(matrix.at(row, col));
        }
    }
    let mut result = Matrix::new(matrix.cols, matrix.rows, cells);
    result.row_names = matrix.col_names.clone();
    result.col_names = matrix.row_names.clone();
    result
}

fn apply(op: char, left: f64, right: f64) -> f64 {
    match op {
        '+' => left + right,
        '-' => left - right,
        '*' => left * right,
        _ => left / right,
    }
}

fn combine(left: Operand, right: Operand, op: char) -> Result<Operand, StataError> {
    match (left, right) {
        (Operand::Scalar(a), Operand::Scalar(b)) => Ok(Operand::Scalar(apply(op, a, b))),
        (Operand::Matrix(m), Operand::Scalar(s)) if op != '+' && op != '-' => {
            Ok(Operand::Matrix(map_cells(m, |x| apply(op, x, s))))
        }
        (Operand::Scalar(s), Operand::Matrix(m)) if op == '*' => {
            Ok(Operand::Matrix(map_cells(m, |x| x * s)))
        }
        (Operand::Matrix(a), Operand::Matrix(b)) => match op {
            '+' | '-' => elementwise(a, b, op),
            '*' => multiply(&a, &b),
            _ => Err(conformability()),
        },
        _ => Err(conformability()),
    }
}

fn map_cells(mut matrix: Matrix, change: impl Fn(f64) -> f64) -> Matrix {
    matrix.cells = matrix.cells.iter().map(|&x| change(x)).collect();
    matrix
}

fn elementwise(mut a: Matrix, b: Matrix, op: char) -> Result<Operand, StataError> {
    if (a.rows, a.cols) != (b.rows, b.cols) {
        return Err(conformability());
    }
    a.cells = a
        .cells
        .iter()
        .zip(&b.cells)
        .map(|(&x, &y)| apply(op, x, y))
        .collect();
    Ok(Operand::Matrix(a))
}

fn multiply(a: &Matrix, b: &Matrix) -> Result<Operand, StataError> {
    if a.cols != b.rows {
        return Err(conformability());
    }
    let mut cells = Vec::with_capacity(a.rows * b.cols);
    for row in 0..a.rows {
        for col in 0..b.cols {
            cells.push((0..a.cols).map(|k| a.at(row, k) * b.at(k, col)).sum());
        }
    }
    let mut result = Matrix::new(a.rows, b.cols, cells);
    result.row_names = a.row_names.clone();
    result.col_names = b.col_names.clone();
    Ok(Operand::Matrix(result))
}

struct MatrixCommand;

impl StataCommand<DataState> for MatrixCommand {
    fn name(&self) -> &'static str {
        "matrix"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "[define] name = matexp | list name | drop names | rownames name = names | colnames name = names"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        reject_options(command, &[])?;
        let words: Vec<&str> = command.arguments.split_whitespace().collect();
        let exp = command.exp.as_deref();
        match (words.as_slice(), exp) {
            (["list", names @ ..], None) => list(state, names),
            (["drop", names @ ..], None) => drop_matrices(state, names),
            (["rownames", name], Some(names)) => set_names(state, name, names, true),
            (["colnames", name], Some(names)) => set_names(state, name, names, false),
            (["define", name], Some(text)) | ([name], Some(text)) => define(state, name, text),
            _ => Err(invalid_syntax()),
        }
    }
}

fn define(state: &mut DataState, name: &str, text: &str) -> Result<(), StataError> {
    if !valid_name(name) {
        return Err(StataError::new(198, format!("invalid name {name}")));
    }
    let matrix = parse_expression(text, &state.results)?;
    state.results.matrices.insert(name.to_string(), matrix);
    Ok(())
}

fn set_names(state: &mut DataState, name: &str, names: &str, rows: bool) -> Result<(), StataError> {
    let matrix = state
        .results
        .matrices
        .get_mut(name)
        .ok_or_else(|| not_found(name))?;
    let names: Vec<String> = names.split_whitespace().map(str::to_string).collect();
    let expected = if rows { matrix.rows } else { matrix.cols };
    if names.len() != expected {
        return Err(conformability());
    }
    if rows {
        matrix.row_names = names;
    } else {
        matrix.col_names = names;
    }
    Ok(())
}

fn drop_matrices(state: &mut DataState, names: &[&str]) -> Result<(), StataError> {
    if names == ["_all"] {
        state.results.matrices.clear();
        return Ok(());
    }
    for name in names {
        state
            .results
            .matrices
            .remove(*name)
            .ok_or_else(|| not_found(name))?;
    }
    Ok(())
}

fn stored_matrix<'a>(results: &'a Results, name: &str) -> Option<&'a Matrix> {
    let key = |prefix: &str| name.strip_prefix(prefix)?.strip_suffix(')');
    let find = |store: &'a crate::ReturnStore, key: &str| {
        store
            .matrices
            .iter()
            .find(|(candidate, _)| candidate == key)
            .map(|(_, matrix)| matrix)
    };
    match (key("e("), key("r(")) {
        (Some(key), _) => find(&results.e, key),
        (_, Some(key)) => find(&results.r, key),
        _ => results.matrices.get(name),
    }
}

fn list(state: &mut DataState, names: &[&str]) -> Result<(), StataError> {
    if names.len() != 1 {
        return Err(invalid_syntax());
    }
    let matrix = stored_matrix(&state.results, names[0]).ok_or_else(|| not_found(names[0]))?;
    let lines = list_lines(names[0], matrix);
    for line in lines {
        state.print(&line);
    }
    Ok(())
}

fn cell_text(value: f64, compact: bool) -> String {
    let number = opendo_data::NumericValue::from_f64(value);
    if compact {
        format_number(number, "%1.0f").trim().to_string()
    } else {
        format_number(number, "%10.0g").trim().to_string()
    }
}

fn split_factor_name(name: &str) -> (String, String) {
    let numbered = name
        .split_once('.')
        .filter(|(head, _)| !head.is_empty() && head.chars().all(|c| c.is_ascii_alphanumeric()));
    match numbered {
        Some((head, rest)) if head.starts_with(|c: char| c.is_ascii_digit()) => {
            (format!("{head}."), rest.to_string())
        }
        _ => (String::new(), name.to_string()),
    }
}

fn list_lines(name: &str, matrix: &Matrix) -> Vec<String> {
    let compact = matrix
        .cells
        .iter()
        .all(|value| value.is_finite() && value.fract() == 0.0 && value.abs() < 1e9);
    let label_width = matrix.row_names.iter().map(String::len).max().unwrap_or(0);
    let parts: Vec<(String, String)> = matrix
        .col_names
        .iter()
        .map(|name| split_factor_name(name))
        .collect();
    let split = parts.iter().any(|(top, _)| !top.is_empty());
    let name_width = |col: usize| {
        let (top, bottom) = &parts[col];
        if split {
            top.len().max(bottom.len())
        } else {
            matrix.col_names[col].len()
        }
    };
    let texts: Vec<Vec<String>> = (0..matrix.rows)
        .map(|row| {
            (0..matrix.cols)
                .map(|col| cell_text(matrix.at(row, col), compact))
                .collect()
        })
        .collect();
    let uniform = (0..matrix.cols)
        .map(name_width)
        .chain(texts.iter().flatten().map(String::len))
        .max()
        .unwrap_or(0);
    let widths: Vec<usize> = (0..matrix.cols)
        .map(|col| {
            if compact {
                texts
                    .iter()
                    .map(|row| row[col].len())
                    .chain([name_width(col)])
                    .max()
                    .unwrap_or(0)
                    + 2
            } else {
                uniform + 2
            }
        })
        .collect();
    let mut lines = vec![format!("{name}[{},{}]", matrix.rows, matrix.cols)];
    let head = |pick: fn(&(String, String)) -> &String| {
        let mut line = " ".repeat(label_width);
        for (col, width) in widths.iter().enumerate() {
            line.push_str(&format!("{:>width$}", pick(&parts[col])));
        }
        line
    };
    if split {
        lines.push(format!(" {}", head(|part| &part.0)));
        lines.push(head(|part| &part.1));
    } else {
        lines.push(head(|part| &part.1));
    }
    for row in 0..matrix.rows {
        let mut line = format!("{:>label_width$}", matrix.row_names[row]);
        for (col, width) in widths.iter().enumerate() {
            line.push_str(&format!("{:>width$}", texts[row][col]));
        }
        lines.push(line);
    }
    lines
}
