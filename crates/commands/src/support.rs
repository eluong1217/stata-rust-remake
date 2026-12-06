use opendo_data::{sort_order, Dataset, StorageType};
use opendo_eval::{evaluate, Column};
use opendo_lang::{Command, CommandOption, Expr, StataError};

use crate::select::{data_error, eval_error};

pub(crate) fn column(data: &Dataset, name: &str) -> Result<Column, StataError> {
    evaluate(&Expr::Variable(name.to_string()), data).map_err(eval_error)
}

pub(crate) fn add_column(
    data: &mut Dataset,
    name: &str,
    storage: StorageType,
    column: Column,
) -> Result<(), StataError> {
    let array = column.into_array(storage).map_err(eval_error)?;
    data.add_variable(name, storage, array).map_err(data_error)
}

pub(crate) fn take(column: &Column, rows: &[usize]) -> Column {
    match column {
        Column::Numeric(values) => Column::Numeric(rows.iter().map(|&row| values[row]).collect()),
        Column::Text(values) => Column::Text(rows.iter().map(|&row| values[row].clone()).collect()),
    }
}

pub(crate) fn is_missing_at(column: &Column, row: usize) -> bool {
    match column {
        Column::Numeric(values) => values[row].is_missing(),
        Column::Text(values) => values[row].is_empty(),
    }
}

fn same_at(column: &Column, left: usize, right: usize) -> bool {
    match column {
        Column::Numeric(values) => values[left] == values[right],
        Column::Text(values) => values[left] == values[right],
    }
}

pub(crate) fn group_rows(
    data: &Dataset,
    keys: &[String],
    selected: &[bool],
) -> Result<Vec<Vec<usize>>, StataError> {
    let order: Vec<usize> = if keys.is_empty() {
        (0..data.n_obs()).collect()
    } else {
        let names: Vec<&str> = keys.iter().map(String::as_str).collect();
        sort_order(data, &names).map_err(data_error)?
    };
    let columns = keys
        .iter()
        .map(|key| column(data, key))
        .collect::<Result<Vec<_>, _>>()?;
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for row in order.into_iter().filter(|&row| selected[row]) {
        match groups.last_mut() {
            Some(group) if columns.iter().all(|c| same_at(c, group[0], row)) => group.push(row),
            _ => groups.push(vec![row]),
        }
    }
    Ok(groups)
}

pub(crate) fn find_option<'a>(
    command: &'a Command,
    full: &str,
    min: usize,
) -> Option<&'a CommandOption> {
    command
        .options
        .iter()
        .find(|option| option.name.len() >= min && full.starts_with(option.name.as_str()))
}

pub(crate) fn option_text(command: &Command, full: &str, min: usize) -> Option<String> {
    find_option(command, full, min).map(|option| {
        option
            .argument
            .as_deref()
            .unwrap_or("")
            .trim()
            .trim_matches('"')
            .to_string()
    })
}

pub(crate) fn check_options(
    command: &Command,
    allowed: &[(&str, usize)],
) -> Result<(), StataError> {
    for option in &command.options {
        let known = allowed
            .iter()
            .any(|(full, min)| option.name.len() >= *min && full.starts_with(option.name.as_str()));
        if !known {
            return Err(StataError::new(
                198,
                format!("option {} not allowed", option.name),
            ));
        }
    }
    Ok(())
}

pub(crate) fn required_option(
    command: &Command,
    full: &str,
    min: usize,
) -> Result<String, StataError> {
    option_text(command, full, min)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| StataError::new(198, format!("option {full}() required")))
}

pub(crate) fn no_observations() -> StataError {
    StataError::new(2000, "no observations")
}

pub(crate) fn already_defined(name: &str) -> StataError {
    StataError::new(110, format!("variable {name} already defined"))
}
