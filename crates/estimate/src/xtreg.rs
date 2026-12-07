use std::collections::BTreeMap;

use opendo_commands::{resolve_names, selected_rows, DataState, Registry, StataCommand};
use opendo_lang::{Command, Context, StataError};

use crate::binary::{cluster_ids, vce_option, VceChoice};
use crate::dist::{chi2_upper_tail, f_upper_tail, normal_quantile, normal_two_sided_p};
use crate::post::install;
use crate::regress::{
    estimate_error, numeric_column, sample, sample_mask, weight_choice, weight_word,
};
use crate::table::{fit_g, fit_g9, fit_g_width};
use crate::{
    coefficient_table, fixed_effects, random_effects, EStore, OlsFit, PanelFit, PanelOptions, Vce,
    WeightKind,
};

const PANEL_CHAR: &str = "_TSpanel";
const TIME_CHAR: &str = "_TStvar";

pub fn register_panel(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Xtset));
    registry.register(Box::new(Xtreg));
    registry.register(Box::new(Areg));
}

#[derive(Clone, Copy, PartialEq)]
enum Model {
    Fixed,
    Random,
    Absorb,
}

struct Options {
    model: Model,
    level: f64,
    absorb: Option<String>,
    vce: VceChoice,
}

fn abbrev(name: &str, full: &str, min: usize) -> bool {
    name.len() >= min && full.starts_with(name)
}

fn parse_level(argument: Option<&str>) -> Result<f64, StataError> {
    argument
        .and_then(|text| text.trim().parse::<f64>().ok())
        .filter(|level| (10.0..=99.99).contains(level))
        .ok_or_else(|| StataError::new(198, "level() must be between 10 and 99.99"))
}

fn parse_options(command: &Command, model: Model) -> Result<Options, StataError> {
    let mut options = Options {
        model,
        level: 95.0,
        absorb: None,
        vce: VceChoice::Oim,
    };
    let default_vce = if model == Model::Absorb {
        "ols"
    } else {
        "conventional"
    };
    for option in &command.options {
        let name = option.name.as_str();
        match name {
            "fe" if model != Model::Absorb => options.model = Model::Fixed,
            "re" if model != Model::Absorb => options.model = Model::Random,
            _ if abbrev(name, "level", 1) => {
                options.level = parse_level(option.argument.as_deref())?
            }
            _ if model == Model::Absorb && abbrev(name, "absorb", 1) => {
                options.absorb = option.argument.as_deref().map(|a| a.trim().to_string());
            }
            _ => {
                let argument = option.argument.as_deref().unwrap_or("").trim();
                options.vce = vce_option(name, argument, default_vce)?
                    .ok_or_else(|| StataError::new(198, format!("option {name} not allowed")))?;
            }
        }
    }
    if model == Model::Absorb && options.absorb.as_deref().map_or(true, str::is_empty) {
        return Err(StataError::new(198, "option absorb() required"));
    }
    Ok(options)
}

fn single_variable(text: &str, state: &DataState) -> Result<String, StataError> {
    let names = resolve_names(text, &state.data)?;
    match names.as_slice() {
        [name] => Ok(name.clone()),
        _ => Err(StataError::new(103, "too many variables specified")),
    }
}

struct Xtset;

impl StataCommand<DataState> for Xtset {
    fn name(&self) -> &'static str {
        "xtset"
    }
    fn min_abbrev(&self) -> usize {
        5
    }
    fn syntax(&self) -> &'static str {
        "[panelvar [timevar]]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        if command.arguments.trim().is_empty() {
            let panel = panel_variable(state)?;
            state.print(&format!("       panel variable:  {panel}"));
            return Ok(());
        }
        let names = resolve_names(&command.arguments, &state.data)?;
        if names.len() > 2 {
            return Err(StataError::new(103, "too many variables specified"));
        }
        for name in &names {
            numeric_column(&state.data, name)?;
        }
        state.data.set_char(PANEL_CHAR, names[0].clone());
        state
            .data
            .set_char(TIME_CHAR, names.get(1).cloned().unwrap_or_default());
        match names.get(1) {
            Some(time) => print_panel_summary(state, &names[0], time)?,
            None => state.print(&format!("       panel variable:  {}", names[0])),
        }
        Ok(())
    }
}

fn print_panel_summary(state: &mut DataState, panel: &str, time: &str) -> Result<(), StataError> {
    let ids = numeric_column(&state.data, panel)?;
    let times = numeric_column(&state.data, time)?;
    let mut cells: Vec<(f64, f64)> = ids
        .iter()
        .zip(&times)
        .filter_map(|(i, t)| Some(((*i)?, (*t)?)))
        .collect();
    cells.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut panels: Vec<Vec<f64>> = Vec::new();
    let mut last_id = None;
    for (id, t) in &cells {
        if last_id != Some(*id) {
            panels.push(Vec::new());
            last_id = Some(*id);
        }
        if let Some(panel_times) = panels.last_mut() {
            panel_times.push(*t);
        }
    }
    let balanced = panels.windows(2).all(|w| w[0] == w[1]);
    let first = cells.iter().map(|c| c.1).fold(f64::INFINITY, f64::min);
    let last = cells.iter().map(|c| c.1).fold(f64::NEG_INFINITY, f64::max);
    let balance = if balanced {
        "strongly balanced"
    } else {
        "unbalanced"
    };
    state.print(&format!("       panel variable:  {panel} ({balance})"));
    state.print(&format!(
        "        time variable:  {time}, {first} to {last}"
    ));
    state.print("                delta:  1 unit");
    Ok(())
}

fn panel_variable(state: &DataState) -> Result<String, StataError> {
    state
        .data
        .chars()
        .get(PANEL_CHAR)
        .cloned()
        .ok_or_else(|| StataError::new(459, "panel variable not set; use xtset varname ..."))
}

struct Prepared {
    depvar: String,
    names: Vec<String>,
    group_var: String,
    cluster_var: Option<String>,
    weight: Option<(WeightKind, String)>,
    robust: bool,
    fit: PanelFit,
    mask: Vec<bool>,
}

fn allowed_weights(model: Model) -> &'static [WeightKind] {
    match model {
        Model::Random => &[],
        Model::Fixed | Model::Absorb => &[
            WeightKind::Frequency,
            WeightKind::Analytic,
            WeightKind::Probability,
        ],
    }
}

fn constant_within(keys: &[f64], values: &[f64]) -> bool {
    let mut seen: BTreeMap<u64, u64> = BTreeMap::new();
    keys.iter().zip(values).all(|(key, value)| {
        let value = (value + 0.0).to_bits();
        *seen.entry((key + 0.0).to_bits()).or_insert(value) == value
    })
}

fn effective_cluster(options: &Options, panel: &str, pweighted: bool) -> Option<String> {
    match (&options.vce, options.model) {
        (VceChoice::Cluster(var), _) => Some(var.clone()),
        (VceChoice::Robust, Model::Fixed | Model::Random) => Some(panel.to_string()),
        (VceChoice::Oim, Model::Fixed) if pweighted => Some(panel.to_string()),
        _ => None,
    }
}

fn check_within_panels(
    options: &Options,
    keys: &[f64],
    weights: Option<&Vec<f64>>,
    clusters: Option<&Vec<f64>>,
    group_var: &str,
) -> Result<(), StataError> {
    if options.model == Model::Absorb {
        return Ok(());
    }
    if weights.is_some_and(|w| !constant_within(keys, w)) {
        return Err(StataError::new(
            199,
            format!("weight must be constant within {group_var}"),
        ));
    }
    if clusters.is_some_and(|c| !constant_within(keys, c)) {
        return Err(StataError::new(
            498,
            "panels are not nested within clusters",
        ));
    }
    Ok(())
}

fn prepare(
    command: &Command,
    state: &DataState,
    options: &Options,
) -> Result<Prepared, StataError> {
    let weight = weight_choice(command, allowed_weights(options.model))?;
    if command.arguments.trim().is_empty() {
        return Err(StataError::new(100, "varlist required"));
    }
    let group_var = match &options.absorb {
        Some(text) => single_variable(text, state)?,
        None => panel_variable(state)?,
    };
    let pweighted = matches!(weight, Some((WeightKind::Probability, _)));
    let cluster_var = effective_cluster(options, &group_var, pweighted)
        .map(|text| single_variable(&text, state))
        .transpose()?;
    let names = resolve_names(&command.arguments, &state.data)?;
    let mut columns = names
        .iter()
        .map(|name| numeric_column(&state.data, name))
        .collect::<Result<Vec<_>, _>>()?;
    columns.push(numeric_column(&state.data, &group_var)?);
    if let Some(var) = &cluster_var {
        columns.push(numeric_column(&state.data, var)?);
    }
    if let Some((_, exp)) = &weight {
        columns.push(numeric_column(&state.data, exp)?);
    }
    let selected = selected_rows(command, &state.data)?;
    let (y, mut x) = sample(&columns, &selected);
    let mask = sample_mask(&columns, &selected);
    let weight_values = weight.as_ref().and_then(|_| x.pop());
    let cluster_values = cluster_var.as_ref().and_then(|_| x.pop());
    let keys = x.pop().unwrap_or_default();
    check_within_panels(
        options,
        &keys,
        weight_values.as_ref(),
        cluster_values.as_ref(),
        &group_var,
    )?;
    let ids = cluster_values.as_deref().map(cluster_ids);
    let robust = options.vce != VceChoice::Oim || pweighted;
    let vce = match &ids {
        Some(ids) => Vce::Cluster(ids),
        None if robust => Vce::Robust,
        None => Vce::Ols,
    };
    let weights = weight
        .as_ref()
        .zip(weight_values.as_deref())
        .map(|((kind, _), values)| (*kind, values));
    let fit = match options.model {
        Model::Random => random_effects(&y, &x, &keys, vce),
        Model::Fixed | Model::Absorb => fixed_effects(
            &y,
            &x,
            &keys,
            &PanelOptions {
                weights,
                vce,
                absorbed_dof: options.model == Model::Absorb,
            },
        ),
    }
    .map_err(estimate_error)?;
    let mut coefficient_names = names[1..].to_vec();
    coefficient_names.push("_cons".to_string());
    Ok(Prepared {
        depvar: names[0].clone(),
        names: coefficient_names,
        group_var,
        cluster_var,
        weight,
        robust,
        fit,
        mask,
    })
}

fn areg_r2(fit: &PanelFit) -> (f64, f64) {
    let r2 = 1.0 - fit.rss / fit.tss;
    let r2_a = 1.0 - (1.0 - r2) * (fit.n as f64 - 1.0) / fit.df_r as f64;
    (r2, r2_a)
}

fn as_ols(fit: &PanelFit) -> OlsFit {
    OlsFit {
        n: fit.n,
        has_constant: true,
        b: fit.b.clone(),
        v: fit.v.clone(),
        omitted: fit.omitted.clone(),
        rss: fit.rss,
        mss: fit.tss - fit.rss,
        df_m: fit.df_m,
        df_r: fit.df_r,
        r2: f64::NAN,
        r2_a: f64::NAN,
        f: f_stat(fit),
        rmse: fit.sigma_e,
        ll: f64::NAN,
    }
}

fn f_stat(fit: &PanelFit) -> f64 {
    fit.wald / fit.df_m as f64
}

fn f_p(fit: &PanelFit) -> f64 {
    f_upper_tail(f_stat(fit), fit.df_m as f64, fit.df_r as f64)
}

fn chi2_p(fit: &PanelFit) -> f64 {
    chi2_upper_tail(fit.wald, fit.df_m as f64)
}

fn u_test_p(fit: &PanelFit) -> f64 {
    f_upper_tail(fit.f_u, fit.groups as f64 - 1.0, fit.df_r as f64)
}

fn row(left: String, right: String) -> String {
    format!("{left:<48}{right}")
}

fn xt_header(p: &Prepared, model: Model) -> Vec<String> {
    let fit = &p.fit;
    let title = if model == Model::Fixed {
        "Fixed-effects (within) regression"
    } else {
        "Random-effects GLS regression"
    };
    let (test_label, test_p) = if model == Model::Fixed {
        (
            format!("F({},{})", fit.df_m, fit.df_r),
            format!("Prob > F           ={:>10.4}", f_p(fit)),
        )
    } else {
        (
            format!("Wald chi2({})", fit.df_m),
            format!("Prob > chi2        ={:>10.4}", chi2_p(fit)),
        )
    };
    let test_value = if model == Model::Fixed {
        f_stat(fit)
    } else {
        fit.wald
    };
    let corr = if model == Model::Fixed {
        format!("corr(u_i, Xb)  = {:.4}", fit.corr_u_xb)
    } else {
        "corr(u_i, X)   = 0 (assumed)".to_string()
    };
    vec![
        row(title.into(), format!("Number of obs      ={:>10}", fit.n)),
        row(
            format!("Group variable: {}", p.group_var),
            format!("Number of groups   ={:>10}", fit.groups),
        ),
        String::new(),
        row(
            format!("R-sq:  within  = {:.4}", fit.r2_w),
            format!("Obs per group: min ={:>10}", fit.g_min),
        ),
        row(
            format!("       between = {:.4}", fit.r2_b),
            format!("               avg ={:>10.1}", fit.g_avg),
        ),
        row(
            format!("       overall = {:.4}", fit.r2_o),
            format!("               max ={:>10}", fit.g_max),
        ),
        String::new(),
        row(
            String::new(),
            format!("{test_label:<19}={test_value:>10.2}"),
        ),
        row(corr, test_p),
    ]
}

fn z_table(fit: &PanelFit, depvar: &str, names: &[String], level: f64) -> Vec<String> {
    let crit = normal_quantile(0.5 + level / 200.0);
    let mut out = vec![
        "-".repeat(78),
        format!(
            "{depvar:>12} |      Coef.   Std. Err.      z    P>|z|     [{level}% Conf. Interval]"
        ),
        format!("{}+{}", "-".repeat(13), "-".repeat(64)),
    ];
    for (i, name) in names.iter().enumerate() {
        let label = format!("{name:>12} |");
        if fit.omitted[i] {
            out.push(format!("{label}{:>11}{:>12}", "0", "(omitted)"));
            continue;
        }
        let se = fit.v[i][i].sqrt();
        let z = fit.b[i] / se;
        out.push(format!(
            "{label}{:>11}{:>11}{:>9.2}{:>8.3}{:>13}{:>12}",
            fit_g9(fit.b[i]),
            fit_g9(se),
            z,
            normal_two_sided_p(z),
            fit_g9(fit.b[i] - crit * se),
            fit_g9(fit.b[i] + crit * se),
        ));
    }
    out
}

fn variance_rows(fit: &PanelFit) -> Vec<String> {
    vec![
        format!("{:>12} |{:>11}", "sigma_u", fit_g_width(fit.sigma_u, 8, 10)),
        format!("{:>12} |{:>11}", "sigma_e", fit_g_width(fit.sigma_e, 8, 10)),
        format!(
            "{:>12} |{:>11}   (fraction of variance due to u_i)",
            "rho",
            fit_g_width(fit.rho, 8, 10)
        ),
        "-".repeat(78),
    ]
}

fn t_table_lines(p: &Prepared, level: f64) -> Vec<String> {
    let table = coefficient_table(&as_ols(&p.fit), &p.depvar, &p.names, level);
    let mut lines: Vec<String> = table.lines().map(str::to_string).collect();
    lines.pop();
    lines
}

fn with_vce_rows(p: &Prepared, mut table: Vec<String>) -> Vec<String> {
    if p.robust {
        table.insert(1, format!("{:>12} |               Robust", ""));
    }
    if let (Some(var), Some(g)) = (&p.cluster_var, p.fit.n_clust) {
        table.insert(
            0,
            format!(
                "{:>78}",
                format!("(Std. Err. adjusted for {g} clusters in {var})")
            ),
        );
    }
    table
}

fn xtreg_output(p: &Prepared, options: &Options) -> Vec<String> {
    let mut lines = xt_header(p, options.model);
    lines.push(String::new());
    let table = if options.model == Model::Fixed {
        t_table_lines(p, options.level)
    } else {
        z_table(&p.fit, &p.depvar, &p.names, options.level)
    };
    lines.extend(with_vce_rows(p, table));
    lines.push(format!("{}+{}", "-".repeat(13), "-".repeat(64)));
    lines.extend(variance_rows(&p.fit));
    if options.model == Model::Fixed && !p.robust {
        let fit = &p.fit;
        lines.push(format!(
            "F test that all u_i=0:     F({}, {}) = {:>8.2}               Prob > F = {:.4}",
            fit.groups - 1,
            fit.df_r,
            fit.f_u,
            u_test_p(fit)
        ));
    }
    lines
}

fn areg_output(p: &Prepared, options: &Options) -> Vec<String> {
    let fit = &p.fit;
    let (r2, r2_a) = areg_r2(fit);
    let right = |label: &str, value: String| format!("{:<50}{label:<16}={value:>11}", "");
    let mut lines = vec![
        format!(
            "{:<50}{:<16}={:>11}",
            "Linear regression, absorbing indicators", "Number of obs", fit.n
        ),
        right(
            &format!("F({:>4},{:>7})", fit.df_m, fit.df_r),
            format!("{:.2}", f_stat(fit)),
        ),
        right("Prob > F", format!("{:.4}", f_p(fit))),
        right("R-squared", format!("{r2:.4}")),
        right("Adj R-squared", format!("{r2_a:.4}")),
        right("Root MSE", fit_g(fit.sigma_e, 5)),
        String::new(),
    ];
    lines.extend(with_vce_rows(p, t_table_lines(p, options.level)));
    if p.robust {
        lines.push("-".repeat(78));
        return lines;
    }
    lines.push(format!("{}+{}", "-".repeat(13), "-".repeat(64)));
    lines.push(format!(
        "{:>12} |          F({}, {}) = {:>10.3}   {:.3}           ({} categories)",
        p.group_var,
        fit.groups - 1,
        fit.df_r,
        fit.f_u,
        u_test_p(fit),
        fit.groups
    ));
    lines
}

fn scalars(pairs: &[(&str, f64)]) -> BTreeMap<String, f64> {
    pairs
        .iter()
        .filter(|(_, v)| !v.is_nan())
        .map(|(k, v)| (k.to_string(), *v))
        .collect()
}

fn store(p: &Prepared, model: Model) -> EStore {
    let fit = &p.fit;
    let (r2, r2_a) = areg_r2(fit);
    let mut values = vec![
        ("N", fit.n as f64),
        ("df_m", fit.df_m as f64),
        ("rss", fit.rss),
        ("sigma_e", fit.sigma_e),
    ];
    let (cmd, model_name) = match model {
        Model::Absorb => {
            values.extend([
                ("df_r", fit.df_r as f64),
                ("df_a", fit.groups as f64 - 1.0),
                ("F", f_stat(fit)),
                ("r2", r2),
                ("r2_a", r2_a),
                ("rmse", fit.sigma_e),
                ("F_absorb", fit.f_u),
            ]);
            ("areg", "")
        }
        Model::Fixed | Model::Random => {
            values.extend([
                ("N_g", fit.groups as f64),
                ("g_min", fit.g_min as f64),
                ("g_avg", fit.g_avg),
                ("g_max", fit.g_max as f64),
                ("r2_w", fit.r2_w),
                ("r2_b", fit.r2_b),
                ("r2_o", fit.r2_o),
                ("sigma_u", fit.sigma_u),
                ("rho", fit.rho),
            ]);
            if model == Model::Fixed {
                values.extend([
                    ("df_r", fit.df_r as f64),
                    ("F", f_stat(fit)),
                    ("F_f", fit.f_u),
                    ("corr", fit.corr_u_xb),
                ]);
                ("xtreg", "fe")
            } else {
                values.extend([("chi2", fit.wald), ("theta", fit.theta)]);
                ("xtreg", "re")
            }
        }
    };
    let mut macros: BTreeMap<String, String> = [
        ("cmd", cmd),
        ("depvar", p.depvar.as_str()),
        ("model", model_name),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    let key = if model == Model::Absorb {
        "absvar"
    } else {
        "ivar"
    };
    macros.insert(key.to_string(), p.group_var.clone());
    let mut scalars = scalars(&values);
    if p.robust {
        let vce = if p.cluster_var.is_some() {
            "cluster"
        } else {
            "robust"
        };
        macros.insert("vce".into(), vce.into());
        macros.insert("vcetype".into(), "Robust".into());
    }
    if let (Some(var), Some(g)) = (&p.cluster_var, fit.n_clust) {
        macros.insert("clustvar".into(), var.clone());
        scalars.insert("N_clust".into(), g as f64);
    }
    if let Some((kind, exp)) = &p.weight {
        macros.insert("wtype".into(), weight_word(*kind).into());
        macros.insert("wexp".into(), format!("= {exp}"));
    }
    EStore {
        scalars,
        macros,
        b: fit.b.clone(),
        v: fit.v.clone(),
        names: p.names.clone(),
        sample: Vec::new(),
    }
}

fn execute(
    command: &Command,
    state: &mut DataState,
    context: Context,
    model: Model,
) -> Result<(), StataError> {
    let options = parse_options(command, model)?;
    let prepared = prepare(command, state, &options)?;
    if !context.quiet {
        let lines = match options.model {
            Model::Absorb => areg_output(&prepared, &options),
            _ => xtreg_output(&prepared, &options),
        };
        for line in lines {
            state.print(line.trim_end());
        }
    }
    let store = store(&prepared, options.model);
    install(state, store, prepared.mask);
    Ok(())
}

struct Xtreg;

impl StataCommand<DataState> for Xtreg {
    fn name(&self) -> &'static str {
        "xtreg"
    }
    fn min_abbrev(&self) -> usize {
        5
    }
    fn syntax(&self) -> &'static str {
        "depvar [indepvars] [if] [in] [weight] [, re fe level(#) vce(robust|cluster clustvar)]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        execute(command, state, context, Model::Random)
    }
}

struct Areg;

impl StataCommand<DataState> for Areg {
    fn name(&self) -> &'static str {
        "areg"
    }
    fn min_abbrev(&self) -> usize {
        4
    }
    fn syntax(&self) -> &'static str {
        "depvar [indepvars] [if] [in] [weight], absorb(varname) [level(#) vce(robust|cluster clustvar)]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        execute(command, state, context, Model::Absorb)
    }
}
