use opendo_data::{Dataset, NumericValue};
use opendo_eval::{evaluate, Column};
use opendo_lang::{parse_expression, Command, Context, StataError};

use crate::moments::{observed, stat_text, Moments};
use crate::select::{
    data_error, eval_error, has_arguments, reject_options, resolve_names, selected_rows,
};
use crate::state::DataState;
use crate::{Registry, StataCommand};

const PERCENTS: [f64; 9] = [1.0, 5.0, 10.0, 25.0, 50.0, 75.0, 90.0, 95.0, 99.0];
const RULE_WIDTH: usize = 61;

pub fn register_statistics(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Summarize));
    registry.register(Box::new(crate::tabulate::Tabulate));
    registry.register(Box::new(crate::tabstat::Tabstat));
}

pub(crate) fn column_values(
    data: &Dataset,
    name: &str,
    selected: &[bool],
) -> Result<Option<Vec<NumericValue>>, StataError> {
    data.variable(name).map_err(data_error)?;
    let expr = parse_expression(name).map_err(|error| StataError::new(198, error.to_string()))?;
    Ok(match evaluate(&expr, data).map_err(eval_error)? {
        Column::Numeric(values) => Some(
            values
                .into_iter()
                .zip(selected)
                .filter_map(|(value, &keep)| keep.then_some(value))
                .collect(),
        ),
        Column::Text(_) => None,
    })
}

pub(crate) fn names_or_all(command: &Command, data: &Dataset) -> Result<Vec<String>, StataError> {
    if has_arguments(command) {
        resolve_names(&command.arguments, data)
    } else {
        Ok(data.variable_names().map(str::to_string).collect())
    }
}

struct Summarize;

impl StataCommand<DataState> for Summarize {
    fn name(&self) -> &'static str {
        "summarize"
    }
    fn min_abbrev(&self) -> usize {
        2
    }
    fn syntax(&self) -> &'static str {
        "[varlist] [if] [in] [, detail]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        reject_options(command, &["detail", "d", "de", "det", "deta", "detai"])?;
        let names = names_or_all(command, &state.data)?;
        let selected = selected_rows(command, &state.data)?;
        let detail = !command.options.is_empty();
        if detail && !selected.contains(&true) {
            return Err(StataError::new(2000, "no observations"));
        }
        let mut columns = Vec::new();
        for name in &names {
            let values = column_values(&state.data, name, &selected)?;
            columns.push((name.clone(), values.and_then(observed_moments)));
        }
        store_results(state, columns.last().and_then(|(_, m)| m.as_ref()));
        if context.quiet {
            return Ok(());
        }
        if detail {
            for (name, moments) in &columns {
                if let Some(moments) = moments {
                    let title = state
                        .data
                        .variable(name)
                        .map_err(data_error)
                        .map(|v| v.label().to_string())?;
                    let title = if title.is_empty() {
                        name.clone()
                    } else {
                        title
                    };
                    for line in detail_lines(&title, moments) {
                        state.print(&line);
                    }
                }
            }
        } else {
            for line in table_lines(&columns) {
                state.print(&line);
            }
        }
        Ok(())
    }
}

fn store_results(state: &mut DataState, moments: Option<&Moments>) {
    let r = &mut state.results.r;
    r.clear();
    let Some(m) = moments else {
        r.set_scalar("N", crate::Value::number(0.0));
        return;
    };
    let count = m.count() as f64;
    let missing = f64::NAN;
    for (name, value) in [
        ("N", count),
        ("sum_w", count),
        ("mean", m.mean),
        ("Var", m.variance.unwrap_or(missing)),
        ("sd", m.std_dev().unwrap_or(missing)),
        ("min", m.minimum()),
        ("max", m.maximum()),
        ("sum", m.sum),
    ] {
        r.set_scalar(name, crate::Value::number(value));
    }
}

fn observed_moments(values: Vec<NumericValue>) -> Option<Moments> {
    let values = observed(values.into_iter());
    (!values.is_empty()).then(|| Moments::new(values))
}

fn table_lines(columns: &[(String, Option<Moments>)]) -> Vec<String> {
    let mut lines = vec![
        String::new(),
        format!(
            "{:>12} |{:>10}{:>12}{:>13}{:>10}{:>11}",
            "Variable", "Obs", "Mean", "Std. Dev.", "Min", "Max"
        ),
        format!("{}+{}", "-".repeat(13), "-".repeat(56)),
    ];
    for (name, moments) in columns {
        let line = match moments {
            Some(m) => format!(
                "{:>12} |{:>10}{:>12}{:>12}{:>11}{:>11}",
                name,
                m.count(),
                stat_text(Some(m.mean)),
                stat_text(m.std_dev()),
                stat_text(Some(m.minimum())),
                stat_text(Some(m.maximum()))
            ),
            None => format!("{name:>12} |{:>10}", 0),
        };
        lines.push(line);
    }
    lines
}

fn smallest_and_largest(moments: &Moments) -> ([String; 4], [String; 4]) {
    let texts =
        |values: &[f64]| -> Vec<String> { values.iter().map(|v| stat_text(Some(*v))).collect() };
    let take = moments.count().min(4);
    let mut smallest = texts(&moments.sorted[..take]);
    smallest.resize(4, ".".to_string());
    let mut largest = texts(&moments.sorted[moments.count() - take..]);
    while largest.len() < 4 {
        largest.insert(0, ".".to_string());
    }
    (
        std::array::from_fn(|i| smallest[i].clone()),
        std::array::from_fn(|i| largest[i].clone()),
    )
}

fn detail_lines(title: &str, moments: &Moments) -> Vec<String> {
    let (smallest, largest) = smallest_and_largest(moments);
    let side = |label: &str, value: String| format!("       {label:<12}{value:>11}");
    let single = moments.count() == 1;
    let blank_unless_single = |value: Option<f64>| match value {
        None if !single => String::new(),
        other => stat_text(other),
    };
    let count = moments.count().to_string();
    let right = [
        side("Obs", count.clone()),
        side("Sum of Wgt.", count),
        String::new(),
        side("Mean", stat_text(Some(moments.mean))),
        side("Std. Dev.", blank_unless_single(moments.std_dev())),
        String::new(),
        side("Variance", blank_unless_single(moments.variance)),
        side("Skewness", stat_text(moments.skewness)),
        side("Kurtosis", stat_text(moments.kurtosis)),
    ];
    let percent = |index: usize| {
        format!(
            "{:>3}{:>13}",
            format!("{}%", PERCENTS[index]),
            stat_text(Some(moments.percentile(PERCENTS[index])))
        )
    };
    let with_value = |index: usize, value: &str| format!("{}{value:>15}", percent(index));
    vec![
        String::new(),
        format!("{:>width$}", title, width = (RULE_WIDTH + title.len()) / 2),
        "-".repeat(RULE_WIDTH),
        "      Percentiles      Smallest".to_string(),
        with_value(0, &smallest[0]),
        with_value(1, &smallest[1]),
        with_value(2, &smallest[2]) + &right[0],
        with_value(3, &smallest[3]) + &right[1],
        String::new(),
        format!("{}{:>15}", percent(4), "") + &right[3],
        format!("{:>31}", "Largest") + &right[4],
        with_value(5, &largest[0]),
        with_value(6, &largest[1]) + &right[6],
        with_value(7, &largest[2]) + &right[7],
        with_value(8, &largest[3]) + &right[8],
    ]
}
