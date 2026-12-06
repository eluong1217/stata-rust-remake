use crate::dist::{t_quantile, t_two_sided_p};
use crate::OlsFit;

const NAME_WIDTH: usize = 12;
const RULE_WIDTH: usize = 78;

fn scientific(x: f64) -> String {
    let s = format!("{x:.3e}");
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

pub(crate) fn fit_g9(x: f64) -> String {
    if x == 0.0 {
        return "0".to_string();
    }
    if x.is_nan() {
        return ".".to_string();
    }
    if !(1e-4..1e9).contains(&x.abs()) {
        return scientific(x);
    }
    (0..=8usize)
        .rev()
        .map(|decimals| trim_fraction(drop_leading_zero(format!("{x:.decimals$}"))))
        .find(|s| s.len() <= 9)
        .unwrap_or_else(|| scientific(x))
}

fn rule() -> String {
    "-".repeat(RULE_WIDTH)
}

pub fn coefficient_table(fit: &OlsFit, depvar: &str, names: &[String], level: f64) -> String {
    let crit = t_quantile(1.0 - level / 100.0, fit.df_r as f64);
    let mut out = vec![
        rule(),
        format!(
            "{depvar:>NAME_WIDTH$} |      Coef.   Std. Err.      t    P>|t|     [{level}% Conf. Interval]"
        ),
        format!("{}+{}", "-".repeat(NAME_WIDTH + 1), "-".repeat(RULE_WIDTH - NAME_WIDTH - 2)),
    ];
    for (i, name) in names.iter().enumerate() {
        let label = format!("{name:>NAME_WIDTH$} |");
        if fit.omitted[i] {
            out.push(format!("{label}{:>11}{:>12}", "0", "(omitted)"));
            continue;
        }
        let se = fit.v[i][i].sqrt();
        let t = fit.b[i] / se;
        let p = t_two_sided_p(t, fit.df_r as f64);
        out.push(format!(
            "{label}{:>11}{:>11}{:>9.2}{:>8.3}{:>13}{:>12}",
            fit_g9(fit.b[i]),
            fit_g9(se),
            t,
            p,
            fit_g9(fit.b[i] - crit * se),
            fit_g9(fit.b[i] + crit * se),
        ));
    }
    out.push(rule());
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::fit_g9;

    #[test]
    fn g9_keeps_integer_digits_and_drops_only_leading_zero() {
        assert_eq!(fit_g9(10.91894114), "10.918941");
        assert_eq!(fit_g9(0.25), ".25");
        assert_eq!(fit_g9(-0.25), "-.25");
        assert_eq!(fit_g9(100.5), "100.5");
    }
}
