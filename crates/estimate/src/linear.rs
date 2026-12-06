use opendo_lang::StataError;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Combo {
    pub coefs: Vec<f64>,
    pub constant: f64,
}

fn bad_expression() -> StataError {
    StataError::new(198, "invalid linear expression")
}

fn split_terms(text: &str) -> Vec<(f64, String)> {
    let mut terms = Vec::new();
    let mut sign = 1.0;
    let mut current = String::new();
    for ch in text.chars().chain(std::iter::once('+')) {
        if ch == '+' || ch == '-' {
            if current.trim().is_empty() {
                if ch == '-' {
                    sign = -sign;
                }
                continue;
            }
            terms.push((sign, current.trim().to_string()));
            current.clear();
            sign = if ch == '-' { -1.0 } else { 1.0 };
        } else {
            current.push(ch);
        }
    }
    terms
}

fn parse_term(text: &str, names: &[String]) -> Result<(f64, Option<usize>), StataError> {
    let position = |name: &str| names.iter().position(|n| n == name.trim());
    let number = |part: &str| part.trim().parse::<f64>().ok();
    if let Some((left, right)) = text.split_once('*') {
        return match (number(left), position(right), number(right), position(left)) {
            (Some(k), Some(i), _, _) | (_, _, Some(k), Some(i)) => Ok((k, Some(i))),
            _ => Err(bad_expression()),
        };
    }
    if let Some(i) = position(text) {
        return Ok((1.0, Some(i)));
    }
    number(text)
        .map(|k| (k, None))
        .ok_or_else(|| StataError::new(111, format!("{} not found", text.trim())))
}

fn parse_side(text: &str, names: &[String]) -> Result<Combo, StataError> {
    let mut combo = Combo {
        coefs: vec![0.0; names.len()],
        constant: 0.0,
    };
    for (sign, term) in split_terms(text) {
        match parse_term(&term, names)? {
            (k, Some(i)) => combo.coefs[i] += sign * k,
            (k, None) => combo.constant += sign * k,
        }
    }
    Ok(combo)
}

pub(crate) fn parse_equation(text: &str, names: &[String]) -> Result<Combo, StataError> {
    let (left, right) = text.split_once('=').unwrap_or((text, "0"));
    let left = parse_side(left, names)?;
    let right = parse_side(right, names)?;
    Ok(Combo {
        coefs: left
            .coefs
            .iter()
            .zip(&right.coefs)
            .map(|(a, b)| a - b)
            .collect(),
        constant: left.constant - right.constant,
    })
}

pub(crate) fn describe(combo: &Combo, names: &[String]) -> String {
    let mut text = String::new();
    for (name, &k) in names.iter().zip(&combo.coefs) {
        if k == 0.0 {
            continue;
        }
        let magnitude = k.abs();
        let body = if magnitude == 1.0 {
            name.clone()
        } else {
            format!("{magnitude}*{name}")
        };
        match (text.is_empty(), k < 0.0) {
            (true, true) => text = format!("- {body}"),
            (true, false) => text = body,
            (false, true) => text = format!("{text} - {body}"),
            (false, false) => text = format!("{text} + {body}"),
        }
    }
    text
}

pub(crate) fn quadratic(rows: &[Vec<f64>], v: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let multiply = |row: &Vec<f64>| -> Vec<f64> {
        (0..v.len())
            .map(|j| row.iter().zip(v).map(|(r, vi)| r * vi[j]).sum())
            .collect()
    };
    let rv: Vec<Vec<f64>> = rows.iter().map(multiply).collect();
    rv.iter()
        .map(|a| {
            rows.iter()
                .map(|b| a.iter().zip(b).map(|(x, y)| x * y).sum())
                .collect()
        })
        .collect()
}

pub(crate) fn solve(matrix: &[Vec<f64>], rhs: &[f64]) -> Option<Vec<f64>> {
    let n = rhs.len();
    let mut a: Vec<Vec<f64>> = matrix
        .iter()
        .zip(rhs)
        .map(|(row, &r)| row.iter().copied().chain([r]).collect())
        .collect();
    let scale = a
        .iter()
        .flat_map(|row| row[..n].iter())
        .fold(0.0f64, |m, x| m.max(x.abs()));
    for col in 0..n {
        let pivot = (col..n).max_by(|&i, &j| a[i][col].abs().total_cmp(&a[j][col].abs()))?;
        if a[pivot][col].abs() <= scale * 1e-12 {
            return None;
        }
        a.swap(col, pivot);
        for row in 0..n {
            if row != col {
                let factor = a[row][col] / a[col][col];
                for k in col..=n {
                    a[row][k] -= factor * a[col][k];
                }
            }
        }
    }
    Some((0..n).map(|i| a[i][n] / a[i][i]).collect())
}
