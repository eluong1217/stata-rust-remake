use std::cmp::Ordering;

use opendo_data::{Dataset, NumericValue};
use opendo_eval::{evaluate, Column};
use opendo_lang::{parse_expression, Command, Context, StataError};

use crate::display::format_number;
use crate::select::{data_error, eval_error, reject_options, resolve_names, selected_rows};
use crate::state::DataState;
use crate::StataCommand;

const ONEWAY_LABEL_WIDTH: usize = 11;
const TWOWAY_LABEL_WIDTH: usize = 10;
const CELL_WIDTH: usize = 10;

#[derive(Clone, PartialEq)]
pub(crate) struct Category {
    order: f64,
    pub(crate) text: String,
    pub(crate) label: String,
}

impl Category {
    fn compare(&self, other: &Category) -> Ordering {
        self.order
            .total_cmp(&other.order)
            .then_with(|| self.text.cmp(&other.text))
    }
}

fn numeric_category(value: NumericValue, label: Option<&str>) -> Category {
    let shown = format_number(value, "%9.0g").trim().to_string();
    let (order, text) = match value.as_number() {
        Some(number) => (number, String::new()),
        None => {
            let index = value.missing_code().map_or(0, |code| code.index());
            (f64::INFINITY, format!("{index:03}"))
        }
    };
    Category {
        order,
        text,
        label: label.map_or(shown, str::to_string),
    }
}

pub(crate) struct Classified {
    pub(crate) heading: String,
    pub(crate) cells: Vec<Option<Category>>,
}

pub(crate) fn classify(
    data: &Dataset,
    name: &str,
    selected: &[bool],
    keep_missing: bool,
    use_labels: bool,
) -> Result<Classified, StataError> {
    let variable = data.variable(name).map_err(data_error)?;
    let heading = if variable.label().is_empty() {
        name.to_string()
    } else {
        variable.label().to_string()
    };
    let table = variable
        .value_label()
        .filter(|_| use_labels)
        .and_then(|label| data.value_labels().get(label));
    let expr = parse_expression(name).map_err(|error| StataError::new(198, error.to_string()))?;
    let cells = match evaluate(&expr, data).map_err(eval_error)? {
        Column::Numeric(values) => values
            .into_iter()
            .zip(selected)
            .map(|(value, &keep)| {
                if !keep || (value.is_missing() && !keep_missing) {
                    return None;
                }
                let label = value
                    .as_number()
                    .filter(|number| number.fract() == 0.0)
                    .and_then(|number| table?.get(&(number as i32)))
                    .map(String::as_str);
                Some(numeric_category(value, label))
            })
            .collect(),
        Column::Text(values) => values
            .into_iter()
            .zip(selected)
            .map(|(value, &keep)| {
                (keep && (keep_missing || !value.is_empty())).then(|| Category {
                    order: 0.0,
                    label: value.clone(),
                    text: value,
                })
            })
            .collect(),
    };
    Ok(Classified { heading, cells })
}

pub(crate) fn distinct(cells: &[Option<Category>]) -> Vec<Category> {
    let mut found: Vec<Category> = cells.iter().flatten().cloned().collect();
    found.sort_by(Category::compare);
    found.dedup_by(|a, b| a.compare(b) == Ordering::Equal);
    found
}

pub(crate) fn position(categories: &[Category], cell: &Category) -> usize {
    categories
        .iter()
        .position(|candidate| candidate.compare(cell) == Ordering::Equal)
        .unwrap_or(0)
}

fn percent(part: usize, total: usize) -> String {
    format!("{:.2}", 100.0 * part as f64 / total as f64)
}

fn label_width(labels: impl Iterator<Item = usize>, heading: usize, minimum: usize) -> usize {
    labels.chain([heading, minimum]).max().unwrap_or(minimum)
}

fn oneway_lines(cells: &Classified) -> Vec<String> {
    let categories = distinct(&cells.cells);
    let mut counts = vec![0usize; categories.len()];
    for cell in cells.cells.iter().flatten() {
        counts[position(&categories, cell)] += 1;
    }
    let total: usize = counts.iter().sum();
    let width = label_width(
        categories.iter().map(|c| c.label.len()),
        cells.heading.len(),
        ONEWAY_LABEL_WIDTH,
    );
    let rule = format!("{}+{}", "-".repeat(width + 1), "-".repeat(35));
    let mut lines = vec![
        String::new(),
        format!(
            "{:>width$} |{:>11}{:>12}{:>12}",
            cells.heading, "Freq.", "Percent", "Cum."
        ),
        rule.clone(),
    ];
    let mut cumulative = 0;
    for (category, count) in categories.iter().zip(&counts) {
        cumulative += count;
        lines.push(format!(
            "{:>width$} |{:>11}{:>12}{:>12}",
            category.label,
            count,
            percent(*count, total),
            percent(cumulative, total)
        ));
    }
    lines.push(rule);
    lines.push(format!(
        "{:>width$} |{:>11}{:>12}",
        "Total", total, "100.00"
    ));
    lines
}

fn twoway_lines(rows: &Classified, columns: &Classified) -> Vec<String> {
    let row_categories = distinct(&rows.cells);
    let column_categories = distinct(&columns.cells);
    let mut counts = vec![vec![0usize; column_categories.len()]; row_categories.len()];
    for (row, column) in rows.cells.iter().zip(&columns.cells) {
        if let (Some(row), Some(column)) = (row, column) {
            counts[position(&row_categories, row)][position(&column_categories, column)] += 1;
        }
    }
    let width = label_width(
        row_categories.iter().map(|c| c.label.len()),
        rows.heading.len(),
        TWOWAY_LABEL_WIDTH,
    );
    let cell_area = (CELL_WIDTH + 1) * column_categories.len();
    let rule = format!(
        "{}+{}+{}",
        "-".repeat(width + 1),
        "-".repeat(cell_area),
        "-".repeat(CELL_WIDTH)
    );
    let line = |label: &str, cells: Vec<String>, total: String| {
        let body = cells
            .iter()
            .map(|c| format!("{c:>CELL_WIDTH$}"))
            .collect::<Vec<_>>()
            .join(" ");
        format!("{label:>width$} |{body} |{total:>CELL_WIDTH$} ")
    };
    let heading_line = format!(
        "{:>width$} | {:^cell_area$}",
        "",
        columns.heading,
        cell_area = cell_area
    );
    let mut lines = vec![
        String::new(),
        heading_line.trim_end().to_string(),
        line(
            &rows.heading,
            column_categories.iter().map(|c| c.label.clone()).collect(),
            "Total".to_string(),
        ),
        rule.clone(),
    ];
    for (category, row) in row_categories.iter().zip(&counts) {
        lines.push(line(
            &category.label,
            row.iter().map(usize::to_string).collect(),
            row.iter().sum::<usize>().to_string(),
        ));
    }
    lines.push(rule);
    let column_totals: Vec<usize> = (0..column_categories.len())
        .map(|c| counts.iter().map(|row| row[c]).sum())
        .collect();
    lines.push(line(
        "Total",
        column_totals.iter().map(usize::to_string).collect(),
        column_totals.iter().sum::<usize>().to_string(),
    ));
    lines
}

pub struct Tabulate;

impl StataCommand<DataState> for Tabulate {
    fn name(&self) -> &'static str {
        "tabulate"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "varname [varname] [if] [in] [, missing nolabel]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        reject_options(command, &["missing", "nolabel"])?;
        if command.arguments.trim().is_empty() {
            return Err(StataError::new(100, "varlist required"));
        }
        let names = resolve_names(&command.arguments, &state.data)?;
        if names.len() > 2 {
            return Err(StataError::new(103, "too many variables specified"));
        }
        let selected = selected_rows(command, &state.data)?;
        let has = |name: &str| command.options.iter().any(|option| option.name == name);
        let classify_one = |name: &str| {
            classify(
                &state.data,
                name,
                &selected,
                has("missing"),
                !has("nolabel"),
            )
        };
        let first = classify_one(&names[0])?;
        let second = names.get(1).map(|name| classify_one(name)).transpose()?;
        let empty = first.cells.iter().enumerate().all(|(row, cell)| {
            cell.is_none() || second.as_ref().is_some_and(|s| s.cells[row].is_none())
        });
        if empty {
            return Err(StataError::new(2000, "no observations"));
        }
        let lines = match &second {
            Some(second) => twoway_lines(&first, second),
            None => oneway_lines(&first),
        };
        for line in lines {
            state.print(&line);
        }
        Ok(())
    }
}
