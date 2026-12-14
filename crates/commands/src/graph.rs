use std::fs;
use std::path::Path;

use opendo_data::Dataset;
use opendo_eval::Column;
use opendo_graphics::{
    build_scene, default_height, render_png, render_svg, GraphSpec, Layer, Point, DEFAULT_WIDTH,
};
use opendo_lang::{Command, Context, StataError};

use crate::io::resolve;
use crate::select::{resolve_names, selected_rows};
use crate::state::DataState;
use crate::support::{check_options, column, find_option, option_text};
use crate::{Registry, StataCommand};

const MIN_PIXELS: u32 = 8;
const MAX_PIXELS: u32 = 16000;

pub fn register_graph(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Plot {
        name: "scatter",
        min_abbrev: 2,
        line: false,
    }));
    registry.register(Box::new(Plot {
        name: "line",
        min_abbrev: 4,
        line: true,
    }));
    registry.register(Box::new(Graph));
}

struct Plot {
    name: &'static str,
    min_abbrev: usize,
    line: bool,
}

impl StataCommand<DataState> for Plot {
    fn name(&self) -> &'static str {
        self.name
    }
    fn min_abbrev(&self) -> usize {
        self.min_abbrev
    }
    fn syntax(&self) -> &'static str {
        "varlist [if] [in] [, name(name [, replace])]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        check_options(command, &[("name", 1)])?;
        let spec = plot_spec(command, &state.data, self.line)?;
        let (name, replace) = name_option(command)?;
        state
            .graphs
            .insert(name.as_deref(), replace, spec)
            .map_err(|error| StataError::new(110, error.to_string()))
    }
}

fn name_option(command: &Command) -> Result<(Option<String>, bool), StataError> {
    let Some(text) = option_text(command, "name", 1) else {
        return Ok((None, false));
    };
    let mut parts = text.splitn(2, ',');
    let name = parts.next().unwrap_or("").trim().to_string();
    let replace = match parts.next().map(str::trim) {
        None => false,
        Some("replace") => true,
        Some(other) => {
            return Err(StataError::new(198, format!("option {other} not allowed")));
        }
    };
    Ok(((!name.is_empty()).then_some(name), replace))
}

fn variable_title(data: &Dataset, name: &str) -> String {
    match data.variable(name) {
        Ok(variable) if !variable.label().is_empty() => variable.label().to_string(),
        _ => name.to_string(),
    }
}

fn numbers(data: &Dataset, name: &str) -> Result<Vec<Option<f64>>, StataError> {
    match column(data, name)? {
        Column::Numeric(values) => Ok(values.iter().map(|v| v.as_number()).collect()),
        Column::Text(_) => Err(StataError::new(
            109,
            format!("varlist:  {name}:  string variable not allowed"),
        )),
    }
}

fn plot_spec(command: &Command, data: &Dataset, line: bool) -> Result<GraphSpec, StataError> {
    let names = resolve_names(command.arguments.trim(), data)?;
    if names.len() < 2 {
        return Err(StataError::new(102, "too few variables specified"));
    }
    let selected = selected_rows(command, data)?;
    let (x_name, y_names) = names.split_last().ok_or_else(too_few)?;
    let xs = numbers(data, x_name)?;
    let mut layers = Vec::new();
    for y_name in y_names {
        let ys = numbers(data, y_name)?;
        let label = variable_title(data, y_name);
        layers.push(if line {
            Layer::line(label, line_runs(&xs, &ys, &selected))
        } else {
            Layer::scatter(label, scatter_points(&xs, &ys, &selected))
        });
    }
    let y_title = layers
        .iter()
        .map(|layer| layer.label.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    Ok(GraphSpec {
        title: None,
        x_title: variable_title(data, x_name),
        y_title,
        layers,
    })
}

fn too_few() -> StataError {
    StataError::new(102, "too few variables specified")
}

fn scatter_points(xs: &[Option<f64>], ys: &[Option<f64>], selected: &[bool]) -> Vec<Point> {
    (0..xs.len())
        .filter(|&row| selected[row])
        .filter_map(|row| {
            Some(Point {
                x: xs[row]?,
                y: ys[row]?,
            })
        })
        .collect()
}

fn line_runs(xs: &[Option<f64>], ys: &[Option<f64>], selected: &[bool]) -> Vec<Vec<Point>> {
    let mut runs: Vec<Vec<Point>> = Vec::new();
    let mut open = false;
    for row in (0..xs.len()).filter(|&row| selected[row]) {
        match (xs[row], ys[row]) {
            (Some(x), Some(y)) => {
                if !open {
                    runs.push(Vec::new());
                    open = true;
                }
                if let Some(run) = runs.last_mut() {
                    run.push(Point { x, y });
                }
            }
            _ => open = false,
        }
    }
    runs
}

struct Graph;

impl StataCommand<DataState> for Graph {
    fn name(&self) -> &'static str {
        "graph"
    }
    fn min_abbrev(&self) -> usize {
        2
    }
    fn syntax(&self) -> &'static str {
        "export filename [, replace as(png|svg) width(#) height(#)]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        let arguments = command.arguments.trim();
        let (subcommand, rest) = match arguments.split_once(char::is_whitespace) {
            Some((word, rest)) => (word, rest.trim()),
            None => (arguments, ""),
        };
        if !subcommand.is_empty() && "export".starts_with(subcommand) && subcommand.len() >= 3 {
            return export(command, rest, state);
        }
        if subcommand.is_empty() {
            return Err(StataError::new(198, "graph specification required"));
        }
        if "drop".starts_with(subcommand) && subcommand.len() >= 2 {
            return drop_graphs(rest, state);
        }
        Err(StataError::new(198, "graph specification required"))
    }
}

fn drop_graphs(names: &str, state: &mut DataState) -> Result<(), StataError> {
    if names.is_empty() {
        return Err(StataError::new(
            198,
            "nothing found where graph name expected",
        ));
    }
    if names == "_all" {
        state.graphs.clear();
        return Ok(());
    }
    for name in names.split_whitespace() {
        if !state.graphs.remove(name) {
            return Err(StataError::new(
                111,
                format!("graph {name} not found\nno graphs dropped"),
            ));
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Format {
    Png,
    Svg,
}

fn format_for(command: &Command, name: &str) -> Result<Format, StataError> {
    let text = match option_text(command, "as", 2) {
        Some(text) => text,
        None => Path::new(name)
            .extension()
            .map(|extension| extension.to_string_lossy().to_string())
            .unwrap_or_default(),
    };
    match text.to_ascii_lowercase().as_str() {
        "png" => Ok(Format::Png),
        "svg" => Ok(Format::Svg),
        other => Err(StataError::new(
            198,
            format!(
                "output-file suffix \"{other}\" not recognized\n    specify correct suffix or specify as() option"
            ),
        )),
    }
}

fn pixels(command: &Command, full: &str, min: usize) -> Result<Option<u32>, StataError> {
    let Some(text) = option_text(command, full, min) else {
        return Ok(None);
    };
    match text.parse::<u32>() {
        Ok(value) if (MIN_PIXELS..=MAX_PIXELS).contains(&value) => Ok(Some(value)),
        _ => Err(StataError::new(
            198,
            format!("{full}() must be an integer between 8 and 16,000"),
        )),
    }
}

fn export(command: &Command, target: &str, state: &mut DataState) -> Result<(), StataError> {
    check_options(
        command,
        &[("replace", 1), ("as", 2), ("width", 1), ("height", 1)],
    )?;
    let name = target.trim().trim_matches('"');
    if name.is_empty() {
        return Err(StataError::new(198, "invalid file specification"));
    }
    let format = format_for(command, name)?;
    let width = pixels(command, "width", 1)?;
    let height = pixels(command, "height", 1)?;
    let spec = state
        .graphs
        .current()
        .ok_or_else(|| StataError::new(693, "could not find Graph window"))?;
    let path = resolve(state, name);
    if path.exists() && find_option(command, "replace", 1).is_none() {
        return Err(StataError::new(602, format!("file {name} already exists")));
    }
    let width = width.unwrap_or(DEFAULT_WIDTH);
    let height = height.unwrap_or_else(|| default_height(width));
    let scene = build_scene(spec, width, height);
    let bytes = match format {
        Format::Png => {
            render_png(&scene).map_err(|error| StataError::new(693, error.to_string()))?
        }
        Format::Svg => render_svg(&scene).into_bytes(),
    };
    fs::write(&path, bytes)
        .map_err(|_| StataError::new(603, format!("file {name} could not be opened")))?;
    state.print(&format!(
        "(file {name} written in {} format)",
        format_name(format)
    ));
    Ok(())
}

fn format_name(format: Format) -> &'static str {
    match format {
        Format::Png => "PNG",
        Format::Svg => "SVG",
    }
}
