use std::collections::HashMap;

use opendo_commands::{DataState, Matrix, StataCommand, Value};
use opendo_lang::{Command, Context, StataError};

use crate::dist::normal_density;
use crate::dist::{normal_two_sided_p, t_two_sided_p};
use crate::fvdisplay::{label_cell, layout, Line};
use crate::linear::quadratic;
use crate::post::{current, install, variable_values};
use crate::regress::LAYOUT_KEY;
use crate::table::{critical_value, estimate_line, fit_g9, rule, NAME_WIDTH};
use crate::{EStore, Link};

pub(crate) struct Margins;

#[derive(Clone, PartialEq)]
enum Part {
    Continuous(String),
    Level(i64, String),
}

impl Part {
    fn key(&self) -> String {
        match self {
            Part::Continuous(var) => var.clone(),
            Part::Level(level, var) => format!("{level}.{var}"),
        }
    }
}

struct Factor {
    var: String,
    levels: Vec<i64>,
    base: Option<i64>,
}

enum Target {
    Continuous(String),
    Level(usize, i64),
}

type Row = HashMap<String, f64>;

struct Model {
    columns: Vec<Vec<Part>>,
    continuous: Vec<String>,
    factors: Vec<Factor>,
}

struct Options {
    dydx: String,
    atmeans: bool,
    post: bool,
    level: f64,
    predict: Option<String>,
}

fn unsupported(text: &str) -> StataError {
    StataError::new(198, format!("margins does not support {text}"))
}

fn parse_part(text: &str) -> Result<(Part, bool), StataError> {
    let Some((head, var)) = text.split_once('.') else {
        return Ok((Part::Continuous(text.to_string()), false));
    };
    if var.contains('.') {
        return Err(unsupported(text));
    }
    if head == "c" {
        return Ok((Part::Continuous(var.to_string()), false));
    }
    let digits = head.trim_end_matches(['b', 'o']);
    let level = digits.parse::<i64>().map_err(|_| unsupported(text))?;
    Ok((Part::Level(level, var.to_string()), head.ends_with('b')))
}

fn parse_column(name: &str) -> Result<Vec<(Part, bool)>, StataError> {
    if name == "_cons" {
        return Ok(Vec::new());
    }
    name.split('#').map(parse_part).collect()
}

fn model_of(store: &EStore) -> Result<Model, StataError> {
    let columns = store
        .names
        .iter()
        .map(|name| Ok(parse_column(name)?.into_iter().map(|(p, _)| p).collect()))
        .collect::<Result<Vec<Vec<Part>>, StataError>>()?;
    let layout_names: Vec<String> = match store.macros.get(LAYOUT_KEY) {
        Some(text) => text.split_whitespace().map(str::to_string).collect(),
        None => store.names.clone(),
    };
    let mut continuous: Vec<String> = Vec::new();
    let mut factors: Vec<Factor> = Vec::new();
    for name in &layout_names {
        for (part, is_base) in parse_column(name)? {
            match part {
                Part::Continuous(var) if !continuous.contains(&var) => continuous.push(var),
                Part::Continuous(_) => {}
                Part::Level(level, var) => {
                    let index = match factors.iter().position(|f| f.var == var) {
                        Some(index) => index,
                        None => {
                            factors.push(Factor {
                                var,
                                levels: Vec::new(),
                                base: None,
                            });
                            factors.len() - 1
                        }
                    };
                    let factor = &mut factors[index];
                    if !factor.levels.contains(&level) {
                        factor.levels.push(level);
                    }
                    if is_base {
                        factor.base = Some(level);
                    }
                }
            }
        }
    }
    for factor in &mut factors {
        factor.levels.sort_unstable();
        factor.base = factor.base.or(factor.levels.first().copied());
    }
    Ok(Model {
        columns,
        continuous,
        factors,
    })
}

fn value(parts: &[Part], row: &Row) -> f64 {
    parts
        .iter()
        .map(|part| row.get(&part.key()).copied().unwrap_or(f64::NAN))
        .product()
}

fn derivative(parts: &[Part], var: &str, row: &Row) -> f64 {
    let target = Part::Continuous(var.to_string());
    (0..parts.len())
        .filter(|&k| parts[k] == target)
        .map(|k| {
            parts
                .iter()
                .enumerate()
                .filter(|&(i, _)| i != k)
                .map(|(_, part)| row.get(&part.key()).copied().unwrap_or(f64::NAN))
                .product::<f64>()
        })
        .sum()
}

fn set_level(row: &Row, factor: &Factor, level: i64) -> Row {
    let mut row = row.clone();
    for &l in &factor.levels {
        row.insert(format!("{l}.{}", factor.var), f64::from(l == level));
    }
    row
}

#[derive(Clone, Copy)]
enum Prediction {
    Linear,
    Probability(Link),
}

impl Prediction {
    fn value(self, xb: f64) -> f64 {
        match self {
            Prediction::Linear => xb,
            Prediction::Probability(link) => link.probability(xb),
        }
    }

    fn slope(self, xb: f64) -> f64 {
        match self {
            Prediction::Linear => 1.0,
            Prediction::Probability(Link::Logit) => {
                let p = Link::Logit.probability(xb);
                p * (1.0 - p)
            }
            Prediction::Probability(Link::Probit) => normal_density(xb),
        }
    }

    fn curvature(self, xb: f64) -> f64 {
        match self {
            Prediction::Linear => 0.0,
            Prediction::Probability(Link::Logit) => {
                let p = Link::Logit.probability(xb);
                p * (1.0 - p) * (1.0 - 2.0 * p)
            }
            Prediction::Probability(Link::Probit) => -xb * normal_density(xb),
        }
    }
}

fn index(model: &Model, b: &[f64], row: &Row) -> f64 {
    model
        .columns
        .iter()
        .zip(b)
        .map(|(parts, b)| b * value(parts, row))
        .sum()
}

fn effect_at(
    model: &Model,
    prediction: Prediction,
    b: &[f64],
    target: &Target,
    row: &Row,
) -> (f64, Vec<f64>) {
    match target {
        Target::Continuous(var) => {
            let xb = index(model, b, row);
            let d: Vec<f64> = model
                .columns
                .iter()
                .map(|parts| derivative(parts, var, row))
                .collect();
            let s: f64 = d.iter().zip(b).map(|(d, b)| d * b).sum();
            let (slope, curvature) = (prediction.slope(xb), prediction.curvature(xb));
            let gradient = model
                .columns
                .iter()
                .zip(&d)
                .map(|(parts, d)| curvature * s * value(parts, row) + slope * d)
                .collect();
            (slope * s, gradient)
        }
        Target::Level(factor_index, level) => {
            let factor = &model.factors[*factor_index];
            let at = set_level(row, factor, *level);
            let base = set_level(row, factor, factor.base.unwrap_or_default());
            let (xb_at, xb_base) = (index(model, b, &at), index(model, b, &base));
            let (slope_at, slope_base) = (prediction.slope(xb_at), prediction.slope(xb_base));
            let gradient = model
                .columns
                .iter()
                .map(|parts| slope_at * value(parts, &at) - slope_base * value(parts, &base))
                .collect();
            (
                prediction.value(xb_at) - prediction.value(xb_base),
                gradient,
            )
        }
    }
}

fn averaged_effect(
    model: &Model,
    prediction: Prediction,
    b: &[f64],
    target: &Target,
    rows: &[(Row, f64)],
) -> (f64, Vec<f64>) {
    let total: f64 = rows.iter().map(|(_, w)| w).sum();
    let mut effect = 0.0;
    let mut sum = vec![0.0; model.columns.len()];
    for (row, weight) in rows {
        let (e, gradient) = effect_at(model, prediction, b, target, row);
        effect += weight * e;
        for (s, g) in sum.iter_mut().zip(gradient) {
            *s += weight * g;
        }
    }
    (effect / total, sum.iter().map(|s| s / total).collect())
}

fn mean_row(rows: &[(Row, f64)]) -> Row {
    let total: f64 = rows.iter().map(|(_, w)| w).sum();
    let mut mean = Row::new();
    for (row, weight) in rows {
        for (key, value) in row {
            *mean.entry(key.clone()).or_insert(0.0) += weight * value / total;
        }
    }
    mean
}

fn sample_rows(
    state: &DataState,
    store: &EStore,
    model: &Model,
) -> Result<Vec<(Row, f64)>, StataError> {
    let mut vars: Vec<(String, Vec<Option<f64>>)> = Vec::new();
    for var in model
        .continuous
        .iter()
        .chain(model.factors.iter().map(|f| &f.var))
    {
        vars.push((var.clone(), variable_values(state, var)?));
    }
    let weights = match store.macros.get("wexp") {
        Some(exp) => Some(variable_values(state, exp.trim_start_matches(['=', ' ']))?),
        None => None,
    };
    let n = state.data.n_obs();
    let mask = state.data.estimation_sample().unwrap_or(&[]);
    let mut rows = Vec::new();
    for i in (0..n).filter(|&i| mask.get(i).copied().unwrap_or(false)) {
        let weight = match &weights {
            Some(w) => w[i].unwrap_or(0.0),
            None => 1.0,
        };
        let mut row = Row::new();
        for (var, values) in &vars {
            row.insert(var.clone(), values[i].unwrap_or(f64::NAN));
        }
        for factor in &model.factors {
            let observed = row.get(&factor.var).copied().unwrap_or(f64::NAN);
            for &l in &factor.levels {
                row.insert(
                    format!("{l}.{}", factor.var),
                    f64::from(observed == l as f64),
                );
            }
        }
        rows.push((row, weight));
    }
    if rows.is_empty() {
        return Err(StataError::new(2000, "no observations"));
    }
    Ok(rows)
}

fn targets(model: &Model, spec: &str) -> Result<Vec<(String, Target)>, StataError> {
    let words: Vec<&str> = spec.split_whitespace().collect();
    let all = matches!(words.as_slice(), ["*"] | ["_all"]);
    let wanted = |var: &str| {
        all || words
            .iter()
            .any(|w| w.strip_prefix("i.").or(w.strip_prefix("c.")).unwrap_or(w) == var)
    };
    for word in words.iter().filter(|_| !all) {
        let var = word
            .strip_prefix("i.")
            .or(word.strip_prefix("c."))
            .unwrap_or(word);
        let known =
            model.continuous.iter().any(|c| c == var) || model.factors.iter().any(|f| f.var == var);
        if !known {
            return Err(StataError::new(
                322,
                format!("variable {var} not found in list of covariates"),
            ));
        }
    }
    let mut out = Vec::new();
    for var in model.continuous.iter().filter(|v| wanted(v)) {
        out.push((var.clone(), Target::Continuous(var.clone())));
    }
    for (index, factor) in model.factors.iter().enumerate() {
        if !wanted(&factor.var) {
            continue;
        }
        for &level in &factor.levels {
            let marker = if Some(level) == factor.base { "b" } else { "" };
            out.push((
                format!("{level}{marker}.{}", factor.var),
                Target::Level(index, level),
            ));
        }
    }
    Ok(out)
}

fn parse_options(command: &Command) -> Result<Options, StataError> {
    let mut options = Options {
        dydx: String::new(),
        atmeans: false,
        post: false,
        level: 95.0,
        predict: None,
    };
    for option in &command.options {
        let name = option.name.as_str();
        match name {
            "dydx" => options.dydx = option.argument.clone().unwrap_or_default(),
            "atmeans" => options.atmeans = true,
            "post" => options.post = true,
            "predict" => options.predict = Some(option.argument.clone().unwrap_or_default()),
            _ if name.len() >= 3 && "level".starts_with(name) => {
                options.level = option
                    .argument
                    .as_deref()
                    .and_then(|text| text.trim().parse::<f64>().ok())
                    .filter(|level| (10.0..=99.99).contains(level))
                    .ok_or_else(|| StataError::new(198, "level() must be between 10 and 99.99"))?;
            }
            _ => return Err(StataError::new(198, format!("option {name} not allowed"))),
        }
    }
    if options.dydx.trim().is_empty() {
        return Err(StataError::new(198, "margins requires option dydx()"));
    }
    Ok(options)
}

struct Effects {
    names: Vec<String>,
    b: Vec<f64>,
    v: Vec<Vec<f64>>,
}

fn effects(
    store: &EStore,
    model: &Model,
    prediction: Prediction,
    targets: &[(String, Target)],
    rows: &[(Row, f64)],
) -> Effects {
    let (b, gradients): (Vec<f64>, Vec<Vec<f64>>) = targets
        .iter()
        .map(|(_, target)| averaged_effect(model, prediction, &store.b, target, rows))
        .unzip();
    Effects {
        names: targets.iter().map(|(name, _)| name.clone()).collect(),
        b,
        v: quadratic(&gradients, &store.v),
    }
}

fn prediction_of(store: &EStore, requested: Option<&str>) -> Result<Prediction, StataError> {
    let link = match store.macros.get("cmd").map(String::as_str) {
        Some("regress") => None,
        Some("logit") => Some(Link::Logit),
        Some("probit") => Some(Link::Probit),
        _ => {
            return Err(StataError::new(
                322,
                "margins is only implemented after regress, logit and probit",
            ))
        }
    };
    match (requested.map(str::trim), link) {
        (Some("xb"), _) | (None | Some(""), None) => Ok(Prediction::Linear),
        (None | Some("" | "pr"), Some(link)) => Ok(Prediction::Probability(link)),
        (Some(other), _) => Err(StataError::new(
            198,
            format!("predict({other}) not allowed"),
        )),
    }
}

fn expression(store: &EStore, prediction: Prediction, requested: Option<&str>) -> String {
    let depvar = store.macros.get("depvar").map_or("", String::as_str);
    let binary = matches!(prediction, Prediction::Probability(_));
    match (prediction, requested.map(str::trim)) {
        (Prediction::Linear, Some("xb"))
            if store.macros.get("cmd").map(String::as_str) == Some("logit") =>
        {
            "Linear prediction (log odds), predict(xb)".to_string()
        }
        (Prediction::Linear, Some("xb"))
            if store.macros.get("cmd").map(String::as_str) != Some("regress") =>
        {
            "Linear prediction (xb), predict(xb)".to_string()
        }
        (Prediction::Linear, _) => "Linear prediction, predict()".to_string(),
        (_, Some("pr")) if binary => format!("Pr({depvar}), predict(pr)"),
        _ => format!("Pr({depvar}), predict()"),
    }
}

fn is_base(name: &str) -> bool {
    name.split_once('.')
        .is_some_and(|(head, _)| head.ends_with('b'))
}

fn header(
    store: &EStore,
    expression: &str,
    effects: &Effects,
    atmeans: bool,
    at: &Row,
    model: &Model,
) -> Vec<String> {
    let title = if atmeans {
        "Conditional marginal effects"
    } else {
        "Average marginal effects"
    };
    let n = store.scalars.get("N").copied().unwrap_or(f64::NAN);
    let vce = match (
        store.macros.get("vcetype").map(String::as_str),
        store.macros.get("vce").map(String::as_str),
    ) {
        (Some(kind), _) if !kind.is_empty() => kind.to_string(),
        (_, Some("oim")) => "OIM".to_string(),
        (_, Some("robust" | "cluster")) => "Robust".to_string(),
        _ => "OLS".to_string(),
    };
    let wrt: Vec<&str> = effects
        .names
        .iter()
        .filter(|name| !is_base(name))
        .map(String::as_str)
        .collect();
    let mut lines = vec![
        format!("{title:<50}Number of obs   ={:>11}", fit_g9(n)),
        format!("Model VCE    : {vce}"),
        String::new(),
        format!("Expression   : {expression}"),
        format!("dy/dx w.r.t. : {}", wrt.join(" ")),
    ];
    if atmeans {
        let keys = model.continuous.iter().cloned().chain(
            model
                .factors
                .iter()
                .flat_map(|f| f.levels.iter().map(move |l| format!("{l}.{}", f.var))),
        );
        for (index, key) in keys.enumerate() {
            let lead = if index == 0 { "at           :" } else { "" };
            let value = at.get(&key).copied().unwrap_or(f64::NAN);
            lines.push(format!(
                "{lead:<14} {key:<15} ={:>12} (mean)",
                fit_g9(value)
            ));
        }
    }
    lines
}

fn residual_df(store: &EStore) -> f64 {
    store.scalars.get("df_r").copied().unwrap_or(f64::NAN)
}

fn table(effects: &Effects, level: f64, df: f64) -> Vec<String> {
    let crit = critical_value(level, df);
    let statistic = if df.is_nan() { 'z' } else { 't' };
    let mut lines = vec![
        rule(),
        format!("{:>NAME_WIDTH$} |            Delta-method", ""),
        format!(
            "{:>NAME_WIDTH$} |      dy/dx   Std. Err.      {statistic}    P>|{statistic}|     [{level}% Conf. Interval]",
            ""
        ),
        format!("{}+{}", "-".repeat(NAME_WIDTH + 1), "-".repeat(64)),
    ];
    let shown: Vec<usize> = (0..effects.names.len())
        .filter(|&i| !is_base(&effects.names[i]))
        .collect();
    let names: Vec<String> = shown.iter().map(|&i| effects.names[i].clone()).collect();
    for line in layout(&names) {
        match line {
            Line::Separator => lines.push(label_cell("")),
            Line::Header(text) => lines.push(label_cell(&text)),
            Line::Row { index, label } => {
                let i = shown[index];
                let se = effects.v[i][i].sqrt();
                lines.push(estimate_line(
                    &label_cell(&label),
                    effects.b[i],
                    se,
                    df,
                    crit,
                ));
            }
        }
    }
    lines.push(rule());
    if effects.names.iter().any(|name| is_base(name)) {
        lines.push(
            "Note: dy/dx for factor levels is the discrete change from the base level.".to_string(),
        );
    }
    lines
}

fn named(
    rows: usize,
    cols: usize,
    cells: Vec<f64>,
    row_names: Vec<String>,
    col_names: Vec<String>,
) -> Matrix {
    Matrix {
        rows,
        cols,
        cells,
        row_names,
        col_names,
    }
}

fn result_table(effects: &Effects, level: f64, df: f64) -> Matrix {
    let crit = critical_value(level, df);
    let k = effects.names.len();
    let statistic = if df.is_nan() { "z" } else { "t" };
    let row_names = [
        "b", "se", statistic, "pvalue", "ll", "ul", "df", "crit", "eform",
    ];
    let column = |i: usize| -> [f64; 9] {
        let b = effects.b[i];
        let se = effects.v[i][i].sqrt();
        let missing = se == 0.0;
        let z = if missing { f64::NAN } else { b / se };
        let p = if missing {
            f64::NAN
        } else {
            two_sided_p(z, df)
        };
        let (ll, ul) = if missing {
            (f64::NAN, f64::NAN)
        } else {
            (b - crit * se, b + crit * se)
        };
        [
            b,
            if missing { f64::NAN } else { se },
            z,
            p,
            ll,
            ul,
            df,
            crit,
            0.0,
        ]
    };
    let columns: Vec<[f64; 9]> = (0..k).map(column).collect();
    let cells = (0..9)
        .flat_map(|r| columns.iter().map(move |c| c[r]))
        .collect();
    named(
        9,
        k,
        cells,
        row_names.iter().map(|s| s.to_string()).collect(),
        effects.names.clone(),
    )
}

fn two_sided_p(statistic: f64, df: f64) -> f64 {
    if df.is_nan() {
        normal_two_sided_p(statistic)
    } else {
        t_two_sided_p(statistic, df)
    }
}

fn store_results(state: &mut DataState, effects: &Effects, level: f64, n: f64, df: f64) {
    let k = effects.names.len();
    let names = effects.names.clone();
    let r = &mut state.results.r;
    r.clear();
    r.set_scalar("N", Value::number(n));
    r.set_scalar("level", Value::number(level));
    r.matrices.push((
        "b".to_string(),
        named(
            1,
            k,
            effects.b.clone(),
            vec!["y1".to_string()],
            names.clone(),
        ),
    ));
    r.matrices.push((
        "V".to_string(),
        named(k, k, effects.v.concat(), names.clone(), names),
    ));
    r.matrices
        .push(("table".to_string(), result_table(effects, level, df)));
}

fn layout_names(effects: &Effects) -> String {
    effects
        .names
        .iter()
        .map(|name| match name.split_once('.') {
            Some((head, rest)) if is_base(name) => format!("{}.{rest}", head.trim_end_matches('b')),
            _ => name.clone(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn posted(store: &EStore, effects: &Effects, atmeans: bool) -> EStore {
    let keep: Vec<usize> = (0..effects.names.len())
        .filter(|&i| !is_base(&effects.names[i]))
        .collect();
    let title = if atmeans {
        "Conditional marginal effects"
    } else {
        "Average marginal effects"
    };
    let mut posted = EStore {
        names: keep.iter().map(|&i| effects.names[i].clone()).collect(),
        b: keep.iter().map(|&i| effects.b[i]).collect(),
        v: keep
            .iter()
            .map(|&i| keep.iter().map(|&j| effects.v[i][j]).collect())
            .collect(),
        ..EStore::default()
    };
    for key in ["N", "df_r"] {
        if let Some(&value) = store.scalars.get(key) {
            posted.scalars.insert(key.to_string(), value);
        }
    }
    for (key, value) in [
        ("cmd", "margins"),
        ("title", title),
        (LAYOUT_KEY, &layout_names(effects)),
    ] {
        posted.macros.insert(key.to_string(), value.to_string());
    }
    posted
}

impl StataCommand<DataState> for Margins {
    fn name(&self) -> &'static str {
        "margins"
    }
    fn min_abbrev(&self) -> usize {
        7
    }
    fn syntax(&self) -> &'static str {
        ", dydx(varlist|*) [predict(xb|pr) atmeans post level(#)]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        if !command.arguments.trim().is_empty()
            || command.if_exp.is_some()
            || command.in_range.is_some()
            || command.weight.is_some()
        {
            return Err(unsupported("marginlist or if/in"));
        }
        let options = parse_options(command)?;
        let store = current(state)?.clone();
        let prediction = prediction_of(&store, options.predict.as_deref())?;
        let model = model_of(&store)?;
        let targets = targets(&model, &options.dydx)?;
        let rows = sample_rows(state, &store, &model)?;
        let at = mean_row(&rows);
        let effects = if options.atmeans {
            effects(&store, &model, prediction, &targets, &[(at.clone(), 1.0)])
        } else {
            effects(&store, &model, prediction, &targets, &rows)
        };
        if !context.quiet {
            let expression = expression(&store, prediction, options.predict.as_deref());
            let mut lines = header(&store, &expression, &effects, options.atmeans, &at, &model);
            lines.push(String::new());
            lines.extend(table(&effects, options.level, residual_df(&store)));
            lines.iter().for_each(|line| state.print(line));
        }
        let n = store.scalars.get("N").copied().unwrap_or(f64::NAN);
        store_results(state, &effects, options.level, n, residual_df(&store));
        if options.post {
            let mask = state
                .data
                .estimation_sample()
                .map(<[bool]>::to_vec)
                .unwrap_or_default();
            install(state, posted(&store, &effects, options.atmeans), mask);
        }
        Ok(())
    }
}
