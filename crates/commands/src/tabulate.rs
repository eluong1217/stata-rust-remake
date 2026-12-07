use std::cmp::Ordering;
use std::collections::HashMap;
use std::hash::Hash;

use opendo_data::{Dataset, NumericValue};
use opendo_eval::{evaluate, Column};
use opendo_lang::{parse_expression, Command, Context, StataError};

use crate::display::format_number;
use crate::select::{data_error, eval_error, resolve_names, selected_rows};
use crate::state::DataState;
use crate::support::find_option;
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
    pub(crate) categories: Vec<Category>,
    pub(crate) cells: Vec<Option<usize>>,
}

struct Interner<K> {
    seen: HashMap<K, usize>,
    categories: Vec<Category>,
}

impl<K: Hash + Eq> Interner<K> {
    fn new() -> Self {
        Interner {
            seen: HashMap::new(),
            categories: Vec::new(),
        }
    }

    fn code(&mut self, key: K, make: impl FnOnce() -> Category) -> usize {
        *self.seen.entry(key).or_insert_with(|| {
            self.categories.push(make());
            self.categories.len() - 1
        })
    }

    fn finish(self, mut cells: Vec<Option<usize>>) -> (Vec<Category>, Vec<Option<usize>>) {
        let mut order: Vec<usize> = (0..self.categories.len()).collect();
        order.sort_by(|&a, &b| self.categories[a].compare(&self.categories[b]));
        let mut rank = vec![0; order.len()];
        for (new, &old) in order.iter().enumerate() {
            rank[old] = new;
        }
        cells
            .iter_mut()
            .flatten()
            .for_each(|code| *code = rank[*code]);
        let mut slots: Vec<Option<Category>> = self.categories.into_iter().map(Some).collect();
        let sorted = order.iter().filter_map(|&old| slots[old].take()).collect();
        (sorted, cells)
    }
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
    let (categories, cells) = match evaluate(&expr, data).map_err(eval_error)? {
        Column::Numeric(values) => {
            let mut interner = Interner::new();
            let cells = values
                .into_iter()
                .zip(selected)
                .map(|(value, &keep)| {
                    if !keep || (value.is_missing() && !keep_missing) {
                        return None;
                    }
                    Some(interner.code(value, || {
                        let label = value
                            .as_number()
                            .filter(|number| number.fract() == 0.0)
                            .and_then(|number| table?.get(&(number as i32)))
                            .map(String::as_str);
                        numeric_category(value, label)
                    }))
                })
                .collect();
            interner.finish(cells)
        }
        Column::Text(values) => {
            let mut interner = Interner::new();
            let cells = values
                .into_iter()
                .zip(selected)
                .map(|(value, &keep)| {
                    (keep && (keep_missing || !value.is_empty())).then(|| {
                        interner.code(value.clone(), || Category {
                            order: 0.0,
                            label: value.clone(),
                            text: value,
                        })
                    })
                })
                .collect();
            interner.finish(cells)
        }
    };
    Ok(Classified {
        heading,
        categories,
        cells,
    })
}

fn percent(part: usize, total: usize) -> String {
    format!("{:.2}", 100.0 * part as f64 / total as f64)
}

fn label_width(labels: impl Iterator<Item = usize>, heading: usize, minimum: usize) -> usize {
    labels.chain([heading, minimum]).max().unwrap_or(minimum)
}

fn oneway_lines(cells: &Classified) -> Vec<String> {
    let categories = &cells.categories;
    let mut counts = vec![0usize; categories.len()];
    for &code in cells.cells.iter().flatten() {
        counts[code] += 1;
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

#[derive(Clone, Copy, Default)]
struct TwowayOptions {
    row: bool,
    column: bool,
    cell: bool,
    nofreq: bool,
}

impl TwowayOptions {
    fn any(self) -> bool {
        self.row || self.column || self.cell || self.nofreq
    }

    fn keys(self) -> Vec<&'static str> {
        let mut keys = Vec::new();
        if !self.nofreq {
            keys.push("frequency");
        }
        if self.row {
            keys.push("row percentage");
        }
        if self.column {
            keys.push("column percentage");
        }
        if self.cell {
            keys.push("cell percentage");
        }
        keys
    }
}

fn key_box(keys: &[&str]) -> Vec<String> {
    let inner = keys.iter().map(|key| key.len()).max().unwrap_or(0).max(3) + 2;
    let mut lines = vec![
        format!("+{}+", "-".repeat(inner)),
        format!("| {:<width$} |", "Key", width = inner - 2),
        format!("|{}|", "-".repeat(inner)),
    ];
    for key in keys {
        lines.push(format!("|{key:^inner$}|"));
    }
    lines.push(format!("+{}+", "-".repeat(inner)));
    lines
}

struct Share {
    count: usize,
    row_base: usize,
    column_base: usize,
    total: usize,
}

fn share_lines(share: &Share, options: TwowayOptions) -> Vec<String> {
    let mut lines = Vec::new();
    if !options.nofreq {
        lines.push(share.count.to_string());
    }
    if options.row {
        lines.push(percent(share.count, share.row_base));
    }
    if options.column {
        lines.push(percent(share.count, share.column_base));
    }
    if options.cell {
        lines.push(percent(share.count, share.total));
    }
    lines
}

fn twoway_lines(rows: &Classified, columns: &Classified, options: TwowayOptions) -> Vec<String> {
    let row_categories = &rows.categories;
    let column_categories = &columns.categories;
    let mut counts = vec![vec![0usize; column_categories.len()]; row_categories.len()];
    for (row, column) in rows.cells.iter().zip(&columns.cells) {
        if let (Some(row), Some(column)) = (row, column) {
            counts[*row][*column] += 1;
        }
    }
    let row_totals: Vec<usize> = counts.iter().map(|row| row.iter().sum()).collect();
    let column_totals: Vec<usize> = (0..column_categories.len())
        .map(|c| counts.iter().map(|row| row[c]).sum())
        .collect();
    let total: usize = row_totals.iter().sum();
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
    let stacked = |label: &str, shares: Vec<Share>, total_share: Share| {
        let cells: Vec<Vec<String>> = shares
            .iter()
            .map(|share| share_lines(share, options))
            .collect();
        let totals = share_lines(&total_share, options);
        (0..totals.len())
            .map(|k| {
                line(
                    if k == 0 { label } else { "" },
                    cells.iter().map(|cell| cell[k].clone()).collect(),
                    totals[k].clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    let mut lines = Vec::new();
    if options.keys().len() > 1 {
        lines.push(String::new());
        lines.extend(key_box(&options.keys()));
    }
    let heading_start = (cell_area + 1).saturating_sub(columns.heading.len()) / 2;
    let heading_line = format!("{:>width$} |{:heading_start$}{}", "", "", columns.heading);
    lines.push(String::new());
    lines.push(heading_line.trim_end().to_string());
    lines.push(
        line(
            &rows.heading,
            column_categories.iter().map(|c| c.label.clone()).collect(),
            "Total".to_string(),
        )
        .trim_end()
        .to_string(),
    );
    lines.push(rule.clone());
    for (r, category) in row_categories.iter().enumerate() {
        let shares = (0..column_categories.len())
            .map(|c| Share {
                count: counts[r][c],
                row_base: row_totals[r],
                column_base: column_totals[c],
                total,
            })
            .collect();
        let total_share = Share {
            count: row_totals[r],
            row_base: row_totals[r],
            column_base: total,
            total,
        };
        if r > 0 && options.keys().len() > 1 {
            lines.push(rule.clone());
        }
        lines.extend(stacked(&category.label, shares, total_share));
    }
    lines.push(rule);
    let shares = column_totals
        .iter()
        .map(|&count| Share {
            count,
            row_base: total,
            column_base: count,
            total,
        })
        .collect();
    let grand = Share {
        count: total,
        row_base: total,
        column_base: total,
        total,
    };
    lines.extend(stacked("Total", shares, grand));
    lines
}

fn twoway_options(command: &Command) -> Result<TwowayOptions, StataError> {
    let mut options = TwowayOptions::default();
    for option in &command.options {
        let name = option.name.as_str();
        let abbreviates =
            |full: &str, minimum: usize| name.len() >= minimum && full.starts_with(name);
        if crate::tabsum::OPTIONS
            .iter()
            .any(|(full, min)| name.len() >= *min && full.starts_with(name))
        {
            continue;
        }
        if abbreviates("row", 1) {
            options.row = true;
        } else if abbreviates("column", 3) {
            options.column = true;
        } else if abbreviates("cell", 2) {
            options.cell = true;
        } else if abbreviates("nofreq", 3) {
            options.nofreq = true;
        } else {
            return Err(StataError::new(198, format!("option {name} not allowed")));
        }
    }
    Ok(options)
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
        "varname [varname] [if] [in] [, missing nolabel row column cell nofreq]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        let twoway = twoway_options(command)?;
        if command.arguments.trim().is_empty() {
            return Err(StataError::new(100, "varlist required"));
        }
        let names = resolve_names(&command.arguments, &state.data)?;
        if names.len() > 2 {
            return Err(StataError::new(103, "too many variables specified"));
        }
        let selected = selected_rows(command, &state.data)?;
        if find_option(command, "summarize", 3).is_some() {
            let lines = crate::tabsum::summarize_lines(command, &state.data, &names, &selected)?;
            for line in lines {
                state.print(&line);
            }
            return Ok(());
        }
        if names.len() == 1 && twoway.any() {
            return Err(StataError::new(198, "option not allowed with one variable"));
        }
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
            Some(second) => twoway_lines(&first, second, twoway),
            None => oneway_lines(&first),
        };
        for line in lines {
            state.print(&line);
        }
        Ok(())
    }
}
