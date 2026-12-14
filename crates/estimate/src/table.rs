use crate::dist::{normal_quantile, normal_two_sided_p, t_quantile, t_two_sided_p};
use crate::fvdisplay::{label_cell, layout, Line};
use crate::OlsFit;

pub(crate) const NAME_WIDTH: usize = 12;
const RULE_WIDTH: usize = 78;

fn scientific(x: f64) -> String {
    scientific_digits(x, 3)
}

pub(crate) fn scientific_digits(x: f64, digits: usize) -> String {
    let s = format!("{x:.digits$e}");
    let (mantissa, exponent) = s.split_once('e').unwrap_or((&s, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{mantissa}e{sign}{:02}", exponent.abs())
}

fn trim_fraction(s: String) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

fn drop_leading_zero(s: String) -> String {
    match s.strip_prefix("-0.") {
        Some(rest) => format!("-.{rest}"),
        None => s
            .strip_prefix("0.")
            .map_or(s.clone(), |rest| format!(".{rest}")),
    }
}

fn decimals_for(x: f64, significant: usize) -> usize {
    let mantissa_digits = significant.saturating_sub(1);
    let rounded = format!("{x:.mantissa_digits$e}");
    let exponent: i64 = rounded
        .split_once('e')
        .and_then(|(_, e)| e.parse().ok())
        .unwrap_or(0);
    usize::try_from(mantissa_digits as i64 - exponent).unwrap_or(0)
}

pub(crate) fn fit_g(x: f64, significant: usize) -> String {
    fit_g_width(x, significant, 9)
}

pub(crate) fn fit_g_width(x: f64, significant: usize, width: usize) -> String {
    if x == 0.0 {
        return "0".to_string();
    }
    if x.is_nan() {
        return ".".to_string();
    }
    if !(1e-4..1e9).contains(&x.abs()) {
        return scientific(x);
    }
    (0..=decimals_for(x, significant).min(if width == 9 { 7 } else { usize::MAX }))
        .rev()
        .map(|decimals| trim_fraction(drop_leading_zero(format!("{x:.decimals$}"))))
        .find(|s| s.len() <= width)
        .unwrap_or_else(|| scientific(x))
}

pub(crate) fn fit_g9(x: f64) -> String {
    fit_g(x, 7)
}

pub(crate) fn rule() -> String {
    "-".repeat(RULE_WIDTH)
}

pub(crate) fn fixed(value: f64, precision: usize) -> String {
    if value.is_nan() {
        ".".to_string()
    } else {
        format!("{value:.precision$}")
    }
}

pub(crate) fn estimate_line(label: &str, b: f64, se: f64, df: f64, crit: f64) -> String {
    let t = b / se;
    let p = if df.is_nan() {
        normal_two_sided_p(t)
    } else {
        t_two_sided_p(t, df)
    };
    format!(
        "{label}{:>11}{:>11}{:>9}{:>8}{:>13}{:>12}",
        fit_g9(b),
        fit_g9(se),
        fixed(t, 2),
        fixed(p, 3),
        fit_g9(b - crit * se),
        fit_g9(b + crit * se),
    )
}

pub(crate) fn critical_value(level: f64, df: f64) -> f64 {
    if df.is_nan() {
        normal_quantile(0.5 + level / 200.0)
    } else {
        t_quantile(1.0 - level / 100.0, df)
    }
}

pub(crate) fn table_head(depvar: &str, level: f64, statistic: char) -> Vec<String> {
    vec![
        rule(),
        format!(
            "{depvar:>NAME_WIDTH$} |      Coef.   Std. Err.      {statistic}    P>|{statistic}|     [{level}% Conf. Interval]"
        ),
        format!("{}+{}", "-".repeat(NAME_WIDTH + 1), "-".repeat(RULE_WIDTH - NAME_WIDTH - 2)),
    ]
}

pub fn coefficient_table(fit: &OlsFit, depvar: &str, names: &[String], level: f64) -> String {
    let head = table_head(depvar, level, 't');
    table_body(head, &fit.b, &fit.v, &fit.omitted, fit.df_r, names, level)
}

pub(crate) fn table_body(
    head: Vec<String>,
    b: &[f64],
    v: &[Vec<f64>],
    omitted: &[bool],
    df_r: usize,
    names: &[String],
    level: f64,
) -> String {
    let crit = t_quantile(1.0 - level / 100.0, df_r as f64);
    let mut out = head;
    for line in layout(names) {
        match line {
            Line::Separator => out.push(label_cell("")),
            Line::Header(text) => out.push(label_cell(&text)),
            Line::Row { index: i, label } => {
                let label = label_cell(&label);
                if omitted[i] {
                    out.push(format!("{label}{:>11}{:>11}", "0", "(omitted)"));
                    continue;
                }
                let se = v[i][i].sqrt();
                out.push(estimate_line(&label, b[i], se, df_r as f64, crit));
            }
        }
    }
    out.push(rule());
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_stata_13_1_log_values() {
        let cases = [
            (0.282_842_712_474_619, ".2828427"),
            (0.938_083_151_964_686, ".9380832"),
            (-0.300_131_7, "-.3001317"),
            (1.500_131_7, "1.500132"),
            (5.185_399_3, "5.185399"),
            (-0.785_399_3, "-.7853993"),
            (0.6, ".6"),
            (3.6, "3.6"),
            (6.0, "6"),
        ];
        for (x, expected) in cases {
            assert_eq!(fit_g9(x), expected);
        }
        assert_eq!(fit_g(0.894_427_19, 5), ".89443");
        assert_eq!(fit_g(1.095_445_1, 5), "1.0954");
    }

    #[test]
    fn g9_keeps_integer_digits_and_drops_only_leading_zero() {
        assert_eq!(fit_g9(10.91894114), "10.91894");
        assert_eq!(fit_g9(0.25), ".25");
        assert_eq!(fit_g9(-0.25), "-.25");
        assert_eq!(fit_g9(100.5), "100.5");
    }
}
