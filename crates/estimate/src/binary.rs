use opendo_commands::{DataState, Registry, StataCommand};
use opendo_lang::{Command, Context, StataError};

use crate::fvdisplay::{label_cell, layout, Line};
use crate::ml::{binary_ml, BinaryFit, Link};
use crate::post::install;
use crate::regress::{
    estimate_error, inputs, layout_text, single_variable, weight_choice, weight_word, Inputs,
    LAYOUT_KEY,
};
use crate::table::{critical_value, estimate_line, fit_g, fit_g9, rule, table_head, NAME_WIDTH};
use crate::{EStore, Vce, WeightKind};

pub fn register_binary(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Binary(Link::Logit)));
    registry.register(Box::new(Binary(Link::Probit)));
}

#[derive(Debug, PartialEq)]
pub(crate) enum VceChoice {
    Oim,
    Robust,
    Cluster(String),
}

struct Options {
    constant: bool,
    level: f64,
    vce: VceChoice,
}

pub(crate) fn bad_option(name: &str) -> StataError {
    StataError::new(198, format!("option {name} not allowed"))
}

pub(crate) fn vce_option(
    name: &str,
    argument: &str,
    default_word: &str,
) -> Result<Option<VceChoice>, StataError> {
    if name == "vce" {
        parse_vce(argument, default_word).map(Some)
    } else if !name.is_empty() && "robust".starts_with(name) {
        Ok(Some(VceChoice::Robust))
    } else if name.len() >= 2 && "cluster".starts_with(name) && !argument.is_empty() {
        Ok(Some(VceChoice::Cluster(argument.to_string())))
    } else {
        Ok(None)
    }
}

fn parse_vce(argument: &str, default_word: &str) -> Result<VceChoice, StataError> {
    let words: Vec<&str> = argument.split_whitespace().collect();
    match words.as_slice() {
        [word] if *word == default_word => Ok(VceChoice::Oim),
        [word] if "robust".starts_with(word) => Ok(VceChoice::Robust),
        [word, var] if word.len() >= 2 && "cluster".starts_with(word) => {
            Ok(VceChoice::Cluster((*var).to_string()))
        }
        _ => Err(StataError::new(
            198,
            format!("vcetype '{argument}' not allowed"),
        )),
    }
}

fn parse_options(command: &Command) -> Result<Options, StataError> {
    let mut options = Options {
        constant: true,
        level: 95.0,
        vce: VceChoice::Oim,
    };
    for option in &command.options {
        let name = option.name.as_str();
        let argument = option.argument.as_deref().unwrap_or("").trim();
        if name.len() >= 6 && "noconstant".starts_with(name) {
            options.constant = false;
        } else if name.len() >= 3 && "level".starts_with(name) {
            options.level = argument
                .parse::<f64>()
                .ok()
                .filter(|level| (10.0..=99.99).contains(level))
                .ok_or_else(|| StataError::new(198, "level() must be between 10 and 99.99"))?;
        } else if let Some(vce) = vce_option(name, argument, "oim")? {
            options.vce = vce;
        } else {
            return Err(bad_option(name));
        }
    }
    Ok(options)
}

pub(crate) fn cluster_ids(values: &[f64]) -> Vec<i64> {
    let mut unique: Vec<f64> = values.to_vec();
    unique.sort_by(f64::total_cmp);
    unique.dedup();
    values
        .iter()
        .map(|v| unique.partition_point(|u| u < v) as i64)
        .collect()
}

fn ll_text(ll: f64) -> String {
    if ll < 0.0 {
        format!("-{}", fit_g(-ll, 8))
    } else {
        fit_g9(ll)
    }
}

fn likelihood_word(robust: bool) -> &'static str {
    if robust {
        "pseudolikelihood"
    } else {
        "likelihood"
    }
}

fn title(link: Link) -> &'static str {
    match link {
        Link::Logit => "Logistic regression",
        Link::Probit => "Probit regression",
    }
}

fn iteration_log(fit: &BinaryFit, robust: bool) -> Vec<String> {
    fit.log
        .iter()
        .enumerate()
        .map(|(i, ll)| {
            format!(
                "{:<15}log {} = {:>10}  ",
                format!("Iteration {i}:"),
                likelihood_word(robust),
                ll_text(*ll)
            )
        })
        .collect()
}

fn chi2_type(options: &Options) -> &'static str {
    if options.vce == VceChoice::Oim && options.constant {
        "LR"
    } else {
        "Wald"
    }
}

fn header(fit: &BinaryFit, link: Link, options: &Options) -> Vec<String> {
    let robust = options.vce != VceChoice::Oim;
    let mut left = vec![
        title(link).to_string(),
        String::new(),
        String::new(),
        format!("Log {} = {:>10}", likelihood_word(robust), ll_text(fit.ll)),
    ];
    let mut right = vec![
        format!("{:<16}={:>11}", "Number of obs", fit.n),
        format!(
            "{:<16}={:>11.2}",
            format!("{} chi2({})", chi2_type(options), fit.df_m),
            fit.chi2
        ),
        format!("{:<16}={:>11.4}", "Prob > chi2", fit.chi2_p),
        format!("{:<16}={:>11.4}", "Pseudo R2", fit.r2_p),
    ];
    if !options.constant {
        left.remove(1);
        right.pop();
    }
    left.iter()
        .zip(right)
        .map(|(left, right)| format!("{left:<50}{right}"))
        .collect()
}

fn coefficient_lines(
    fit: &BinaryFit,
    depvar: &str,
    names: &[String],
    options: &Options,
) -> Vec<String> {
    let mut out = Vec::new();
    if let (VceChoice::Cluster(var), Some(g)) = (&options.vce, fit.n_clust) {
        out.push(format!(
            "{:>78}",
            format!("(Std. Err. adjusted for {g} clusters in {var})")
        ));
    }
    let mut head = table_head(depvar, options.level, 'z');
    if options.vce != VceChoice::Oim {
        head.insert(1, format!("{:>NAME_WIDTH$} |               Robust", ""));
    }
    out.extend(head);
    let crit = critical_value(options.level, f64::NAN);
    for line in layout(names) {
        match line {
            Line::Separator => out.push(label_cell("")),
            Line::Header(text) => out.push(label_cell(&text)),
            Line::Row { index: i, label } => {
                let label = label_cell(&label);
                if fit.omitted[i] {
                    out.push(format!("{label}{:>11}{:>12}", "0", "(omitted)"));
                } else {
                    let se = fit.v[i][i].sqrt();
                    out.push(estimate_line(&label, fit.b[i], se, f64::NAN, crit));
                }
            }
        }
    }
    out.push(rule());
    out
}

fn estimates(
    fit: &BinaryFit,
    link: Link,
    depvar: &str,
    names: Vec<String>,
    options: &Options,
) -> EStore {
    let mut scalars: std::collections::BTreeMap<String, f64> = [
        ("N", fit.n as f64),
        ("ll", fit.ll),
        ("ll_0", fit.ll_0),
        ("df_m", fit.df_m as f64),
        ("chi2", fit.chi2),
        ("p", fit.chi2_p),
        ("r2_p", fit.r2_p),
        ("k", names.len() as f64),
        ("ic", (fit.log.len() - 1) as f64),
        ("converged", 1.0),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    if let Some(g) = fit.n_clust {
        scalars.insert("N_clust".to_string(), g as f64);
    }
    let (cmd, predict) = match link {
        Link::Logit => ("logit", "logit_p"),
        Link::Probit => ("probit", "probit_p"),
    };
    let vce = match &options.vce {
        VceChoice::Oim => "oim",
        VceChoice::Robust => "robust",
        VceChoice::Cluster(_) => "cluster",
    };
    let chi2type = chi2_type(options);
    let mut macros: std::collections::BTreeMap<String, String> = [
        ("cmd", cmd),
        ("depvar", depvar),
        ("vce", vce),
        ("chi2type", chi2type),
        ("predict", predict),
        ("title", title(link)),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    if let VceChoice::Cluster(var) = &options.vce {
        macros.insert("clustvar".to_string(), var.clone());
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

struct Binary(Link);

impl StataCommand<DataState> for Binary {
    fn name(&self) -> &'static str {
        match self.0 {
            Link::Logit => "logit",
            Link::Probit => "probit",
        }
    }
    fn min_abbrev(&self) -> usize {
        self.name().len()
    }
    fn syntax(&self) -> &'static str {
        "depvar [indepvars] [if] [in] [weight] [, noconstant level(#) vce(oim|robust|cluster clustvar)]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        let weight = weight_choice(command, &[WeightKind::Frequency, WeightKind::Probability])?;
        let mut options = parse_options(command)?;
        if matches!(weight, Some((WeightKind::Probability, _))) && options.vce == VceChoice::Oim {
            options.vce = VceChoice::Robust;
        }
        if command.arguments.trim().is_empty() {
            return Err(StataError::new(100, "varlist required"));
        }
        let mut extras = Vec::new();
        if let VceChoice::Cluster(var) = &options.vce {
            extras.push(single_variable(state, var)?);
        }
        extras.extend(weight.as_ref().map(|(_, exp)| exp.clone()));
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
        let weight_values = weight.as_ref().and_then(|_| extra_columns.pop());
        let weights = weight
            .as_ref()
            .zip(weight_values.as_deref())
            .map(|((kind, _), values)| (*kind, values));
        let ids = match options.vce {
            VceChoice::Cluster(_) => extra_columns.pop().map(|values| cluster_ids(&values)),
            _ => None,
        };
        let vce = match (&options.vce, &ids) {
            (VceChoice::Cluster(_), Some(ids)) => Vce::Cluster(ids),
            (VceChoice::Robust, _) => Vce::Robust,
            _ => Vce::Ols,
        };
        let fit =
            binary_ml(&y, &x, options.constant, self.0, weights, vce).map_err(estimate_error)?;
        if options.constant {
            coefficient_names.push("_cons".to_string());
        }
        if !context.quiet {
            let robust = options.vce != VceChoice::Oim;
            for (name, omitted) in coefficient_names.iter().zip(&fit.omitted) {
                if *omitted {
                    state.print(&format!("note: {name} omitted because of collinearity"));
                }
            }
            let mut lines = iteration_log(&fit, robust);
            lines.push(String::new());
            lines.extend(header(&fit, self.0, &options));
            lines.push(String::new());
            lines.extend(coefficient_lines(
                &fit,
                &depvar,
                &coefficient_names,
                &options,
            ));
            lines.iter().for_each(|line| state.print(line));
        }
        let mut store = estimates(&fit, self.0, &depvar, coefficient_names, &options);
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cluster_ids_rank_distinct_values() {
        assert_eq!(cluster_ids(&[3.0, 1.0, 3.0, 2.5]), vec![2, 0, 2, 1]);
    }

    #[test]
    fn ll_text_keeps_nine_digits_after_sign() {
        assert_eq!(ll_text(-27.175156), "-27.175156");
        assert_eq!(ll_text(-45.03321), "-45.03321");
    }

    #[test]
    fn vce_parsing() {
        assert_eq!(parse_vce("robust", "oim"), Ok(VceChoice::Robust));
        assert_eq!(
            parse_vce("cl id", "oim"),
            Ok(VceChoice::Cluster("id".into()))
        );
        assert!(parse_vce("bootstrap", "oim").is_err());
    }
}
