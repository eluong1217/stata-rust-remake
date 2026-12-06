use opendo_data::{DataError, Dataset};
use opendo_eval::{evaluate, Column, EvalError};
use opendo_lang::{parse_expression, resolve_varlist, Command, StataError};

pub fn data_error(error: DataError) -> StataError {
    StataError::new(i32::from(error.return_code()), error.to_string())
}

pub fn eval_error(error: EvalError) -> StataError {
    StataError::new(i32::from(error.return_code()), error.to_string())
}

pub fn resolve_names(text: &str, data: &Dataset) -> Result<Vec<String>, StataError> {
    let names: Vec<&str> = data.variable_names().collect();
    resolve_varlist(text, &names)
        .map_err(|error| StataError::new(i32::from(error.return_code()), error.to_string()))
}

pub fn has_row_selection(command: &Command) -> bool {
    command.if_exp.is_some() || command.in_range.is_some()
}

pub fn selected_rows(command: &Command, data: &Dataset) -> Result<Vec<bool>, StataError> {
    let mut rows = vec![true; data.n_obs()];
    if let Some(range) = &command.in_range {
        let (first, last) = parse_range(range, data.n_obs())?;
        for (index, row) in rows.iter_mut().enumerate() {
            *row = (first..=last).contains(&(index + 1));
        }
    }
    if let Some(text) = &command.if_exp {
        let expr =
            parse_expression(text).map_err(|error| StataError::new(198, error.to_string()))?;
        match evaluate(&expr, data).map_err(eval_error)? {
            Column::Numeric(values) => {
                for (row, value) in rows.iter_mut().zip(values) {
                    *row = *row && value.as_number() != Some(0.0);
                }
            }
            Column::Text(_) => return Err(StataError::new(109, "type mismatch")),
        }
    }
    Ok(rows)
}

fn parse_range(text: &str, n_obs: usize) -> Result<(usize, usize), StataError> {
    let invalid = || StataError::new(198, "invalid 'in' range");
    let (first, last) = match text.split_once('/') {
        Some((first, last)) => (first.trim(), last.trim()),
        None => (text.trim(), text.trim()),
    };
    let first = observation(first, n_obs).ok_or_else(invalid)?;
    let last = observation(last, n_obs).ok_or_else(invalid)?;
    if first < 1 || last > n_obs || first > last {
        return Err(StataError::new(198, "observation numbers out of range"));
    }
    Ok((first, last))
}

fn observation(text: &str, n_obs: usize) -> Option<usize> {
    match text {
        "f" | "F" => Some(1),
        "l" | "L" => Some(n_obs),
        _ => {
            let number: i64 = text.parse().ok()?;
            let resolved = if number < 0 {
                n_obs as i64 + number + 1
            } else {
                number
            };
            usize::try_from(resolved).ok()
        }
    }
}
