use opendo_commands::{
    eval_error, resolve_names, selected_rows, DataState, Registry, StataCommand, Value,
};
use opendo_data::Dataset;
use opendo_eval::{evaluate, Column};
use opendo_lang::{parse_expression, Command, Context, StataError};

use crate::dist::{t_quantile, t_two_sided_p};
use crate::numfmt::format_value;

const LINE_WIDTH: usize = 78;

pub fn register_ttest(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Ttest));
}

struct Sample {
    n: f64,
    mean: f64,
    sd: f64,
}

impl Sample {
    fn new(values: &[f64]) -> Result<Self, StataError> {
        if values.len() < 2 {
            return Err(StataError::new(2001, "insufficient observations"));
        }
        let n = values.len() as f64;
        let mean = values.iter().sum::<f64>() / n;
        let ss: f64 = values.iter().map(|v| (v - mean).powi(2)).sum();
        Ok(Sample {
            n,
            mean,
            sd: (ss / (n - 1.0)).sqrt(),
        })
    }

    fn se(&self) -> f64 {
        self.sd / self.n.sqrt()
    }
}

#[derive(Clone, Copy)]
enum Variance {
    Pooled,
    Satterthwaite,
    Welch,
}

struct Diff {
    mean: f64,
    se: f64,
    sd: Option<f64>,
}

struct Test {
    title: &'static str,
    group_header: &'static str,
    sd_key: &'static str,
    rows: Vec<(String, Sample)>,
    diff: Option<Diff>,
    statistic_label: String,
    null_label: &'static str,
    null_value: f64,
    t: f64,
    df: f64,
    df_label: &'static str,
    se: f64,
}

fn numbers(data: &Dataset, name: &str) -> Result<Vec<Option<f64>>, StataError> {
    let expr = parse_expression(name).map_err(|error| StataError::new(198, error.to_string()))?;
    match evaluate(&expr, data).map_err(eval_error)? {
        Column::Numeric(values) => Ok(values.into_iter().map(|v| v.as_number()).collect()),
        Column::Text(_) => Err(StataError::new(109, "type mismatch")),
    }
}

fn option_argument<'a>(command: &'a Command, name: &str) -> Option<&'a str> {
    command
        .options
        .iter()
        .find(|option| option.name == name)
        .map(|option| option.argument.as_deref().unwrap_or("").trim())
}

fn level_of(command: &Command) -> Result<f64, StataError> {
    let Some(text) = option_argument(command, "level") else {
        return Ok(95.0);
    };
    text.parse::<f64>()
        .ok()
        .filter(|level| (10.0..=99.99).contains(level))
        .ok_or_else(|| StataError::new(198, "level() must be between 10 and 99.99"))
}

fn variance_of(command: &Command) -> Variance {
    if option_argument(command, "welch").is_some() {
        Variance::Welch
    } else if option_argument(command, "unequal").is_some() {
        Variance::Satterthwaite
    } else {
        Variance::Pooled
    }
}

fn general(value: f64) -> String {
    format_value(value, "%9.0g").trim().to_string()
}

fn row_line(label: &str, count: Option<f64>, cells: [Option<f64>; 5]) -> String {
    let count = count.map_or(String::new(), general);
    let mut line = format!("{label:>8} |{count:>8}");
    for (index, cell) in cells.into_iter().enumerate() {
        let width = if index == 1 { 13 } else { 12 };
        let text = cell.map_or(String::new(), general);
        line.push_str(&format!("{text:>width$}"));
    }
    line
}

fn interval_line(
    label: &str,
    count: Option<f64>,
    mean: f64,
    se: f64,
    sd: Option<f64>,
    q: f64,
) -> String {
    row_line(
        label,
        count,
        [
            Some(mean),
            Some(se),
            sd,
            Some(mean - q * se),
            Some(mean + q * se),
        ],
    )
}

fn p_values(t: f64, df: f64) -> (f64, f64, f64) {
    let two_sided = t_two_sided_p(t, df);
    let lower = if t < 0.0 {
        two_sided / 2.0
    } else {
        1.0 - two_sided / 2.0
    };
    (lower, two_sided, 1.0 - lower)
}

fn justify(left: String, right: String) -> String {
    let width = LINE_WIDTH.saturating_sub(right.len());
    format!("{left:<width$}{right}")
}

fn render(test: &Test, level: f64) -> Vec<String> {
    let rule = "-".repeat(LINE_WIDTH);
    let split = format!("{}+{}", "-".repeat(9), "-".repeat(LINE_WIDTH - 10));
    let interval = format!("[{}% Conf. Interval]", general(level));
    let quantile = |df: f64| t_quantile(1.0 - level / 100.0, df);
    let mut lines = vec![
        String::new(),
        test.title.to_string(),
        rule.clone(),
        format!(
            "{:>8} |{:>8}{:>12}{:>13}{:>12}{interval:>25}",
            test.group_header, "Obs", "Mean", "Std. Err.", "Std. Dev."
        ),
        split.clone(),
    ];
    for (label, sample) in &test.rows {
        let q = quantile(sample.n - 1.0);
        lines.push(interval_line(
            label,
            Some(sample.n),
            sample.mean,
            sample.se(),
            Some(sample.sd),
            q,
        ));
    }
    if let Some(diff) = &test.diff {
        lines.push(split);
        lines.push(interval_line(
            "diff",
            None,
            diff.mean,
            diff.se,
            diff.sd,
            quantile(test.df),
        ));
    }
    lines.push(rule.clone());
    lines.push(justify(
        format!("    {}", test.statistic_label),
        format!("t = {:>8.4}", test.t),
    ));
    let null = general(test.null_value);
    lines.push(justify(
        format!("Ho: {} = {null}", test.null_label),
        format!("{} {:>8}", test.df_label, general(test.df)),
    ));
    let (lower, two_sided, upper) = p_values(test.t, test.df);
    let label = test.null_label;
    lines.push(String::new());
    let (left, middle, right) = (
        format!("    Ha: {label} < {null}"),
        format!("Ha: {label} != {null}"),
        format!("Ha: {label} > {null}"),
    );
    lines.push(format!("{left:<31}{middle:<31}{right}"));
    let (left, middle, right) = (
        format!(" Pr(T < t) = {lower:.4}"),
        format!("Pr(|T| > |t|) = {two_sided:.4}"),
        format!("Pr(T > t) = {upper:.4}"),
    );
    lines.push(format!("{left:<27}{middle:<32}{right}"));
    lines
}

fn welch_df(a: &Sample, b: &Sample) -> f64 {
    let (va, vb) = (a.sd * a.sd / a.n, b.sd * b.sd / b.n);
    (va + vb).powi(2) / (va * va / (a.n + 1.0) + vb * vb / (b.n + 1.0)) - 2.0
}

fn satterthwaite_df(a: &Sample, b: &Sample) -> f64 {
    let (va, vb) = (a.sd * a.sd / a.n, b.sd * b.sd / b.n);
    (va + vb).powi(2) / (va * va / (a.n - 1.0) + vb * vb / (b.n - 1.0))
}

fn two_groups(
    labels: [String; 2],
    groups: [Vec<f64>; 2],
    variance: Variance,
) -> Result<Test, StataError> {
    let all: Vec<f64> = groups.iter().flatten().copied().collect();
    let (a, b) = (Sample::new(&groups[0])?, Sample::new(&groups[1])?);
    let combined = Sample::new(&all)?;
    let diff = a.mean - b.mean;
    let unpooled_se = (a.sd * a.sd / a.n + b.sd * b.sd / b.n).sqrt();
    let (se, df, pooled, title, df_label) = match variance {
        Variance::Pooled => {
            let df = a.n + b.n - 2.0;
            let sp = (((a.n - 1.0) * a.sd * a.sd + (b.n - 1.0) * b.sd * b.sd) / df).sqrt();
            (
                sp * (1.0 / a.n + 1.0 / b.n).sqrt(),
                df,
                Some(sp),
                "Two-sample t test with equal variances",
                "degrees of freedom =",
            )
        }
        Variance::Satterthwaite => (
            unpooled_se,
            satterthwaite_df(&a, &b),
            None,
            "Two-sample t test with unequal variances",
            "Satterthwaite's degrees of freedom =",
        ),
        Variance::Welch => (
            unpooled_se,
            welch_df(&a, &b),
            None,
            "Two-sample t test with unequal variances",
            "Welch's degrees of freedom =",
        ),
    };
    let [first, second] = labels;
    Ok(Test {
        title,
        group_header: "Group",
        sd_key: "sd",
        statistic_label: format!("diff = mean({first}) - mean({second})"),
        rows: vec![(first, a), (second, b), ("combined".to_string(), combined)],
        diff: Some(Diff {
            mean: diff,
            se,
            sd: pooled,
        }),
        null_label: "diff",
        null_value: 0.0,
        t: diff / se,
        df,
        df_label,
        se,
    })
}

fn one_sample(name: &str, values: &[f64], null_value: f64) -> Result<Test, StataError> {
    let sample = Sample::new(values)?;
    let se = sample.se();
    Ok(Test {
        title: "One-sample t test",
        group_header: "Variable",
        sd_key: "sd",
        t: (sample.mean - null_value) / se,
        df: sample.n - 1.0,
        rows: vec![(name.to_string(), sample)],
        diff: None,
        statistic_label: format!("mean = mean({name})"),
        null_label: "mean",
        null_value,
        df_label: "degrees of freedom =",
        se,
    })
}

fn paired(names: [&str; 2], columns: [Vec<f64>; 2]) -> Result<Test, StataError> {
    let differences: Vec<f64> = columns[0]
        .iter()
        .zip(&columns[1])
        .map(|(a, b)| a - b)
        .collect();
    let (a, b) = (Sample::new(&columns[0])?, Sample::new(&columns[1])?);
    let d = Sample::new(&differences)?;
    let se = d.se();
    Ok(Test {
        title: "Paired t test",
        group_header: "Variable",
        sd_key: "sd_d",
        t: d.mean / se,
        df: d.n - 1.0,
        statistic_label: format!("mean(diff) = mean({} - {})", names[0], names[1]),
        diff: Some(Diff {
            mean: d.mean,
            se,
            sd: Some(d.sd),
        }),
        rows: vec![(names[0].to_string(), a), (names[1].to_string(), b)],
        null_label: "mean(diff)",
        null_value: 0.0,
        df_label: "degrees of freedom =",
        se,
    })
}

fn single_name(state: &DataState, text: &str) -> Result<String, StataError> {
    let mut names = resolve_names(text.trim(), &state.data)?;
    if names.len() != 1 {
        return Err(StataError::new(103, "too many variables specified"));
    }
    Ok(names.remove(0))
}

fn observed(column: &[Option<f64>], selected: &[bool]) -> Vec<f64> {
    column
        .iter()
        .zip(selected)
        .filter_map(|(value, &keep)| value.filter(|_| keep))
        .collect()
}

fn complete_pairs(
    first: &[Option<f64>],
    second: &[Option<f64>],
    selected: &[bool],
) -> [Vec<f64>; 2] {
    let mut out = [Vec::new(), Vec::new()];
    for ((a, b), &keep) in first.iter().zip(second).zip(selected) {
        if let (true, Some(a), Some(b)) = (keep, a, b) {
            out[0].push(*a);
            out[1].push(*b);
        }
    }
    out
}

fn by_test(
    state: &DataState,
    name: &str,
    group: &str,
    selected: &[bool],
    variance: Variance,
) -> Result<Test, StataError> {
    let name = single_name(state, name)?;
    let group = single_name(state, group)?;
    let values = numbers(&state.data, &name)?;
    let keys = numbers(&state.data, &group)?;
    let usable: Vec<(f64, f64)> = keys
        .iter()
        .zip(&values)
        .zip(selected)
        .filter_map(|((key, value), &keep)| Some((key.filter(|_| keep)?, (*value)?)))
        .collect();
    let mut levels: Vec<f64> = usable.iter().map(|(key, _)| *key).collect();
    levels.sort_by(f64::total_cmp);
    levels.dedup();
    let [low, high] = levels[..] else {
        return Err(StataError::new(
            420,
            "group variable does not have 2 groups",
        ));
    };
    let collect = |level: f64| -> Vec<f64> {
        usable
            .iter()
            .filter(|(key, _)| *key == level)
            .map(|(_, value)| *value)
            .collect()
    };
    two_groups(
        [general(low), general(high)],
        [collect(low), collect(high)],
        variance,
    )
}

fn pair_test(
    state: &DataState,
    command: &Command,
    left: &str,
    right: &str,
    selected: &[bool],
    variance: Variance,
) -> Result<Test, StataError> {
    let left = single_name(state, left)?;
    let Ok(null_value) = right.trim().parse::<f64>() else {
        let right = single_name(state, right)?;
        let first = numbers(&state.data, &left)?;
        let second = numbers(&state.data, &right)?;
        return if option_argument(command, "unpaired").is_some() {
            two_groups(
                [left, right],
                [observed(&first, selected), observed(&second, selected)],
                variance,
            )
        } else {
            paired([&left, &right], complete_pairs(&first, &second, selected))
        };
    };
    let column = numbers(&state.data, &left)?;
    one_sample(&left, &observed(&column, selected), null_value)
}

fn store(state: &mut DataState, test: &Test, level: f64) {
    let r = &mut state.results.r;
    r.clear();
    let (p_l, p, p_u) = p_values(test.t, test.df);
    let mut set = |name: &str, value: f64| r.set_scalar(name, Value::number(value));
    for (index, (_, sample)) in test.rows.iter().take(2).enumerate() {
        let number = index + 1;
        set(&format!("N_{number}"), sample.n);
        set(&format!("mu_{number}"), sample.mean);
        set(&format!("sd_{number}"), sample.sd);
    }
    if let Some(sd) = test.diff.as_ref().and_then(|diff| diff.sd) {
        set(test.sd_key, sd);
    }
    set("se", test.se);
    set("t", test.t);
    set("df_t", test.df);
    set("p", p);
    set("p_l", p_l);
    set("p_u", p_u);
    set("level", level);
}

struct Ttest;

impl StataCommand<DataState> for Ttest {
    fn name(&self) -> &'static str {
        "ttest"
    }
    fn min_abbrev(&self) -> usize {
        5
    }
    fn syntax(&self) -> &'static str {
        "varname == # | varname1 == varname2 | varname, by(groupvar) [if] [in] [, unpaired unequal welch level(#)]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        let level = level_of(command)?;
        let variance = variance_of(command);
        let selected = selected_rows(command, &state.data)?;
        let by = option_argument(command, "by").filter(|text| !text.is_empty());
        let arguments = command.arguments.trim();
        let test = match (arguments.split_once("=="), by) {
            (None, Some(group)) => by_test(state, arguments, group, &selected, variance)?,
            (Some((left, right)), None) => {
                pair_test(state, command, left, right, &selected, variance)?
            }
            _ => return Err(StataError::new(198, "invalid syntax")),
        };
        store(state, &test, level);
        if !context.quiet {
            for line in render(&test, level) {
                state.print(&line);
            }
        }
        Ok(())
    }
}
