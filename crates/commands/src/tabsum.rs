use opendo_data::{Dataset, NumericValue};
use opendo_eval::Column;
use opendo_lang::{Command, StataError};

use crate::display::format_number;
use crate::moments::Moments;
use crate::support::{check_options, column, find_option, option_text};
use crate::tabulate::{classify, distinct, position, Category, Classified};

const ONEWAY_LABEL_WIDTH: usize = 11;
const ONEWAY_CELL_WIDTH: usize = 11;
const TWOWAY_LABEL_WIDTH: usize = 10;
const TWOWAY_CELL_WIDTH: usize = 10;
const TWOWAY_TITLE_AREA: usize = 75;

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
            format_number(NumericValue::from_f64(v), "%10.0g")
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
        Stat::Standard if observed.len() == 1 => "0".to_string(),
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

fn label_width(categories: &[Category], heading: &str, minimum: usize) -> usize {
    categories
        .iter()
        .map(|c| c.label.len())
        .chain([heading.len(), minimum])
        .max()
        .unwrap_or(minimum)
}

fn centered(prefix: &str, text: &str, area: usize) -> String {
    format!("{prefix}{text:^area$}").trim_end().to_string()
}

fn oneway(
    first: &Classified,
    values: &[Option<f64>],
    heading: &str,
    stats: &[Stat],
) -> Vec<String> {
    let (categories, cells) = indices(first);
    let width = label_width(&categories, &first.heading, ONEWAY_LABEL_WIDTH);
    let span = (ONEWAY_CELL_WIDTH + 1) * stats.len();
    let rule = format!("{}+{}", "-".repeat(width + 1), "-".repeat(span));
    let blank = format!("{:width$} |", "");
    let title = format!("Summary of {heading}");
    let mut lines = if title.len() + 2 > span + 1 {
        vec![
            centered(&blank, "Summary of", span + 1),
            centered(&blank, heading, span + 1),
        ]
    } else {
        vec![centered(&blank, &title, span + 1)]
    };
    let row_line = |label: &str, texts: Vec<String>| {
        let body: String = texts
            .iter()
            .map(|text| format!(" {text:>ONEWAY_CELL_WIDTH$}"))
            .collect();
        format!("{label:>width$} |{body}")
    };
    lines.push(row_line(
        &first.heading,
        stats.iter().map(|s| s.heading().to_string()).collect(),
    ));
    lines.push(rule.clone());
    let stat_line = |label: &str, rows: &[usize]| {
        row_line(
            label,
            stats.iter().map(|&s| stat_text(s, rows, values)).collect(),
        )
    };
    for (index, category) in categories.iter().enumerate() {
        lines.push(stat_line(&category.label, &rows_where(&cells, Some(index))));
    }
    lines.push(rule);
    lines.push(stat_line("Total", &rows_where(&cells, None)));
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
    let width = label_width(&row_categories, &first.heading, TWOWAY_LABEL_WIDTH);
    let cell_width = column_categories
        .iter()
        .map(|c| c.label.len())
        .chain([TWOWAY_CELL_WIDTH])
        .max()
        .unwrap_or(TWOWAY_CELL_WIDTH);
    let body = (cell_width + 1) * column_categories.len();
    let rule = format!(
        "{}+{}+{}",
        "-".repeat(width + 1),
        "-".repeat(body),
        "-".repeat(cell_width)
    );
    let line = |label: &str, texts: &[String], total: &str| {
        let cells: Vec<String> = texts
            .iter()
            .map(|text| format!("{text:>cell_width$}"))
            .collect();
        format!("{label:>width$} |{} |{total:>cell_width$}", cells.join(" "))
    };
    let title = format!("Means, Standard Deviations and Frequencies of {heading}");
    let column_labels: Vec<String> = column_categories.iter().map(|c| c.label.clone()).collect();
    let mut lines = vec![
        centered("", &title, TWOWAY_TITLE_AREA),
        String::new(),
        centered(&format!("{:width$} |", ""), &second.heading, body - 1),
        line(&first.heading, &column_labels, "Total"),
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
            .map(|(index, &stat)| {
                let texts: Vec<String> = cells
                    .iter()
                    .map(|rows| stat_text(stat, rows, values))
                    .collect();
                let name = if index == 0 { label } else { "" };
                line(name, &texts, &stat_text(stat, &total, values))
            })
            .collect()
    };
    for (index, category) in row_categories.iter().enumerate() {
        lines.extend(row_lines(&category.label, Some(index)));
        lines.push(rule.clone());
    }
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
    let selected: Vec<bool> = selected
        .iter()
        .zip(&values)
        .map(|(&keep, value)| keep && value.is_some())
        .collect();
    let selected = selected.as_slice();
    let first = classify(data, &names[0], selected, keep_missing, use_labels)?;
    Ok(match names.get(1) {
        Some(name) => {
            let second = classify(data, name, selected, keep_missing, use_labels)?;
            twoway(&first, &second, &values, &heading, &stats)
        }
        None => oneway(&first, &values, &heading, &stats),
    })
}
