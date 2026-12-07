use opendo_data::{Dataset, NumericValue};
use opendo_eval::Column;
use opendo_lang::{Command, StataError};

use crate::display::format_number;
use crate::moments::Moments;
use crate::support::{check_options, column, find_option, option_text};
use crate::tabulate::{classify, distinct, position, Category, Classified};

const LABEL_WIDTH: usize = 11;
const CELL_WIDTH: usize = 12;

pub(crate) const OPTIONS: [(&str, usize); 7] = [
    ("summarize", 3),
    ("means", 4),
    ("standard", 4),
    ("freq", 4),
    ("obs", 3),
    ("missing", 1),
    ("nolabel", 3),
];

#[derive(Clone, Copy)]
enum Stat {
    Mean,
    Standard,
    Freq,
    Obs,
}

impl Stat {
    fn heading(self) -> &'static str {
        match self {
            Stat::Mean => "Mean",
            Stat::Standard => "Std. Dev.",
            Stat::Freq => "Freq.",
            Stat::Obs => "Obs",
        }
    }
}

fn wanted_stats(command: &Command) -> Vec<Stat> {
    let chosen: Vec<Stat> = [
        (Stat::Mean, "means", 4),
        (Stat::Standard, "standard", 4),
        (Stat::Freq, "freq", 4),
        (Stat::Obs, "obs", 3),
    ]
    .into_iter()
    .filter(|(_, full, min)| find_option(command, full, *min).is_some())
    .map(|(stat, _, _)| stat)
    .collect();
    if chosen.is_empty() {
        vec![Stat::Mean, Stat::Standard, Stat::Freq]
    } else {
        chosen
    }
}

fn number_text(value: Option<f64>) -> String {
    value.map_or_else(
        || ".".to_string(),
        |v| {
            format_number(NumericValue::from_f64(v), "%9.0g")
                .trim()
                .to_string()
        },
    )
}

fn stat_text(stat: Stat, rows: &[usize], values: &[Option<f64>]) -> String {
    let observed: Vec<f64> = rows.iter().filter_map(|&row| values[row]).collect();
    match stat {
        Stat::Freq => rows.len().to_string(),
        Stat::Obs => observed.len().to_string(),
        _ if observed.is_empty() => ".".to_string(),
        Stat::Mean => number_text(Some(Moments::new(observed).mean)),
        Stat::Standard => number_text(Moments::new(observed).std_dev()),
    }
}

fn summary_values(data: &Dataset, name: &str) -> Result<(Vec<Option<f64>>, String), StataError> {
    let Column::Numeric(values) = column(data, name)? else {
        return Err(StataError::new(109, "type mismatch"));
    };
    let heading = data
        .variable(name)
        .map(|variable| variable.label().to_string())
        .ok()
        .filter(|label| !label.is_empty())
        .unwrap_or_else(|| name.to_string());
    Ok((values.into_iter().map(|v| v.as_number()).collect(), heading))
}

fn indices(classified: &Classified) -> (Vec<Category>, Vec<Option<usize>>) {
    let categories = distinct(&classified.cells);
    let cells = classified
        .cells
        .iter()
        .map(|cell| cell.as_ref().map(|c| position(&categories, c)))
        .collect();
    (categories, cells)
}

fn rows_where(cells: &[Option<usize>], wanted: Option<usize>) -> Vec<usize> {
    cells
        .iter()
        .enumerate()
        .filter(|(_, cell)| cell.is_some() && (wanted.is_none() || **cell == wanted))
        .map(|(row, _)| row)
        .collect()
}

fn label_width(categories: &[Category], heading: &str) -> usize {
    categories
        .iter()
        .map(|c| c.label.len())
        .chain([heading.len(), LABEL_WIDTH])
        .max()
        .unwrap_or(LABEL_WIDTH)
}

fn oneway(
    first: &Classified,
    values: &[Option<f64>],
    heading: &str,
    stats: &[Stat],
) -> Vec<String> {
    let (categories, cells) = indices(first);
    let width = label_width(&categories, &first.heading);
    let span = CELL_WIDTH * stats.len();
    let rule = format!("{}+{}", "-".repeat(width + 1), "-".repeat(span + 1));
    let title = format!("Summary of {heading}");
    let mut lines = vec![
        format!("{:>width$} | {:^span$}", "", title),
        format!(
            "{:>width$} | {}",
            first.heading,
            stats
                .iter()
                .map(|s| format!("{:>CELL_WIDTH$}", s.heading()))
                .collect::<String>()
        ),
        rule.clone(),
    ];
    let row_line = |label: &str, rows: &[usize]| {
        let body: String = stats
            .iter()
            .map(|&s| format!("{:>CELL_WIDTH$}", stat_text(s, rows, values)))
            .collect();
        format!("{label:>width$} | {body}")
    };
    for (index, category) in categories.iter().enumerate() {
        lines.push(row_line(&category.label, &rows_where(&cells, Some(index))));
    }
    lines.push(rule);
    lines.push(row_line("Total", &rows_where(&cells, None)));
    lines
}

fn twoway(
    first: &Classified,
    second: &Classified,
    values: &[Option<f64>],
    heading: &str,
    stats: &[Stat],
) -> Vec<String> {
    let (row_categories, row_cells) = indices(first);
    let (column_categories, column_cells) = indices(second);
    let width = label_width(&row_categories, &first.heading);
    let cell_width = column_categories
        .iter()
        .map(|c| c.label.len() + 2)
        .max()
        .unwrap_or(0)
        .max(CELL_WIDTH - 1);
    let body = cell_width * column_categories.len();
    let rule = format!(
        "{}+{}+{}",
        "-".repeat(width + 1),
        "-".repeat(body + 1),
        "-".repeat(cell_width + 1)
    );
    let column_labels: String = column_categories
        .iter()
        .map(|c| format!("{:>cell_width$}", c.label))
        .collect();
    let mut lines = vec![
        format!("Means, Standard Deviations and Frequencies of {heading}"),
        String::new(),
        format!("{:>width$} | {:^body$} |", "", second.heading),
        format!(
            "{:>width$} | {column_labels} | {:>cell_width$}",
            first.heading, "Total"
        ),
        rule.clone(),
    ];
    let row_lines = |label: &str, row: Option<usize>| -> Vec<String> {
        let selection = |column: Option<usize>| {
            (0..values.len())
                .filter(|&i| {
                    row_cells[i].is_some()
                        && column_cells[i].is_some()
                        && (row.is_none() || row_cells[i] == row)
                        && (column.is_none() || column_cells[i] == column)
                })
                .collect::<Vec<usize>>()
        };
        let cells: Vec<Vec<usize>> = (0..column_categories.len())
            .map(|c| selection(Some(c)))
            .collect();
        let total = selection(None);
        stats
            .iter()
            .enumerate()
            .map(|(line, &stat)| {
                let text: String = cells
                    .iter()
                    .map(|rows| format!("{:>cell_width$}", stat_text(stat, rows, values)))
                    .collect();
                let name = if line == 0 { label } else { "" };
                format!(
                    "{name:>width$} | {text} | {:>cell_width$}",
                    stat_text(stat, &total, values)
                )
            })
            .collect()
    };
    for (index, category) in row_categories.iter().enumerate() {
        lines.extend(row_lines(&category.label, Some(index)));
    }
    lines.push(rule);
    lines.extend(row_lines("Total", None));
    lines
}

pub(crate) fn summarize_lines(
    command: &Command,
    data: &Dataset,
    names: &[String],
    selected: &[bool],
) -> Result<Vec<String>, StataError> {
    check_options(command, &OPTIONS)?;
    let var = option_text(command, "summarize", 3).unwrap_or_default();
    let (values, heading) = summary_values(data, &var)?;
    let keep_missing = find_option(command, "missing", 1).is_some();
    let use_labels = find_option(command, "nolabel", 3).is_none();
    let stats = wanted_stats(command);
    let first = classify(data, &names[0], selected, keep_missing, use_labels)?;
    Ok(match names.get(1) {
        Some(name) => {
            let second = classify(data, name, selected, keep_missing, use_labels)?;
            twoway(&first, &second, &values, &heading, &stats)
        }
        None => oneway(&first, &values, &heading, &stats),
    })
}
