use opendo_data::NumericValue;

use crate::OutputError;

const DEFAULT_WIDTH: usize = 9;
const MAX_SIGNIFICANT: usize = 17;

pub fn default_number(value: NumericValue) -> String {
    match value.as_number() {
        None => missing_text(value),
        Some(number) if number.fract() == 0.0 && number.abs() < 1e15 => format!("{number:.0}"),
        Some(number) => general_fit(number, DEFAULT_WIDTH),
    }
}

pub fn format_number(spec: &str, value: NumericValue) -> Result<String, OutputError> {
    let format = Format::parse(spec)?;
    let text = match (format.kind, value.as_number()) {
        ('f' | 'e' | 'g', None) => missing_text(value),
        ('f', Some(number)) => commas(fixed(number, format.decimals), format.commas),
        ('e', Some(number)) => scientific(number, format.decimals),
        ('g', Some(number)) if format.decimals == 0 => {
            commas(general_fit(number, format.width), format.commas)
        }
        ('g', Some(number)) => commas(general(number, format.decimals), format.commas),
        _ => return Err(OutputError::BadFormat(spec.to_string())),
    };
    Ok(pad(&text, format.width, format.left))
}

pub fn format_text(spec: &str, text: &str) -> Result<String, OutputError> {
    let format = Format::parse(spec)?;
    if format.kind != 's' {
        return Err(OutputError::BadFormat(spec.to_string()));
    }
    Ok(pad(text, format.width, format.left))
}

pub fn is_string_format(spec: &str) -> bool {
    spec.ends_with('s')
}

struct Format {
    left: bool,
    width: usize,
    decimals: usize,
    kind: char,
    commas: bool,
}

impl Format {
    fn parse(spec: &str) -> Result<Format, OutputError> {
        let bad = || OutputError::BadFormat(spec.to_string());
        let body = spec.strip_prefix('%').ok_or_else(bad)?;
        let (left, body) = match body.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, body),
        };
        let (width, body) = leading_number(body);
        let (comma_flag, decimals, body) = match (body.strip_prefix(','), body.strip_prefix('.')) {
            (Some(rest), _) => {
                let (decimals, body) = leading_number(rest);
                (true, decimals, body)
            }
            (_, Some(rest)) => {
                let (decimals, body) = leading_number(rest);
                (false, decimals, body)
            }
            _ => (false, None, body),
        };
        let mut chars = body.chars();
        let kind = chars.next().ok_or_else(bad)?;
        let suffix_comma = chars.as_str() == "c";
        if !matches!(kind, 'f' | 'e' | 'g' | 's') || !(chars.as_str().is_empty() || suffix_comma) {
            return Err(bad());
        }
        Ok(Format {
            left,
            width: width.ok_or_else(bad)?,
            decimals: decimals.unwrap_or(0),
            kind,
            commas: comma_flag || suffix_comma,
        })
    }
}

fn leading_number(text: &str) -> (Option<usize>, &str) {
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    (text[..digits].parse().ok(), &text[digits..])
}

fn pad(text: &str, width: usize, left: bool) -> String {
    if left {
        format!("{text:<width$}")
    } else {
        format!("{text:>width$}")
    }
}

fn missing_text(value: NumericValue) -> String {
    match value.missing_code().and_then(|code| code.letter()) {
        Some(letter) => format!(".{letter}"),
        None => ".".to_string(),
    }
}

fn fixed(value: f64, decimals: usize) -> String {
    format!("{value:.decimals$}")
}

fn commas(text: String, enabled: bool) -> String {
    if !enabled {
        return text;
    }
    let (sign, rest) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text.as_str()),
    };
    let (whole, tail) = rest.split_at(rest.find('.').unwrap_or(rest.len()));
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("{sign}{grouped}{tail}")
}

fn scientific(value: f64, decimals: usize) -> String {
    exponent_form(&format!("{value:.decimals$e}"))
}

fn exponent_form(rust_form: &str) -> String {
    let (mantissa, exponent) = rust_form.split_once('e').unwrap_or((rust_form, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{mantissa}e{sign}{:02}", exponent.abs())
}

fn general(value: f64, significant: usize) -> String {
    let digits = significant.max(1);
    let rust_form = format!("{value:.*e}", digits - 1);
    let (mantissa, exponent) = rust_form.split_once('e').unwrap_or((&rust_form, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if exponent < -5 || exponent >= digits as i32 {
        let trimmed = trim_zeros(mantissa);
        return exponent_form(&format!("{trimmed}e{exponent}"));
    }
    let decimals = (digits as i32 - 1 - exponent).max(0) as usize;
    drop_leading_zero(trim_zeros(&format!("{value:.decimals$}")))
}

fn general_fit(value: f64, width: usize) -> String {
    (1..=MAX_SIGNIFICANT)
        .rev()
        .map(|significant| general(value, significant))
        .find(|text| text.len() <= width)
        .unwrap_or_else(|| general(value, 1))
}

fn trim_zeros(text: &str) -> &str {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    }
}

fn drop_leading_zero(text: &str) -> String {
    if let Some(rest) = text.strip_prefix("0.") {
        format!(".{rest}")
    } else if let Some(rest) = text.strip_prefix("-0.") {
        format!("-.{rest}")
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(value: f64) -> NumericValue {
        NumericValue::from_f64(value)
    }

    fn fmt(spec: &str, value: f64) -> String {
        format_number(spec, number(value)).unwrap_or_default()
    }

    #[test]
    fn fixed_pads_and_rounds() {
        assert_eq!(fmt("%9.2f", 3.14158), "     3.14");
        assert_eq!(fmt("%-9.2f", 3.14158), "3.14     ");
        assert_eq!(fmt("%5.0f", -2.4), "   -2");
    }

    #[test]
    fn comma_flags_group_thousands() {
        assert_eq!(fmt("%12.2fc", 1234567.891), "1,234,567.89");
        assert_eq!(fmt("%9,0g", -1234.0), "   -1,234");
    }

    #[test]
    fn scientific_uses_signed_two_digit_exponent() {
        assert_eq!(fmt("%10.3e", 12345.0), " 1.234e+04");
        assert_eq!(fmt("%8.1e", 0.00012), " 1.2e-04");
    }

    #[test]
    fn general_drops_trailing_zeros_and_leading_zero() {
        assert_eq!(fmt("%9.4g", 0.5), "       .5");
        assert_eq!(fmt("%9.4g", 1234.5678), "     1235");
        assert_eq!(fmt("%9.0g", 0.1), "       .1");
    }

    #[test]
    fn missing_values_print_their_code() {
        assert_eq!(fmt("%6.2f", f64::NAN), "     .");
        let extended = opendo_data::MissingCode::from_letter('b').map(NumericValue::missing);
        let text = extended.map(|value| format_number("%-6.2f", value));
        assert_eq!(text.and_then(Result::ok).as_deref(), Some(".b    "));
    }

    #[test]
    fn strings_pad_to_width_and_reject_numeric_formats() {
        assert_eq!(format_text("%5s", "ab").unwrap_or_default(), "   ab");
        assert_eq!(format_text("%-5s", "ab").unwrap_or_default(), "ab   ");
        assert!(format_text("%5.2f", "ab").is_err());
        assert!(format_number("%5s", number(1.0)).is_err());
        assert!(format_number("5.2f", number(1.0)).is_err());
    }

    #[test]
    fn default_display_of_whole_numbers_and_short_fractions() {
        assert_eq!(default_number(number(111.0)), "111");
        assert_eq!(default_number(number(-4.0)), "-4");
        assert_eq!(default_number(number(0.5)), ".5");
    }
}
