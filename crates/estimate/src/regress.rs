use opendo_commands::{
    eval_error, resolve_names, selected_rows, DataState, Registry, StataCommand,
};
use opendo_data::Dataset;
use opendo_eval::{evaluate, Column};
use opendo_lang::{parse_expression, Command, Context, StataError};

use crate::dist::f_upper_tail;
use crate::table::{fit_g, fit_g9};
use crate::{coefficient_table, ols, EStore, EstimateError, OlsFit};

pub fn register_regress(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Regress));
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

pub(crate) fn estimate_error(error: EstimateError) -> StataError {
    StataError::new(error.r_code() as i32, error.to_string())
}

fn header(fit: &OlsFit) -> String {
    let total_ss = fit.mss + fit.rss;
    let total_df = fit.df_m + fit.df_r;
    let ms = |ss: f64, df: usize| if df == 0 { f64::NAN } else { ss / df as f64 };
    let left = |label: &str, ss: String, df: String, ms: String| {
        format!("{label:>12} |{ss:>10}{df:>9}{ms:>11}")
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
        left("Source", "SS".into(), "df".into(), "MS".into()),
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
        .map(|(row, right)| format!("{row}{}{right}", " ".repeat(11)))
        .collect::<Vec<_>>()
        .join("\n")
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
        let names = resolve_names(&command.arguments, &state.data)?;
        let columns = names
            .iter()
            .map(|name| numeric_column(&state.data, name))
            .collect::<Result<Vec<_>, _>>()?;
        let selected = selected_rows(command, &state.data)?;
        let (y, x) = sample(&columns, &selected);
        let fit = ols(&y, &x, options.constant).map_err(estimate_error)?;
        let mut coefficient_names = names[1..].to_vec();
        if options.constant {
            coefficient_names.push("_cons".to_string());
        }
        if !context.quiet {
            let table = coefficient_table(&fit, &names[0], &coefficient_names, options.level);
            state.print(&header(&fit));
            state.print("");
            state.print(&table);
        }
        let store = EStore::from_ols(&fit, &names[0], coefficient_names);
        state.estimates = Some(Box::new(store));
        Ok(())
    }
}
