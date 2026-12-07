use opendo_commands::format_number;
use opendo_data::NumericValue;

fn adaptive(value: f64, digits: i32) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    let magnitude = value.abs().log10().floor() as i32;
    let decimals = if value.abs() >= 1.0 {
        digits - magnitude
    } else {
        digits - 1 - magnitude
    };
    format!("{value:.*}", decimals.clamp(0, 15) as usize)
}

fn with_commas(text: &str) -> String {
    let (sign, rest) = text
        .strip_prefix('-')
        .map_or(("", text), |rest| ("-", rest));
    let (whole, fraction) = rest.split_once('.').map_or((rest, ""), |(w, f)| (w, f));
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    let point = if fraction.is_empty() { "" } else { "." };
    format!("{sign}{grouped}{point}{fraction}")
}

fn percent_format(value: f64, spec: &str) -> String {
    let body = spec.trim_start_matches('%').trim_start_matches('-');
    let commas = body.ends_with('c');
    let body = body.trim_end_matches('c');
    if !body.ends_with('f') {
        return format_number(NumericValue::from_f64(value), spec)
            .trim()
            .to_string();
    }
    let decimals = body
        .trim_end_matches('f')
        .split_once('.')
        .and_then(|(_, d)| d.parse::<usize>().ok())
        .unwrap_or(0);
    let text = format!("{value:.decimals$}");
    if commas {
        with_commas(&text)
    } else {
        text
    }
}

pub(crate) fn format_value(value: f64, spec: &str) -> String {
    if value.is_nan() {
        return ".".to_string();
    }
    let spec = spec.trim();
    if spec.starts_with('%') {
        return percent_format(value, spec);
    }
    if let Some(digits) = spec.strip_prefix('a').and_then(|d| d.parse::<i32>().ok()) {
        return adaptive(value, digits);
    }
    match spec.parse::<usize>() {
        Ok(decimals) => format!("{value:.decimals$}"),
        Err(_) => adaptive(value, 3),
    }
}

pub(crate) fn valid_format(spec: &str) -> bool {
    let spec = spec.trim();
    spec.starts_with('%')
        || spec.parse::<usize>().is_ok()
        || spec
            .strip_prefix('a')
            .is_some_and(|d| d.parse::<usize>().is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_decimals_and_commas() {
        assert_eq!(format_value(1.23456, "3"), "1.235");
        assert_eq!(format_value(1234567.4, "%9.0fc"), "1,234,567");
        assert_eq!(format_value(-1234.5, "%9.1fc"), "-1,234.5");
        assert_eq!(format_value(2.0, "%9.2f"), "2.00");
    }

    #[test]
    fn adaptive_keeps_significant_digits() {
        assert_eq!(format_value(0.00601234, "a3"), "0.00601");
        assert_eq!(format_value(1.65, "a3"), "1.650");
        assert_eq!(format_value(41.678, "a3"), "41.68");
        assert_eq!(format_value(0.0, "a3"), "0");
    }
}
