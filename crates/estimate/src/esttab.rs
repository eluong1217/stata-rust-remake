use std::collections::BTreeMap;

use std::fs;
use std::io::Write;
use std::path::PathBuf;

use opendo_commands::{DataState, Matrix, Registry, StataCommand};
use opendo_data::Dataset;
use opendo_lang::{Command, Context, StataError};

use crate::cellspec::{parse_cells, parse_stats, unquote, Column, Element, Stats};
use crate::dist::{normal_cdf, t_two_sided_p};
use crate::eststo::{OWNED_KEY, TITLE_KEY};
use crate::numfmt::{format_value, valid_format};
use crate::post::current;
use crate::regress::LAYOUT_KEY;
use crate::tablefile::{Entry, Grid, Line, TexStyle};
use crate::EStore;

pub fn register_esttab(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Esttab));
}

struct Options {
    b_format: String,
    spread_format: String,
    use_se: bool,
    stars: Vec<(String, f64)>,
    r2: bool,
    label: bool,
    mtitles: Option<Vec<String>>,
    numbers: bool,
    observations: bool,
    drop: Vec<String>,
    varlabels: Vec<(String, String)>,
    base_levels: bool,
    interaction: String,
    title: Option<String>,
    notes: bool,
    cells: Option<Vec<Column>>,
    collabels: Collabels,
    stats: Option<Stats>,
    tex: TexStyle,
    replace: bool,
    append: bool,
}

enum Collabels {
    Default,
    Hidden,
    Given(Vec<String>),
}

impl Default for Options {
    fn default() -> Self {
        Options {
            b_format: "a3".to_string(),
            spread_format: "2".to_string(),
            use_se: false,
            stars: vec![
                ("*".to_string(), 0.05),
                ("**".to_string(), 0.01),
                ("***".to_string(), 0.001),
            ],
            r2: false,
            label: false,
            mtitles: None,
            numbers: true,
            observations: true,
            drop: Vec::new(),
            varlabels: Vec::new(),
            base_levels: true,
            interaction: " # ".to_string(),
            title: None,
            notes: true,
            cells: None,
            collabels: Collabels::Default,
            stats: None,
            tex: TexStyle::default(),
            replace: false,
            append: false,
        }
    }
}

fn tokens(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut started = false;
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if started {
        words.push(word);
    }
    words
}

fn format_argument(argument: &Option<String>, name: &str) -> Result<Option<String>, StataError> {
    match argument.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(spec) if valid_format(spec) => Ok(Some(spec.to_string())),
        Some(_) => Err(StataError::new(
            198,
            format!("option {name}() incorrectly specified"),
        )),
    }
}

fn star_levels(argument: &Option<String>) -> Result<Vec<(String, f64)>, StataError> {
    let words = tokens(argument.as_deref().unwrap_or(""));
    if words.len() % 2 != 0 {
        return Err(StataError::new(198, "option star() incorrectly specified"));
    }
    words
        .chunks(2)
        .map(|pair| match pair[1].parse::<f64>() {
            Ok(level) if level > 0.0 && level < 1.0 => Ok((pair[0].clone(), level)),
            _ => Err(StataError::new(198, "option star() incorrectly specified")),
        })
        .collect()
}

fn parse_options(command: &Command) -> Result<Options, StataError> {
    let mut options = Options::default();
    for option in &command.options {
        let argument = &option.argument;
        let text = argument.as_deref().unwrap_or("");
        match option.name.as_str() {
            "b" => {
                if let Some(spec) = format_argument(argument, "b")? {
                    options.b_format = spec;
                }
            }
            "se" | "t" => {
                options.use_se = option.name == "se";
                if let Some(spec) = format_argument(argument, &option.name)? {
                    options.spread_format = spec;
                }
            }
            "star" => options.stars = star_levels(argument)?,
            "nostar" => options.stars.clear(),
            "r2" => options.r2 = true,
            "label" => options.label = true,
            "mtitles" | "mtitle" => options.mtitles = Some(tokens(text)),
            "nonumbers" | "nonumber" => options.numbers = false,
            "noobs" => options.observations = false,
            "drop" => options.drop = tokens(text),
            "varlabels" => {
                let words = tokens(text);
                if words.len() % 2 != 0 {
                    return Err(StataError::new(
                        198,
                        "option varlabels() incorrectly specified",
                    ));
                }
                options.varlabels = words
                    .chunks(2)
                    .map(|pair| (pair[0].clone(), pair[1].clone()))
                    .collect();
            }
            "nobaselevels" => options.base_levels = false,
            "baselevels" => options.base_levels = true,
            "interaction" => options.interaction = text.trim().trim_matches('"').to_string(),
            "title" => options.title = Some(text.trim().trim_matches('"').to_string()),
            "nonotes" | "nonote" => options.notes = false,
            "cells" | "cell" => options.cells = Some(parse_cells(text)?),
            "collabels" | "collabel" => {
                options.collabels = match text.trim() {
                    "none" => Collabels::Hidden,
                    _ => Collabels::Given(tokens(text)),
                }
            }
            "stats" | "stat" => options.stats = Some(parse_stats(text)?),
            "booktabs" => options.tex.booktabs = true,
            "fragment" => options.tex.fragment = true,
            "nofloat" => options.tex.nofloat = true,
            "replace" => options.replace = true,
            "append" => options.append = true,
            name => return Err(StataError::new(198, format!("option {name} not allowed"))),
        }
    }
    Ok(options)
}

fn glob(pattern: &[char], text: &[char]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some(('*', rest)) => (0..=text.len()).any(|skip| glob(rest, &text[skip..])),
        Some((c, rest)) => text
            .split_first()
            .is_some_and(|(t, tail)| (*c == '?' || c == t) && glob(rest, tail)),
    }
}

fn matches(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    glob(&pattern, &text)
}

fn natural_key(name: &str) -> (String, u64) {
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let number = name[stem.len()..].parse().unwrap_or(0);
    (stem.to_string(), number)
}

struct Model {
    store: Option<EStore>,
    matrices: Vec<(String, Matrix)>,
}

impl Model {
    fn coefficients(store: EStore) -> Model {
        Model {
            store: Some(store),
            matrices: Vec::new(),
        }
    }

    fn scalar(&self, key: &str) -> Option<f64> {
        self.store.as_ref()?.scalars.get(key).copied()
    }

    fn text(&self, key: &str) -> Option<&String> {
        self.store.as_ref()?.macros.get(key)
    }
}

fn stored(state: &DataState, name: &str) -> Option<EStore> {
    state
        .stored_estimates
        .get(name)
        .and_then(|boxed| boxed.downcast_ref::<EStore>())
        .cloned()
}

fn stored_names(state: &DataState, owned_only: bool) -> Vec<String> {
    let mut names: Vec<String> = state
        .stored_estimates
        .keys()
        .filter(|name| {
            !owned_only || stored(state, name).is_some_and(|s| s.macros.contains_key(OWNED_KEY))
        })
        .cloned()
        .collect();
    names.sort_by_key(|name| natural_key(name));
    names
}

fn requested_names(state: &DataState, text: &str) -> Result<Vec<String>, StataError> {
    let mut names = Vec::new();
    for word in text.split_whitespace() {
        if word.contains(['*', '?']) {
            let matched: Vec<String> = stored_names(state, false)
                .into_iter()
                .filter(|name| matches(word, name))
                .collect();
            if matched.is_empty() {
                return Err(StataError::new(
                    111,
                    format!("estimation result {word} not found"),
                ));
            }
            names.extend(matched);
        } else {
            names.push(word.to_string());
        }
    }
    Ok(names)
}

fn models(state: &DataState, text: &str, options: &Options) -> Result<Vec<Model>, StataError> {
    if text.trim().is_empty() && is_estpost(state) {
        if options.cells.is_none() {
            return Err(StataError::new(198, "estpost results need option cells()"));
        }
        return Ok(vec![Model {
            store: None,
            matrices: state.results.e.matrices.clone(),
        }]);
    }
    let names = if text.trim().is_empty() {
        stored_names(state, true)
    } else {
        requested_names(state, text)?
    };
    if names.is_empty() {
        return Ok(vec![Model::coefficients(current(state)?.clone())]);
    }
    names
        .into_iter()
        .map(|name| {
            stored(state, &name)
                .map(Model::coefficients)
                .ok_or_else(|| StataError::new(111, format!("estimation result {name} not found")))
        })
        .collect()
}

fn is_estpost(state: &DataState) -> bool {
    state
        .results
        .e
        .macros
        .iter()
        .any(|(key, value)| key == "cmd" && value == "estpost")
}

#[derive(Clone)]
struct Cell {
    values: BTreeMap<String, f64>,
    base: bool,
}

impl Cell {
    fn get(&self, name: &str) -> Option<f64> {
        self.values.get(name).copied()
    }
}

fn layout(store: &EStore) -> Vec<String> {
    match store.macros.get(LAYOUT_KEY) {
        Some(text) => text.split_whitespace().map(str::to_string).collect(),
        None => store.names.clone(),
    }
}

fn p_value(store: &EStore, b: f64, se: f64) -> f64 {
    let t = b / se;
    match store.scalars.get("df_r").copied().filter(|df| !df.is_nan()) {
        Some(df) => t_two_sided_p(t, df),
        None => 2.0 * (1.0 - normal_cdf(t.abs())),
    }
}

fn coefficient_cell(store: &EStore, name: &str) -> Cell {
    let (b, se, p, base) = match store.names.iter().position(|n| n == name) {
        Some(index) => {
            let b = store.b[index];
            let se = store.v[index][index].sqrt();
            (b, se, p_value(store, b, se), false)
        }
        None => (0.0, f64::NAN, f64::NAN, true),
    };
    let values = [("b", b), ("se", se), ("t", b / se), ("p", p)]
        .into_iter()
        .map(|(key, value)| (key.to_string(), value))
        .collect();
    Cell { values, base }
}

fn matrix_cell(matrices: &[(String, Matrix)], name: &str) -> Cell {
    let values = matrices
        .iter()
        .filter_map(|(key, matrix)| {
            let position = matrix.col_names.iter().position(|n| n == name)?;
            Some((key.clone(), *matrix.cells.get(position)?))
        })
        .collect();
    Cell {
        values,
        base: false,
    }
}

fn row_order(model: &Model) -> Vec<String> {
    match &model.store {
        Some(store) => layout(store),
        None => model
            .matrices
            .first()
            .map(|(_, matrix)| matrix.col_names.clone())
            .unwrap_or_default(),
    }
}

fn cells_of(model: &Model) -> BTreeMap<String, Cell> {
    row_order(model)
        .into_iter()
        .map(|name| {
            let cell = match &model.store {
                Some(store) => coefficient_cell(store, &name),
                None => matrix_cell(&model.matrices, &name),
            };
            (name, cell)
        })
        .collect()
}

fn row_names(models: &[Model], options: &Options) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    for model in models {
        for name in row_order(model) {
            if !rows.contains(&name) {
                rows.push(name);
            }
        }
    }
    rows.retain(|name| !options.drop.iter().any(|pattern| matches(pattern, name)));
    if let Some(position) = rows.iter().position(|name| name == "_cons") {
        let constant = rows.remove(position);
        rows.push(constant);
    }
    rows
}

fn component_label(component: &str, data: &Dataset) -> String {
    let (level, variable) = match component.split_once('.') {
        Some((level, variable)) => (
            level.trim_end_matches(['b', 'o']).parse::<i32>().ok(),
            variable,
        ),
        None => (None, component),
    };
    let Ok(found) = data.variable(variable) else {
        return component.to_string();
    };
    match level {
        Some(level) => found
            .value_label()
            .and_then(|table| data.value_labels().get(table))
            .and_then(|table| table.get(&level))
            .cloned()
            .unwrap_or_else(|| component.to_string()),
        None if !found.label().is_empty() => found.label().to_string(),
        None => component.to_string(),
    }
}

fn row_label(name: &str, options: &Options, data: &Dataset) -> String {
    if let Some((_, text)) = options.varlabels.iter().find(|(key, _)| key == name) {
        return text.clone();
    }
    if options.label && name == "_cons" {
        return "Constant".to_string();
    }
    name.split('#')
        .map(|part| {
            if options.label {
                component_label(part, data)
            } else {
                part.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(&options.interaction)
}

fn stars_for(options: &Options, p: f64) -> &str {
    options
        .stars
        .iter()
        .filter(|(_, level)| p < *level)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or("", |(symbol, _)| symbol.as_str())
}

fn star_pad(options: &Options) -> usize {
    options
        .stars
        .iter()
        .map(|(s, _)| s.len())
        .max()
        .unwrap_or(0)
}

fn wrapped(text: String, par: &Option<(String, String)>) -> String {
    match par {
        Some((open, close)) => format!("{open}{text}{close}"),
        None => text,
    }
}

fn element_format(element: &Element, options: &Options) -> String {
    if let Some(format) = &element.format {
        return format.clone();
    }
    match element.name.as_str() {
        "b" => options.b_format.clone(),
        "t" | "z" => options.spread_format.clone(),
        "p" => "3".to_string(),
        "count" | "N" | "sum_w" => "0".to_string(),
        _ => "a3".to_string(),
    }
}

fn columns_of(options: &Options) -> Vec<Column> {
    if let Some(cells) = &options.cells {
        return cells.clone();
    }
    let spread = Element {
        name: if options.use_se { "se" } else { "t" }.to_string(),
        format: Some(options.spread_format.clone()),
        star: false,
        par: Some(("(".to_string(), ")".to_string())),
    };
    let estimate = Element {
        name: "b".to_string(),
        format: Some(options.b_format.clone()),
        star: true,
        par: None,
    };
    vec![vec![estimate, spread]]
}

fn entry(element: &Element, cell: Option<&Cell>, options: &Options) -> Entry {
    let Some(cell) = cell else {
        return Entry::default();
    };
    let Some(value) = cell.get(&element.name) else {
        return Entry::default();
    };
    let text = wrapped(
        format_value(value, &element_format(element, options)),
        &element.par,
    );
    let stars = if element.star && !cell.base {
        stars_for(options, cell.get("p").unwrap_or(f64::NAN)).to_string()
    } else {
        String::new()
    };
    Entry { text, stars }
}

fn depvar_title(model: &Model, options: &Options, data: &Dataset) -> String {
    let depvar = model.text("depvar").cloned().unwrap_or_default();
    match data.variable(&depvar) {
        Ok(variable) if options.label && !variable.label().is_empty() => {
            variable.label().to_string()
        }
        _ => depvar,
    }
}

fn model_titles(models: &[Model], options: &Options, data: &Dataset) -> Vec<String> {
    models
        .iter()
        .enumerate()
        .map(|(index, model)| match &options.mtitles {
            Some(given) if !given.is_empty() => given.get(index).cloned().unwrap_or_default(),
            Some(_) => model
                .text(TITLE_KEY)
                .cloned()
                .unwrap_or_else(|| depvar_title(model, options, data)),
            None => depvar_title(model, options, data),
        })
        .collect()
}

fn per_model(models: usize, per: usize, first: impl Fn(usize) -> Entry) -> Vec<Entry> {
    (0..models)
        .flat_map(|model| (0..per).map(move |column| (model, column)))
        .map(|(model, column)| {
            if column == 0 {
                first(model)
            } else {
                Entry::default()
            }
        })
        .collect()
}

fn stat_rows(options: &Options) -> Vec<(String, String, String)> {
    let default_format = |key: &str| if key == "N" { "%9.0f" } else { "3" }.to_string();
    match &options.stats {
        Some(stats) => stats
            .names
            .iter()
            .enumerate()
            .map(|(index, key)| {
                let label = stats.labels.get(index).unwrap_or(key).clone();
                let format = stats
                    .formats
                    .get(index)
                    .or(stats.formats.last())
                    .cloned()
                    .unwrap_or_else(|| default_format(key));
                (label, key.clone(), format)
            })
            .collect(),
        None => {
            let mut rows = Vec::new();
            if options.r2 {
                rows.push(("R-sq".to_string(), "r2".to_string(), "3".to_string()));
            }
            if options.observations {
                rows.push(("N".to_string(), "N".to_string(), "%9.0f".to_string()));
            }
            rows
        }
    }
}

fn collabel_entries(columns: &[Column], models: usize, options: &Options) -> Option<Vec<Entry>> {
    let labels: Vec<String> = match &options.collabels {
        Collabels::Hidden => return None,
        Collabels::Default if columns.len() < 2 => return None,
        Collabels::Default => columns
            .iter()
            .map(|column| column.first().map(|e| e.name.clone()).unwrap_or_default())
            .collect(),
        Collabels::Given(given) => (0..columns.len())
            .map(|index| given.get(index).cloned().unwrap_or_default())
            .collect(),
    };
    Some(
        (0..models)
            .flat_map(|_| labels.iter().map(Entry::plain))
            .collect(),
    )
}

fn notes(options: &Options, columns: &[Column]) -> (Vec<String>, Vec<(String, String)>) {
    if !options.notes {
        return (Vec::new(), Vec::new());
    }
    let starred = options.cells.is_none() || columns.iter().flatten().any(|e| e.star);
    let mut lines = Vec::new();
    if options.cells.is_none() {
        let spread = if options.use_se {
            "Standard errors"
        } else {
            "t statistics"
        };
        lines.push(format!("{spread} in parentheses"));
    }
    let mut ordered = options.stars.clone();
    ordered.sort_by(|a, b| b.1.total_cmp(&a.1));
    let legend = if starred {
        ordered
            .into_iter()
            .map(|(symbol, level)| (symbol, format!("p<{level}")))
            .collect()
    } else {
        Vec::new()
    };
    (lines, legend)
}

fn shown<'a>(cells: &'a BTreeMap<String, Cell>, name: &str, options: &Options) -> Option<&'a Cell> {
    cells
        .get(name)
        .filter(|cell| options.base_levels || !cell.base)
}

fn build(models: &[Model], options: &Options, data: &Dataset) -> Grid {
    let columns = columns_of(options);
    let per = columns.len();
    let height = columns.iter().map(Vec::len).max().unwrap_or(0);
    let all_cells: Vec<BTreeMap<String, Cell>> = models.iter().map(cells_of).collect();
    let rows: Vec<String> = row_names(models, options)
        .into_iter()
        .filter(|name| {
            all_cells
                .iter()
                .any(|cells| shown(cells, name, options).is_some())
        })
        .collect();
    let mut lines = vec![Line::Rule];
    if options.numbers {
        let numbers = per_model(models.len(), per, |m| Entry::plain(format!("({})", m + 1)));
        lines.push(Line::Row(String::new(), numbers));
    }
    let titles = model_titles(models, options, data);
    if titles.iter().any(|title| !title.is_empty()) {
        let entries = per_model(models.len(), per, |m| Entry::plain(titles[m].clone()));
        lines.push(Line::Row(String::new(), entries));
    }
    if let Some(entries) = collabel_entries(&columns, models.len(), options) {
        lines.push(Line::Row(String::new(), entries));
    }
    lines.push(Line::Rule);
    for (index, name) in rows.iter().enumerate() {
        if index > 0 && height > 1 {
            lines.push(Line::Blank);
        }
        for line in 0..height {
            let label = if line == 0 {
                row_label(name, options, data)
            } else {
                String::new()
            };
            let entries = all_cells
                .iter()
                .flat_map(|cells| {
                    let cell = shown(cells, name, options);
                    columns.iter().map(move |column| {
                        column
                            .get(line)
                            .map(|element| entry(element, cell, options))
                            .unwrap_or_default()
                    })
                })
                .collect();
            lines.push(Line::Row(label, entries));
        }
    }
    lines.push(Line::Rule);
    let stats: Vec<_> = stat_rows(options)
        .into_iter()
        .filter(|(_, key, _)| {
            options.stats.is_some() || models.iter().any(|m| m.scalar(key).is_some())
        })
        .collect();
    for (label, key, format) in &stats {
        let entries = per_model(models.len(), per, |m| {
            models[m]
                .scalar(key)
                .map(|value| Entry::plain(format_value(value, format)))
                .unwrap_or_default()
        });
        lines.push(Line::Row(label.clone(), entries));
    }
    if !stats.is_empty() {
        lines.push(Line::Rule);
    }
    let (notes, legend) = notes(options, &columns);
    Grid {
        title: options.title.clone(),
        lines,
        columns: models.len() * per,
        notes,
        legend,
        star_pad: star_pad(options),
    }
}

fn split_using(arguments: &str) -> (&str, Option<&str>) {
    let text = arguments.trim();
    if let Some(file) = text.strip_prefix("using ") {
        return ("", Some(unquote(file)));
    }
    match text.split_once(" using ") {
        Some((names, file)) => (names, Some(unquote(file))),
        None => (text, None),
    }
}

fn file_lines(grid: &Grid, options: &Options, name: &str) -> Vec<String> {
    let extension = PathBuf::from(name)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "tex" => grid.tex(options.tex),
        "rtf" => grid.rtf(),
        "csv" => grid.csv(),
        _ => grid.screen(),
    }
}

fn write_file(
    state: &DataState,
    name: &str,
    lines: &[String],
    options: &Options,
) -> Result<(), StataError> {
    let path = match &state.directory {
        Some(directory) => directory.join(name),
        None => PathBuf::from(name),
    };
    if path.exists() && !options.replace && !options.append {
        return Err(StataError::new(602, format!("file {name} already exists")));
    }
    let failure = |_| StataError::new(603, format!("file {name} could not be opened"));
    let mut text = lines.join("\n");
    text.push('\n');
    if options.append {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(failure)?;
        file.write_all(text.as_bytes()).map_err(failure)
    } else {
        fs::write(&path, text).map_err(failure)
    }
}

struct Esttab;

impl StataCommand<DataState> for Esttab {
    fn name(&self) -> &'static str {
        "esttab"
    }
    fn min_abbrev(&self) -> usize {
        6
    }
    fn syntax(&self) -> &'static str {
        "[namelist] [using filename] [, b(fmt) se(fmt) t(fmt) star() nostar r2 label mtitles() nonumbers noobs drop() varlabels() nobaselevels interaction() title() nonotes cells() collabels() stats() booktabs fragment nofloat replace append]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        let options = parse_options(command)?;
        let (names, file) = split_using(&command.arguments);
        let models = models(state, names, &options)?;
        let grid = build(&models, &options, &state.data);
        if let Some(name) = file {
            write_file(state, name, &file_lines(&grid, &options, name), &options)?;
            if !context.quiet {
                state.print(&format!("(output written to {name})"));
            }
        } else if !context.quiet {
            state.print("");
            for line in grid.screen() {
                state.print(&line);
            }
        }
        Ok(())
    }
}
