use opendo_data::{Dataset, StorageType};
use opendo_eval::{evaluate, Column};
use opendo_lang::{parse_expression, Command, Context, StataError};

use crate::display::{format_number, format_text};
use crate::select::{
    data_error, eval_error, has_arguments, invalid_syntax, reject_options, resolve_names,
    selected_rows,
};
use crate::state::DataState;
use crate::{Registry, StataCommand};

const LINE_WIDTH: usize = 115;
const SECOND_COLUMN: usize = 46;
const OBS_SEPARATOR: usize = 5;

pub fn register_describe(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Describe));
    registry.register(Box::new(List));
}

fn names_for(command: &Command, data: &Dataset) -> Result<Vec<String>, StataError> {
    if has_arguments(command) {
        resolve_names(&command.arguments, data)
    } else {
        Ok(data.variable_names().map(str::to_string).collect())
    }
}

fn has_option(command: &Command, name: &str) -> bool {
    command.options.iter().any(|option| option.name == name)
}

fn bytes_per_observation(data: &Dataset) -> usize {
    data.variables()
        .iter()
        .map(|variable| match variable.storage_type() {
            StorageType::Byte => 1,
            StorageType::Int => 2,
            StorageType::Long | StorageType::Float => 4,
            StorageType::Double | StorageType::StrL => 8,
            StorageType::Str(width) => usize::from(width),
        })
        .sum()
}

fn two_columns(left: String, right: &str) -> String {
    format!("{left:<SECOND_COLUMN$}{right}")
}

fn print_header(state: &mut DataState) {
    let data = &state.data;
    let title = match &state.source {
        Some(name) => format!("Contains data from {name}"),
        None => "Contains data".to_string(),
    };
    let size = data.n_obs() * bytes_per_observation(data);
    let lines = [
        String::new(),
        title,
        two_columns(format!("  obs:{:>14}", data.n_obs()), data.label()),
        two_columns(
            format!(" vars:{:>14}", data.n_vars()),
            state.timestamp.trim(),
        ),
        two_columns(format!(" size:{size:>14}"), ""),
    ];
    for line in lines {
        state.print(&line);
    }
}

fn print_table(state: &mut DataState, names: &[String]) -> Result<(), StataError> {
    let rule = "-".repeat(LINE_WIDTH);
    let mut lines = vec![
        rule.clone(),
        "              storage   display    value".to_string(),
        "variable name   type    format     label      variable label".to_string(),
        rule.clone(),
    ];
    for name in names {
        let variable = state.data.variable(name).map_err(data_error)?;
        lines.push(format!(
            "{:<16}{:<8}{:<11}{:<11}{}",
            variable.name(),
            variable.storage_type().to_string(),
            variable.format(),
            variable.value_label().unwrap_or(""),
            variable.label()
        ));
    }
    lines.push(rule);
    for line in lines {
        state.print(&line);
    }
    Ok(())
}

fn print_footer(state: &mut DataState) {
    state.print(&format!("Sorted by:  {}", state.data.sorted_by().join(" ")));
    if state.changed {
        state.print("     Note:  dataset has changed since last saved");
    }
}

struct Describe;

impl StataCommand<DataState> for Describe {
    fn name(&self) -> &'static str {
        "describe"
    }
    fn min_abbrev(&self) -> usize {
        1
    }
    fn syntax(&self) -> &'static str {
        "[varlist] [, short]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        reject_options(command, &["short"])?;
        if command.if_exp.is_some() || command.in_range.is_some() {
            return Err(invalid_syntax());
        }
        let names = names_for(command, &state.data)?;
        print_header(state);
        if !has_option(command, "short") {
            print_table(state, &names)?;
        }
        print_footer(state);
        Ok(())
    }
}

struct Field {
    heading: String,
    left: bool,
    cells: Vec<String>,
}

impl Field {
    fn width(&self) -> usize {
        self.cells
            .iter()
            .map(String::len)
            .chain([self.heading.len()])
            .max()
            .unwrap_or(0)
    }

    fn render(&self, text: &str, width: usize) -> String {
        if self.left {
            format!("{text:<width$}")
        } else {
            format!("{text:>width$}")
        }
    }
}

fn field(data: &Dataset, name: &str, rows: &[usize]) -> Result<Field, StataError> {
    let variable = data.variable(name).map_err(data_error)?;
    let expr = parse_expression(name).map_err(|error| StataError::new(198, error.to_string()))?;
    let column = evaluate(&expr, data).map_err(eval_error)?;
    let format = variable.format();
    let left = format.starts_with("%-");
    let cells = match column {
        Column::Numeric(values) => rows
            .iter()
            .map(|&row| format_number(values[row], format).trim().to_string())
            .collect(),
        Column::Text(values) => rows
            .iter()
            .map(|&row| format_text(&values[row], format).trim().to_string())
            .collect(),
    };
    Ok(Field {
        heading: name.to_string(),
        left,
        cells,
    })
}

fn print_list(
    state: &mut DataState,
    fields: &[Field],
    rows: &[usize],
    show_obs: bool,
) -> Result<(), StataError> {
    let widths: Vec<usize> = fields.iter().map(Field::width).collect();
    let line = |texts: Vec<String>, prefix: &str| {
        let cells: Vec<String> = fields
            .iter()
            .zip(&widths)
            .zip(texts)
            .map(|((field, &width), text)| field.render(&text, width))
            .collect();
        format!("{prefix}| {} |", cells.join("   "))
    };
    let obs_width = if show_obs {
        (rows.last().map_or(1, |row| (row + 1).to_string().len()) + 1).max(4)
    } else {
        0
    };
    let margin = " ".repeat(if show_obs { obs_width + 1 } else { 2 });
    let inner = widths.iter().sum::<usize>() + 3 * widths.len().saturating_sub(1) + 2;
    let border = format!("{margin}+{}+", "-".repeat(inner));
    let divider = format!("{margin}|{}|", "-".repeat(inner));
    state.print(&border);
    state.print(&line(
        fields.iter().map(|field| field.heading.clone()).collect(),
        &margin,
    ));
    state.print(&divider);
    for (position, &row) in rows.iter().enumerate() {
        let prefix = if show_obs {
            format!("{:>obs_width$} ", format!("{}.", row + 1))
        } else {
            margin.clone()
        };
        let texts = fields.iter().map(|field| field.cells[position].clone());
        state.print(&line(texts.collect(), &prefix));
        if (position + 1) % OBS_SEPARATOR == 0 && position + 1 < rows.len() {
            state.print(&divider);
        }
    }
    state.print(&border);
    Ok(())
}

struct List;

impl StataCommand<DataState> for List {
    fn name(&self) -> &'static str {
        "list"
    }
    fn min_abbrev(&self) -> usize {
        1
    }
    fn syntax(&self) -> &'static str {
        "[varlist] [if] [in] [, noobs]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        reject_options(command, &["noobs"])?;
        let names = names_for(command, &state.data)?;
        let selected = selected_rows(command, &state.data)?;
        let rows: Vec<usize> = (0..selected.len()).filter(|&row| selected[row]).collect();
        if rows.is_empty() || names.is_empty() {
            return Ok(());
        }
        let fields = names
            .iter()
            .map(|name| field(&state.data, name, &rows))
            .collect::<Result<Vec<_>, _>>()?;
        print_list(state, &fields, &rows, !has_option(command, "noobs"))
    }
}
