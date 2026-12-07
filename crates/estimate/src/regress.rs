use opendo_commands::{
    eval_error, resolve_names, selected_rows, DataState, Registry, StataCommand,
};
use opendo_data::Dataset;
use opendo_eval::{evaluate, Column};
use opendo_lang::{parse_expression, Command, Context, StataError};

use std::collections::HashMap;

use crate::dist::f_upper_tail;
use crate::table::{fit_g, fit_g_width};
use crate::tsset::{Tsset, PANEL_CHAR, TIME_CHAR};
use crate::{
    coefficient_table, expand, ols, parse_terms, EStore, EstimateError, Factor, Kind, OlsFit, TsSet,
};

pub fn register_regress(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Regress));
    registry.register(Box::new(Tsset));
}

struct Options {
    constant: bool,
    level: f64,
}

fn parse_options(command: &Command) -> Result<Options, StataError> {
    let mut options = Options {
        constant: true,
        level: 95.0,
    };
    for option in &command.options {
        let name = option.name.as_str();
        if name.len() >= 6 && "noconstant".starts_with(name) {
            options.constant = false;
        } else if name.len() >= 3 && "level".starts_with(name) {
            options.level = option
                .argument
                .as_deref()
                .and_then(|text| text.trim().parse::<f64>().ok())
                .filter(|level| (10.0..=99.99).contains(level))
                .ok_or_else(|| StataError::new(198, "level() must be between 10 and 99.99"))?;
        } else {
            return Err(StataError::new(198, format!("option {name} not allowed")));
        }
    }
    Ok(options)
}

pub(crate) fn numeric_column(data: &Dataset, name: &str) -> Result<Vec<Option<f64>>, StataError> {
    let expr = parse_expression(name).map_err(|error| StataError::new(198, error.to_string()))?;
    match evaluate(&expr, data).map_err(eval_error)? {
        Column::Numeric(values) => Ok(values.into_iter().map(|v| v.as_number()).collect()),
        Column::Text(_) => Err(StataError::new(109, "type mismatch")),
    }
}

pub(crate) fn sample(columns: &[Vec<Option<f64>>], selected: &[bool]) -> (Vec<f64>, Vec<Vec<f64>>) {
    let keep: Vec<usize> = (0..selected.len())
        .filter(|&row| selected[row] && columns.iter().all(|c| c[row].is_some()))
        .collect();
    let take = |column: &Vec<Option<f64>>| -> Vec<f64> {
        keep.iter().filter_map(|&row| column[row]).collect()
    };
    (take(&columns[0]), columns[1..].iter().map(take).collect())
}

pub(crate) fn weight_choice(
    command: &Command,
    allowed: &[crate::WeightKind],
) -> Result<Option<(crate::WeightKind, String)>, StataError> {
    use opendo_lang::WeightKind as Parsed;
    let Some(weight) = &command.weight else {
        return Ok(None);
    };
    let (kind, word) = match weight.kind {
        Parsed::Frequency => (Some(crate::WeightKind::Frequency), "fweight"),
        Parsed::Analytic => (Some(crate::WeightKind::Analytic), "aweight"),
        Parsed::Probability => (Some(crate::WeightKind::Probability), "pweight"),
        Parsed::Importance => (None, "iweight"),
        Parsed::Unspecified => (None, "weight"),
    };
    match kind {
        Some(kind) if allowed.contains(&kind) => Ok(Some((kind, weight.exp.trim().to_string()))),
        _ => Err(StataError::new(101, format!("{word} not allowed"))),
    }
}

pub(crate) fn weight_word(kind: crate::WeightKind) -> &'static str {
    match kind {
        crate::WeightKind::Frequency => "fweight",
        crate::WeightKind::Analytic => "aweight",
        crate::WeightKind::Probability => "pweight",
    }
}

pub(crate) fn estimate_error(error: EstimateError) -> StataError {
    StataError::new(error.r_code() as i32, error.to_string())
}

fn header(fit: &OlsFit) -> String {
    let total_ss = fit.mss + fit.rss;
    let total_df = fit.df_m + fit.df_r;
    let ms = |ss: f64, df: usize| if df == 0 { f64::NAN } else { ss / df as f64 };
    let fit_g9 = |x: f64| fit_g_width(x, 9, 10);
    let left = |label: &str, ss: String, df: String, ms: String| {
        format!("{label:>12} |{ss:>12}{df:>6}{ms:>12}")
    };
    let dashes = format!("{}+{}", "-".repeat(13), "-".repeat(30));
    let p = f_upper_tail(fit.f, fit.df_m as f64, fit.df_r as f64);
    let right = [
        format!("Number of obs ={:>8}", fit.n),
        format!("F({:>3},{:>6}) ={:>8.2}", fit.df_m, fit.df_r, fit.f),
        format!("Prob > F      ={:>8.4}", p),
        format!("R-squared     ={:>8.4}", fit.r2),
        format!("Adj R-squared ={:>8.4}", fit.r2_a),
        format!("Root MSE      ={:>8}", fit_g(fit.rmse, 5)),
    ];
    let rows = [
        format!("{:>12} |{:>9}{:>9}{:>9}", "Source", "SS", "df", "MS"),
        dashes.clone(),
        left(
            "Model",
            fit_g9(fit.mss),
            fit.df_m.to_string(),
            fit_g9(ms(fit.mss, fit.df_m)),
        ),
        left(
            "Residual",
            fit_g9(fit.rss),
            fit.df_r.to_string(),
            fit_g9(ms(fit.rss, fit.df_r)),
        ),
        dashes,
        left(
            "Total",
            fit_g9(total_ss),
            total_df.to_string(),
            fit_g9(ms(total_ss, total_df)),
        ),
    ];
    rows.iter()
        .zip(right)
        .enumerate()
        .map(|(i, (row, right))| {
            let gap = if i == 0 { 14 } else { 11 };
            format!("{row}{}{right}", " ".repeat(gap))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

const DEPVAR_KEY: &str = "y sample";

struct Inputs {
    depvar: String,
    y: Vec<f64>,
    x: Vec<Vec<f64>>,
    names: Vec<String>,
}

fn nan_filled(column: Vec<Option<f64>>) -> Vec<f64> {
    column.into_iter().map(|v| v.unwrap_or(f64::NAN)).collect()
}

fn time_set(state: &DataState) -> Result<TsSet, StataError> {
    let chars = state.data.chars();
    let name = |key: &str| chars.get(key).filter(|v| !v.is_empty());
    let time = name(TIME_CHAR)
        .ok_or_else(|| StataError::new(111, "time variable not set; use tsset varname ..."))?;
    let times = nan_filled(numeric_column(&state.data, time)?);
    let panels = name(PANEL_CHAR)
        .map(|p| numeric_column(&state.data, p).map(nan_filled))
        .transpose()?;
    TsSet::new(&times, panels.as_deref(), 1.0)
        .map_err(|e| StataError::new(e.r_code() as i32, e.to_string()))
}

fn factor_inputs(
    command: &Command,
    state: &DataState,
    depvar: &str,
    spec: &str,
) -> Result<Inputs, StataError> {
    let fv_error = |e: crate::FvError| StataError::new(e.r_code() as i32, e.to_string());
    let mut terms = parse_terms(spec).map_err(fv_error)?;
    let selected = selected_rows(command, &state.data)?;
    let y: Vec<f64> = nan_filled(numeric_column(&state.data, depvar)?)
        .into_iter()
        .zip(&selected)
        .map(|(v, &keep)| if keep { v } else { f64::NAN })
        .collect();
    let mut vars = HashMap::from([(DEPVAR_KEY.to_string(), y)]);
    let mut uses_ts = false;
    for factor in terms.iter().flatten() {
        uses_ts |= !factor.ts.is_empty();
        if !vars.contains_key(&factor.var) {
            let column = numeric_column(&state.data, &factor.var)?;
            vars.insert(factor.var.clone(), nan_filled(column));
        }
    }
    terms.insert(
        0,
        vec![Factor {
            var: DEPVAR_KEY.to_string(),
            kind: Kind::Continuous,
            ts: Vec::new(),
        }],
    );
    let ts = if uses_ts {
        Some(time_set(state)?)
    } else {
        None
    };
    let design = expand(&terms, &vars, ts.as_ref()).map_err(fv_error)?;
    let mut columns = design.columns.into_iter();
    let y = columns.next().map(|c| c.values).unwrap_or_default();
    let (names, x) = columns
        .filter(|c| !c.base)
        .map(|c| (c.name, c.values))
        .unzip();
    Ok(Inputs {
        depvar: depvar.to_string(),
        y,
        x,
        names,
    })
}

fn plain_inputs(command: &Command, state: &DataState) -> Result<Inputs, StataError> {
    let names = resolve_names(&command.arguments, &state.data)?;
    let columns = names
        .iter()
        .map(|name| numeric_column(&state.data, name))
        .collect::<Result<Vec<_>, _>>()?;
    let selected = selected_rows(command, &state.data)?;
    let (y, x) = sample(&columns, &selected);
    Ok(Inputs {
        depvar: names[0].clone(),
        y,
        x,
        names: names[1..].to_vec(),
    })
}

fn inputs(command: &Command, state: &DataState) -> Result<Inputs, StataError> {
    let arguments = command.arguments.trim();
    match arguments.split_once(char::is_whitespace) {
        Some((depvar, spec)) if spec.contains(['.', '#']) => {
            factor_inputs(command, state, depvar, spec.trim())
        }
        _ => plain_inputs(command, state),
    }
}

struct Regress;

impl StataCommand<DataState> for Regress {
    fn name(&self) -> &'static str {
        "regress"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "depvar indepvars [if] [in] [, noconstant level(#)]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        if command.weight.is_some() {
            return Err(StataError::new(101, "weights not allowed"));
        }
        let options = parse_options(command)?;
        if command.arguments.trim().is_empty() {
            return Err(StataError::new(100, "varlist required"));
        }
        let Inputs {
            depvar,
            y,
            x,
            names: mut coefficient_names,
        } = inputs(command, state)?;
        let fit = ols(&y, &x, options.constant).map_err(estimate_error)?;
        if options.constant {
            coefficient_names.push("_cons".to_string());
        }
        if !context.quiet {
            for (name, _) in coefficient_names
                .iter()
                .zip(&fit.omitted)
                .filter(|(_, o)| **o)
            {
                state.print(&format!("note: {name} omitted because of collinearity"));
            }
            let table = coefficient_table(&fit, &depvar, &coefficient_names, options.level);
            state.print(&header(&fit));
            state.print("");
            state.print(&table);
        }
        let store = EStore::from_ols(&fit, &depvar, coefficient_names);
        state.estimates = Some(Box::new(store));
        Ok(())
    }
}
