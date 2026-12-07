use opendo_lang::{Command, Context, StataError};

use crate::moments::{observed, stat_text, Moments};
use crate::select::{option, reject_options, resolve_names, selected_rows};
use crate::state::DataState;
use crate::summarize::{column_values, names_or_all};
use crate::tabulate::{classify, distinct, position, Classified};
use crate::StataCommand;

const CELL_WIDTH: usize = 10;
const VARIABLE_ROW_WIDTH: usize = 12;
const STAT_ROW_WIDTH: usize = 8;
const STAT_KEYS: [&str; 7] = ["statistics", "statistic", "stats", "stat", "sta", "st", "s"];
const COLUMN_KEYS: [&str; 5] = ["columns", "column", "col", "co", "c"];

pub(crate) fn requested_statistics(command: &Command) -> Result<Vec<String>, StataError> {
    let stats: Vec<String> = STAT_KEYS
        .iter()
        .find_map(|key| option(command, key))
        .and_then(|argument| argument.as_deref())
        .map_or_else(
            || vec!["mean".to_string()],
            |text| text.split_whitespace().map(str::to_lowercase).collect(),
        );
    match stats.iter().find(|name| !is_known(name)) {
        Some(bad) => Err(StataError::new(198, format!("unknown statistic: {bad}"))),
        None => Ok(stats),
    }
}

fn statistics_in_columns(command: &Command) -> Result<Option<bool>, StataError> {
    let Some(text) = COLUMN_KEYS
        .iter()
        .find_map(|key| option(command, key))
        .and_then(|argument| argument.as_deref())
    else {
        return Ok(None);
    };
    match text.trim() {
        "s" | "st" | "sta" | "stat" | "stati" | "statis" | "statist" | "statisti" | "statistic"
        | "statistics" => Ok(Some(true)),
        "v" | "va" | "var" | "vari" | "varia" | "variab" | "variabl" | "variable" | "variables" => {
            Ok(Some(false))
        }
        _ => Err(StataError::new(198, "option columns() invalid")),
    }
}

pub(crate) fn statistic(moments: Option<&Moments>, name: &str) -> Option<f64> {
    let moments = moments?;
    let percent = |text: &str| {
        text.parse::<f64>()
            .ok()
            .filter(|p| (1.0..=99.0).contains(p))
    };
    match name {
        "mean" => Some(moments.mean),
        "sd" => moments.std_dev(),
        "var" | "variance" => moments.variance,
        "min" => Some(moments.minimum()),
        "max" => Some(moments.maximum()),
        "n" | "count" => Some(moments.count() as f64),
        "sum" => Some(moments.sum),
        "range" => Some(moments.maximum() - moments.minimum()),
        "iqr" => Some(moments.percentile(75.0) - moments.percentile(25.0)),
        "median" => Some(moments.percentile(50.0)),
        "skewness" => moments.skewness,
        "kurtosis" => moments.kurtosis,
        "cv" => moments.std_dev().map(|sd| sd / moments.mean),
        "semean" => moments
            .std_dev()
            .map(|sd| sd / (moments.count() as f64).sqrt()),
        other => other
            .strip_prefix('p')
            .and_then(percent)
            .map(|p| moments.percentile(p)),
    }
}

fn is_known(name: &str) -> bool {
    let probe = Moments::new(vec![1.0, 2.0]);
    statistic(Some(&probe), name).is_some()
}

fn heading(name: &str) -> String {
    match name {
        "n" | "count" => "N".to_string(),
        "var" | "variance" => "variance".to_string(),
        "median" => "p50".to_string(),
        "semean" => "se(mean)".to_string(),
        other => other.to_string(),
    }
}

struct Row {
    label: String,
    cells: Vec<String>,
}

fn render(corner: &str, columns: &[String], blocks: &[Vec<Row>], width: usize) -> Vec<String> {
    let rule = |join: char| {
        format!(
            "{}{join}{}",
            "-".repeat(width + 1),
            "-".repeat(CELL_WIDTH * columns.len())
        )
    };
    let line = |label: &str, cells: &[String]| {
        let body: String = cells.iter().map(|c| format!("{c:>CELL_WIDTH$}")).collect();
        format!("{label:>width$} |{body}")
    };
    let mut lines = vec![line(corner, columns), rule('+')];
    for (index, block) in blocks.iter().enumerate() {
        if index > 0 {
            lines.push(rule('+'));
        }
        for row in block {
            lines.push(line(&row.label, &row.cells));
        }
    }
    lines.push(rule('-'));
    lines
}

pub struct Tabstat;

impl StataCommand<DataState> for Tabstat {
    fn name(&self) -> &'static str {
        "tabstat"
    }
    fn min_abbrev(&self) -> usize {
        4
    }
    fn syntax(&self) -> &'static str {
        "varlist [if] [in] [, statistics(statname ...) by(varname) nototal]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        let allowed = [
            "statistics",
            "statistic",
            "stats",
            "stat",
            "sta",
            "st",
            "s",
            "by",
            "nototal",
            "columns",
            "column",
            "col",
            "co",
            "c",
        ];
        reject_options(command, &allowed)?;
        if command.arguments.trim().is_empty() {
            return Err(StataError::new(100, "varlist required"));
        }
        let names = names_or_all(command, &state.data)?;
        let stats = requested_statistics(command)?;
        let statistics_across = statistics_in_columns(command)?.unwrap_or(stats.len() == 1);
        let selected = selected_rows(command, &state.data)?;
        let mut values = Vec::new();
        for name in &names {
            match column_values(&state.data, name, &selected)? {
                Some(column) => values.push((name.clone(), column)),
                None => return Err(StataError::new(109, "type mismatch")),
            }
        }
        let by = option(command, "by")
            .and_then(|argument| argument.as_deref())
            .map(|text| resolve_names(text.trim(), &state.data))
            .transpose()?
            .and_then(|names| names.into_iter().next());
        let group = by
            .as_ref()
            .map(|name| classify(&state.data, name, &selected, false, true))
            .transpose()?;
        let groups = membership(group.as_ref(), &selected);
        let variable_names: Vec<String> = values.iter().map(|(name, _)| name.clone()).collect();
        let headings: Vec<String> = stats.iter().map(|s| heading(s)).collect();
        let cells_for = |mask: &[bool]| -> Vec<Vec<String>> {
            values
                .iter()
                .map(|(_, column)| {
                    let chosen = observed(
                        column
                            .iter()
                            .zip(mask)
                            .filter_map(|(value, &keep)| keep.then_some(*value)),
                    );
                    let moments = (!chosen.is_empty()).then(|| Moments::new(chosen));
                    stats
                        .iter()
                        .map(|name| stat_text(statistic(moments.as_ref(), name)))
                        .collect()
                })
                .collect()
        };
        let mut lines = vec![String::new()];
        let rendered = match (&group, &by) {
            (Some(_), Some(by)) if values.len() == 1 => {
                lines.push(format!("Summary for variables: {}", variable_names[0]));
                lines.push(format!(
                    "     by categories of: {by}{}",
                    label_suffix(state, by)
                ));
                lines.push(String::new());
                let rows: Vec<Row> = groups
                    .iter()
                    .map(|(label, mask)| Row {
                        label: label.clone(),
                        cells: cells_for(mask).remove(0),
                    })
                    .collect();
                let width = groups
                    .iter()
                    .map(|(label, _)| label.len())
                    .chain([by.len()])
                    .max()
                    .unwrap_or(1)
                    + 1;
                let mut blocks = vec![rows];
                let total = blocks[0].pop();
                blocks.extend(total.map(|row| vec![row]));
                render(by, &headings, &blocks, width)
            }
            (Some(_), Some(by)) => {
                lines.push(format!("Summary statistics: {}", headings.join(", ")));
                lines.push(format!(
                    "  by categories of: {by}{}",
                    label_suffix(state, by)
                ));
                lines.push(String::new());
                let blocks: Vec<Vec<Row>> = groups
                    .iter()
                    .map(|(label, mask)| stat_rows(label, &cells_for(mask), &headings, true))
                    .collect();
                let width = groups
                    .iter()
                    .map(|(label, _)| label.len())
                    .chain([STAT_ROW_WIDTH])
                    .max()
                    .unwrap_or(STAT_ROW_WIDTH);
                render(by, &variable_names, &blocks, width)
            }
            _ if statistics_across => {
                let per_variable = cells_for(&groups[0].1);
                let rows = variable_names
                    .iter()
                    .zip(per_variable)
                    .map(|(name, cells)| Row {
                        label: name.clone(),
                        cells,
                    })
                    .collect();
                render("variable", &headings, &[rows], VARIABLE_ROW_WIDTH)
            }
            _ => {
                let rows = stat_rows("", &cells_for(&groups[0].1), &headings, false);
                let width = headings
                    .iter()
                    .map(String::len)
                    .chain([STAT_ROW_WIDTH])
                    .max();
                render(
                    "stats",
                    &variable_names,
                    &[rows],
                    width.unwrap_or(STAT_ROW_WIDTH),
                )
            }
        };
        lines.extend(rendered);
        for line in lines {
            state.print(&line);
        }
        Ok(())
    }
}

fn label_suffix(state: &DataState, by: &str) -> String {
    state
        .data
        .variable(by)
        .map(|v| v.label().to_string())
        .ok()
        .filter(|label| !label.is_empty())
        .map_or(String::new(), |label| format!(" ({label})"))
}

fn stat_rows(
    label: &str,
    per_variable: &[Vec<String>],
    headings: &[String],
    grouped: bool,
) -> Vec<Row> {
    (0..headings.len())
        .map(|stat| Row {
            label: match (grouped, stat) {
                (true, 0) => label.to_string(),
                (true, _) => String::new(),
                (false, _) => headings[stat].clone(),
            },
            cells: per_variable
                .iter()
                .map(|cells| cells[stat].clone())
                .collect(),
        })
        .collect()
}

fn membership(group: Option<&Classified>, selected: &[bool]) -> Vec<(String, Vec<bool>)> {
    let kept: Vec<usize> = (0..selected.len()).filter(|&row| selected[row]).collect();
    let Some(group) = group else {
        return vec![(String::new(), vec![true; kept.len()])];
    };
    let categories = distinct(&group.cells);
    let mut groups: Vec<(String, Vec<bool>)> = categories
        .iter()
        .enumerate()
        .map(|(index, category)| {
            let mask = kept
                .iter()
                .map(|&row| {
                    group.cells[row]
                        .as_ref()
                        .is_some_and(|cell| position(&categories, cell) == index)
                })
                .collect();
            (category.label.clone(), mask)
        })
        .collect();
    let total = kept.iter().map(|&row| group.cells[row].is_some()).collect();
    groups.push(("Total".to_string(), total));
    groups
}
