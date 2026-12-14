use opendo_commands::{
    eval_error, resolve_names, selected_rows, DataState, Registry, StataCommand,
};
use opendo_data::Dataset;
use opendo_eval::{evaluate, Column};
use opendo_lang::{parse_expression, Command, Context, StataError};

use std::collections::HashMap;

use crate::binary::{bad_option, cluster_ids, vce_option, VceChoice};
use crate::dist::f_upper_tail;
use crate::ols::ols_saturated;
use crate::post::install;
use crate::table::{
    fit_g, fit_g_width, fixed, scientific_digits, table_body, table_head, NAME_WIDTH,
};
use crate::tsset::{Tsset, PANEL_CHAR, TIME_CHAR};
use crate::{
    coefficient_table, expand, parse_terms, wls, EStore, EstimateError, Factor, Kind, OlsFit,
    TsSet, Vce, WeightKind, WlsFit,
};

pub fn register_regress(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Regress));
    registry.register(Box::new(Tsset));
}

struct Options {
    constant: bool,
    level: f64,
    vce: VceChoice,
}

fn parse_options(command: &Command) -> Result<Options, StataError> {
    let mut options = Options {
        constant: true,
        level: 95.0,
        vce: VceChoice::Oim,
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
        } else if let Some(vce) =
            vce_option(name, option.argument.as_deref().unwrap_or("").trim(), "ols")?
        {
            options.vce = vce;
        } else {
            return Err(bad_option(name));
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

pub(crate) fn sample_mask(columns: &[Vec<Option<f64>>], selected: &[bool]) -> Vec<bool> {
    (0..selected.len())
        .map(|row| selected[row] && columns.iter().all(|c| c[row].is_some()))
        .collect()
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

struct Summary {
    n: usize,
    mss: f64,
    rss: f64,
    df_m: usize,
    df_r: usize,
    r2: f64,
    r2_a: f64,
    f: f64,
    rmse: f64,
}

impl From<&OlsFit> for Summary {
    fn from(fit: &OlsFit) -> Self {
        Summary {
            n: fit.n,
            mss: fit.mss,
            rss: fit.rss,
            df_m: fit.df_m,
            df_r: fit.df_r,
            r2: fit.r2,
            r2_a: fit.r2_a,
            f: fit.f,
            rmse: fit.rmse,
        }
    }
}

impl From<&WlsFit> for Summary {
    fn from(fit: &WlsFit) -> Self {
        Summary {
            n: fit.n_eff.round() as usize,
            mss: fit.mss,
            rss: fit.rss,
            df_m: fit.df_m,
            df_r: fit.df_r,
            r2: fit.r2,
            r2_a: fit.r2_a,
            f: fit.f,
            rmse: fit.rmse,
        }
    }
}

fn robust_header(fit: &Summary) -> String {
    let p = f_upper_tail(fit.f, fit.df_m as f64, fit.df_r as f64);
    let right = [
        format!("Number of obs ={:>8}", fit.n),
        format!("F({:>3},{:>6}) ={:>8}", fit.df_m, fit.df_r, fixed(fit.f, 2)),
        format!("Prob > F      ={:>8}", fixed(p, 4)),
        format!("R-squared     ={:>8}", fixed(fit.r2, 4)),
        format!("Root MSE      ={:>8}", fit_g(fit.rmse, 5)),
    ];
    right
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let left = if i == 0 { "Linear regression" } else { "" };
            format!("{left:<55}{line}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn header(fit: &Summary) -> String {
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
        format!("F({:>3},{:>6}) ={:>8}", fit.df_m, fit.df_r, fixed(fit.f, 2)),
        format!("Prob > F      ={:>8}", fixed(p, 4)),
        format!("R-squared     ={:>8}", fixed(fit.r2, 4)),
        format!("Adj R-squared ={:>8}", fixed(fit.r2_a, 4)),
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

pub(crate) const LAYOUT_KEY: &str = "_layout";

pub(crate) fn layout_text(mut layout: Vec<String>, constant: bool) -> String {
    if constant {
        layout.push("_cons".to_string());
    }
    layout.join(" ")
}

const DEPVAR_KEY: &str = "y sample";

pub(crate) struct Inputs {
    pub(crate) depvar: String,
    pub(crate) y: Vec<f64>,
    pub(crate) x: Vec<Vec<f64>>,
    pub(crate) names: Vec<String>,
    pub(crate) layout: Vec<String>,
    pub(crate) mask: Vec<bool>,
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
    extras: &[String],
) -> Result<(Inputs, Vec<Vec<f64>>), StataError> {
    let fv_error = |e: crate::FvError| StataError::new(e.r_code() as i32, e.to_string());
    let mut terms = parse_terms(spec).map_err(fv_error)?;
    let selected = selected_rows(command, &state.data)?;
    let y: Vec<f64> = nan_filled(numeric_column(&state.data, depvar)?)
        .into_iter()
        .zip(&selected)
        .map(|(v, &keep)| if keep { v } else { f64::NAN })
        .collect();
    let continuous = |var: &String| {
        vec![Factor {
            var: var.clone(),
            kind: Kind::Continuous,
            ts: Vec::new(),
        }]
    };
    terms.splice(0..0, extras.iter().map(continuous));
    let mut vars = HashMap::from([(DEPVAR_KEY.to_string(), y)]);
    let mut mask = vec![true; selected.len()];
    let mut uses_ts = false;
    for factor in terms.iter().flatten() {
        uses_ts |= !factor.ts.is_empty();
        if !vars.contains_key(&factor.var) {
            let column = numeric_column(&state.data, &factor.var)?;
            vars.insert(factor.var.clone(), nan_filled(column));
        }
    }
    for column in vars.values() {
        for (flag, value) in mask.iter_mut().zip(column) {
            *flag &= !value.is_nan();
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
    let extra_columns = columns
        .by_ref()
        .take(extras.len())
        .map(|c| c.values)
        .collect();
    let columns: Vec<_> = columns.collect();
    let layout = columns.iter().map(|c| c.name.clone()).collect();
    let (names, x) = columns
        .into_iter()
        .filter(|c| !c.base)
        .map(|c| (c.name, c.values))
        .unzip();
    let inputs = Inputs {
        depvar: depvar.to_string(),
        y,
        x,
        names,
        layout,
        mask,
    };
    Ok((inputs, extra_columns))
}

fn plain_inputs(
    command: &Command,
    state: &DataState,
    extras: &[String],
) -> Result<(Inputs, Vec<Vec<f64>>), StataError> {
    let names = resolve_names(&command.arguments, &state.data)?;
    let columns = names
        .iter()
        .chain(extras)
        .map(|name| numeric_column(&state.data, name))
        .collect::<Result<Vec<_>, _>>()?;
    let selected = selected_rows(command, &state.data)?;
    let (y, mut x) = sample(&columns, &selected);
    let mask = sample_mask(&columns, &selected);
    let extra_columns = x.split_off(x.len() - extras.len());
    let inputs = Inputs {
        depvar: names[0].clone(),
        y,
        x,
        names: names[1..].to_vec(),
        layout: names[1..].to_vec(),
        mask,
    };
    Ok((inputs, extra_columns))
}

pub(crate) fn inputs(
    command: &Command,
    state: &DataState,
    extras: &[String],
) -> Result<(Inputs, Vec<Vec<f64>>), StataError> {
    let arguments = command.arguments.trim();
    match arguments.split_once(char::is_whitespace) {
        Some((depvar, spec)) if spec.contains(['.', '#']) => {
            factor_inputs(command, state, depvar, spec.trim(), extras)
        }
        _ => plain_inputs(command, state, extras),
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
        "depvar indepvars [if] [in] [weight] [, noconstant level(#) vce(ols|robust|cluster clustvar)]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        let weight = weight_choice(
            command,
            &[
                WeightKind::Frequency,
                WeightKind::Analytic,
                WeightKind::Probability,
            ],
        )?;
        let options = parse_options(command)?;
        if command.arguments.trim().is_empty() {
            return Err(StataError::new(100, "varlist required"));
        }
        if weight.is_some() || options.vce != VceChoice::Oim {
            return run_weighted(command, state, context, &options, weight);
        }
        let (
            Inputs {
                depvar,
                y,
                x,
                names: mut coefficient_names,
                layout,
                mask,
            },
            _,
        ) = inputs(command, state, &[])?;
        let fit = ols_saturated(&y, &x, options.constant).map_err(estimate_error)?;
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
            state.print(&header(&Summary::from(&fit)));
            state.print("");
            state.print(&table);
        }
        let mut store = EStore::from_ols(&fit, &depvar, coefficient_names);
        store.macros.insert(
            LAYOUT_KEY.to_string(),
            layout_text(layout, options.constant),
        );
        install(state, store, mask);
        Ok(())
    }
}

pub(crate) fn single_variable(state: &DataState, text: &str) -> Result<String, StataError> {
    match resolve_names(text, &state.data)?.as_slice() {
        [name] => Ok(name.clone()),
        _ => Err(StataError::new(198, "too many variables specified")),
    }
}

fn run_weighted(
    command: &Command,
    state: &mut DataState,
    context: Context,
    options: &Options,
    weight: Option<(WeightKind, String)>,
) -> Result<(), StataError> {
    let mut extras = Vec::new();
    if let Some((_, exp)) = &weight {
        extras.push(exp.clone());
    }
    let cluster_var = match &options.vce {
        VceChoice::Cluster(text) => Some(single_variable(state, text)?),
        _ => None,
    };
    extras.extend(cluster_var.clone());
    let (
        Inputs {
            depvar,
            y,
            x,
            names: mut coefficient_names,
            layout,
            mask,
        },
        mut extra_columns,
    ) = inputs(command, state, &extras)?;
    let ids = cluster_var.as_ref().and_then(|_| extra_columns.pop());
    let ids = ids.map(|values| cluster_ids(&values));
    let weight_values = weight.as_ref().and_then(|_| extra_columns.pop());
    let weights = weight
        .as_ref()
        .zip(weight_values.as_deref())
        .map(|((kind, _), values)| (*kind, values));
    let probability = matches!(weight, Some((WeightKind::Probability, _)));
    let vce = match (&ids, &options.vce) {
        (Some(ids), _) => Vce::Cluster(ids),
        (None, VceChoice::Robust) => Vce::Robust,
        (None, _) if probability => Vce::Robust,
        _ => Vce::Ols,
    };
    let fit = wls(&y, &x, options.constant, weights, vce).map_err(estimate_error)?;
    if options.constant {
        coefficient_names.push("_cons".to_string());
    }
    let robust = vce != Vce::Ols;
    if !context.quiet {
        for (name, _) in coefficient_names
            .iter()
            .zip(&fit.omitted)
            .filter(|(_, o)| **o)
        {
            state.print(&format!("note: {name} omitted because of collinearity"));
        }
        if let (Some((kind, _)), Some(values)) = (&weight, &weight_values) {
            if *kind != WeightKind::Frequency {
                let total: f64 = values.iter().sum();
                state.print(&format!(
                    "(sum of wgt is {:>12})",
                    scientific_digits(total, 4)
                ));
                state.print("");
            }
        }
        let summary = Summary::from(&fit);
        state.print(&if robust {
            robust_header(&summary)
        } else {
            header(&summary)
        });
        state.print("");
        let mut head = table_head(&depvar, options.level, 't');
        if robust {
            head.insert(1, format!("{:>NAME_WIDTH$} |               Robust", ""));
        }
        if let (Some(var), Some(g)) = (&cluster_var, fit.n_clust) {
            state.print(&format!(
                "{:>78}",
                format!("(Std. Err. adjusted for {g} clusters in {var})")
            ));
        }
        state.print(&table_body(
            head,
            &fit.b,
            &fit.v,
            &fit.omitted,
            fit.df_r,
            &coefficient_names,
            options.level,
        ));
    }
    let mut store = wls_store(&fit, &depvar, coefficient_names, vce, cluster_var);
    store.macros.insert(
        LAYOUT_KEY.to_string(),
        layout_text(layout, options.constant),
    );
    if let Some((kind, exp)) = &weight {
        store
            .macros
            .insert("wtype".into(), weight_word(*kind).into());
        store.macros.insert("wexp".into(), format!("= {exp}"));
    }
    install(state, store, mask);
    Ok(())
}

fn wls_store(
    fit: &WlsFit,
    depvar: &str,
    names: Vec<String>,
    vce: Vce,
    cluster_var: Option<String>,
) -> EStore {
    let mut scalars: std::collections::BTreeMap<String, f64> = [
        ("N", fit.n_eff),
        ("df_m", fit.df_m as f64),
        ("df_r", fit.df_r as f64),
        ("mss", fit.mss),
        ("rss", fit.rss),
        ("r2", fit.r2),
        ("r2_a", fit.r2_a),
        ("F", fit.f),
        ("rmse", fit.rmse),
        ("p", fit.f_p),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    if let Some(g) = fit.n_clust {
        scalars.insert("N_clust".to_string(), g as f64);
    }
    let (vce_name, vce_type) = match vce {
        Vce::Ols => ("ols", ""),
        Vce::Robust => ("robust", "Robust"),
        Vce::Cluster(_) => ("cluster", "Robust"),
    };
    let mut macros: std::collections::BTreeMap<String, String> = [
        ("cmd", "regress"),
        ("depvar", depvar),
        ("vce", vce_name),
        ("vcetype", vce_type),
        ("title", "Linear regression"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    if let Some(var) = cluster_var {
        macros.insert("clustvar".to_string(), var);
    }
    EStore {
        scalars,
        macros,
        b: fit.b.clone(),
        v: fit.v.clone(),
        names,
        sample: Vec::new(),
    }
}
