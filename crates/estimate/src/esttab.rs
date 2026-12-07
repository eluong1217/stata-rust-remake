use std::collections::BTreeMap;

use opendo_commands::{DataState, Registry, StataCommand};
use opendo_data::Dataset;
use opendo_lang::{Command, Context, StataError};

use crate::dist::{normal_cdf, t_two_sided_p};
use crate::eststo::{OWNED_KEY, TITLE_KEY};
use crate::numfmt::{format_value, valid_format};
use crate::post::current;
use crate::regress::LAYOUT_KEY;
use crate::EStore;

const MIN_MODEL_WIDTH: usize = 12;
const MIN_LABEL_WIDTH: usize = 16;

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
    store: EStore,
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

fn models(state: &DataState, text: &str) -> Result<Vec<Model>, StataError> {
    let names = if text.trim().is_empty() {
        stored_names(state, true)
    } else {
        requested_names(state, text)?
    };
    if names.is_empty() {
        return match current(state) {
            Ok(store) => Ok(vec![Model {
                store: store.clone(),
            }]),
            Err(error) if is_estpost(state) => Err(StataError::new(
                198,
                format!(
                    "estpost results need option cells(), not yet implemented ({})",
                    error.message
                ),
            )),
            Err(error) => Err(error),
        };
    }
    names
        .into_iter()
        .map(|name| {
            let store = stored(state, &name).ok_or_else(|| {
                StataError::new(111, format!("estimation result {name} not found"))
            })?;
            Ok(Model { store })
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
    b: f64,
    se: f64,
    p: f64,
    base: bool,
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

fn cells_of(store: &EStore) -> BTreeMap<String, Cell> {
    layout(store)
        .into_iter()
        .map(|name| {
            let cell = match store.names.iter().position(|n| *n == name) {
                Some(index) => {
                    let b = store.b[index];
                    let se = store.v[index][index].sqrt();
                    Cell {
                        b,
                        se,
                        p: p_value(store, b, se),
                        base: false,
                    }
                }
                None => Cell {
                    b: 0.0,
                    se: f64::NAN,
                    p: f64::NAN,
                    base: true,
                },
            };
            (name, cell)
        })
        .collect()
}

fn row_names(models: &[Model], options: &Options) -> Vec<String> {
    let mut rows: Vec<String> = Vec::new();
    for model in models {
        for name in layout(&model.store) {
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

fn padded(text: &str, stars: &str, options: &Options) -> String {
    let fill = star_pad(options).saturating_sub(stars.len());
    format!("{text}{stars}{}", " ".repeat(fill))
}

fn coefficient_lines(cell: Option<&Cell>, options: &Options) -> (String, String) {
    let Some(cell) = cell else {
        return (String::new(), String::new());
    };
    let stars = if cell.base {
        ""
    } else {
        stars_for(options, cell.p)
    };
    let estimate = padded(&format_value(cell.b, &options.b_format), stars, options);
    let spread = if options.use_se {
        cell.se
    } else {
        cell.b / cell.se
    };
    let below = format!("({})", format_value(spread, &options.spread_format));
    (estimate, padded(&below, "", options))
}

fn depvar_title(store: &EStore, options: &Options, data: &Dataset) -> String {
    let depvar = store.macros.get("depvar").cloned().unwrap_or_default();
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
                .store
                .macros
                .get(TITLE_KEY)
                .cloned()
                .unwrap_or_else(|| depvar_title(&model.store, options, data)),
            None => depvar_title(&model.store, options, data),
        })
        .collect()
}

struct Table {
    label_width: usize,
    model_width: usize,
    models: usize,
}

impl Table {
    fn rule(&self) -> String {
        "-".repeat(self.label_width + self.models * self.model_width)
    }

    fn line(&self, label: &str, cells: &[String]) -> String {
        let mut text = format!("{label:<width$}", width = self.label_width);
        for cell in cells {
            text.push_str(&format!("{cell:>width$}", width = self.model_width));
        }
        text
    }
}

fn statistic_cells(models: &[Model], key: &str, format: &str, options: &Options) -> Vec<String> {
    models
        .iter()
        .map(|model| match model.store.scalars.get(key) {
            Some(value) => padded(&format_value(*value, format), "", options),
            None => String::new(),
        })
        .collect()
}

fn build(models: &[Model], options: &Options, data: &Dataset) -> Vec<String> {
    let all_cells: Vec<BTreeMap<String, Cell>> =
        models.iter().map(|m| cells_of(&m.store)).collect();
    let rows: Vec<String> = row_names(models, options)
        .into_iter()
        .filter(|name| {
            all_cells
                .iter()
                .filter_map(|cells| cells.get(name))
                .any(|cell| options.base_levels || !cell.base)
        })
        .collect();
    let visible = |cells: &BTreeMap<String, Cell>, name: &str| {
        cells
            .get(name)
            .filter(|cell| options.base_levels || !cell.base)
            .cloned()
    };
    let body: Vec<(String, Vec<(String, String)>)> = rows
        .iter()
        .map(|name| {
            let pairs = all_cells
                .iter()
                .map(|cells| coefficient_lines(visible(cells, name).as_ref(), options))
                .collect();
            (row_label(name, options, data), pairs)
        })
        .collect();
    let numbers: Vec<String> = (1..=models.len())
        .map(|i| padded(&format!("({i})"), "", options))
        .collect();
    let titles: Vec<String> = model_titles(models, options, data)
        .iter()
        .map(|t| padded(t, "", options))
        .collect();
    let observations = statistic_cells(models, "N", "%9.0f", options);
    let r_squared = statistic_cells(models, "r2", "3", options);
    let cell_widths = body
        .iter()
        .flat_map(|(_, pairs)| pairs.iter().flat_map(|(a, b)| [a.len(), b.len()]))
        .chain(numbers.iter().chain(&titles).map(String::len))
        .chain(observations.iter().chain(&r_squared).map(String::len));
    let table = Table {
        label_width: body
            .iter()
            .map(|(label, _)| label.chars().count() + 2)
            .max()
            .unwrap_or(0)
            .max(MIN_LABEL_WIDTH),
        model_width: cell_widths.max().unwrap_or(0).max(MIN_MODEL_WIDTH - 1) + 1,
        models: models.len(),
    };
    let mut out = vec![String::new()];
    out.extend(options.title.clone());
    out.push(table.rule());
    if options.numbers {
        out.push(table.line("", &numbers));
    }
    out.push(table.line("", &titles));
    out.push(table.rule());
    for (index, (label, pairs)) in body.iter().enumerate() {
        if index > 0 {
            out.push(String::new());
        }
        let top: Vec<String> = pairs.iter().map(|(a, _)| a.clone()).collect();
        let below: Vec<String> = pairs.iter().map(|(_, b)| b.clone()).collect();
        out.push(table.line(label, &top));
        out.push(table.line("", &below));
    }
    out.push(table.rule());
    if options.r2 {
        out.push(table.line("R-sq", &r_squared));
    }
    if options.observations {
        out.push(table.line("N", &observations));
    }
    if options.r2 || options.observations {
        out.push(table.rule());
    }
    out.extend(notes(options));
    out
}

fn notes(options: &Options) -> Vec<String> {
    if !options.notes {
        return Vec::new();
    }
    let spread = if options.use_se {
        "Standard errors"
    } else {
        "t statistics"
    };
    let mut lines = vec![format!("{spread} in parentheses")];
    if !options.stars.is_empty() {
        let mut ordered = options.stars.clone();
        ordered.sort_by(|a, b| b.1.total_cmp(&a.1));
        let legend: Vec<String> = ordered
            .iter()
            .map(|(symbol, level)| format!("{symbol} p<{level}"))
            .collect();
        lines.push(legend.join(", "));
    }
    lines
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
        "[namelist] [, b(fmt) se(fmt) t(fmt) star() nostar r2 label mtitles() nonumbers noobs drop() varlabels() nobaselevels interaction() title() nonotes]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        let options = parse_options(command)?;
        let models = models(state, &command.arguments)?;
        let lines = build(&models, &options, &state.data);
        if !context.quiet {
            for line in lines {
                state.print(&line);
            }
        }
        Ok(())
    }
}
