use opendo_data::NumericValue;

const DEFAULT_FORMAT: &str = "%9.0g";

struct Spec {
    left: bool,
    width: usize,
    decimals: usize,
    kind: char,
}

fn parse(format: &str) -> Spec {
    let body = format.strip_prefix('%').unwrap_or(DEFAULT_FORMAT);
    let (left, body) = match body.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, body),
    };
    let digits = |text: &str| text.parse::<usize>().ok();
    let kind = body.chars().find(char::is_ascii_alphabetic).unwrap_or('g');
    let numbers: String = body
        .chars()
        .take_while(|c| !c.is_ascii_alphabetic())
        .collect();
    let (width, decimals) = match numbers.split_once('.') {
        Some((width, decimals)) => (digits(width), digits(decimals)),
        None => (digits(&numbers), Some(0)),
    };
    Spec {
        left,
        width: width.unwrap_or(9),
        decimals: decimals.unwrap_or(0),
        kind,
    }
}

fn pad(text: &str, width: usize, left: bool) -> String {
    if left {
        format!("{text:<width$}")
    } else {
        format!("{text:>width$}")
    }
}

pub fn format_text(text: &str, format: &str) -> String {
    let spec = parse(format);
    pad(text, spec.width, spec.left)
}

pub fn format_number(value: NumericValue, format: &str) -> String {
    let spec = parse(format);
    let text = match value.as_number() {
        None => match value.missing_code().and_then(|code| code.letter()) {
            Some(letter) => format!(".{letter}"),
            None => ".".to_string(),
        },
        Some(number) if spec.kind == 'f' => format!("{number:.*}", spec.decimals),
        Some(number) => {
            let digits = if spec.decimals > 0 {
                spec.decimals
            } else {
                spec.width.saturating_sub(2).max(1)
            };
            general(number, digits, spec.width)
        }
    };
    pad(&text, spec.width, spec.left)
}

fn general(value: f64, max_digits: usize, width: usize) -> String {
    if value == 0.0 {
        return "0".to_string();
    }
    let mut last = String::new();
    for digits in (1..=max_digits).rev() {
        let decimals = digits as i32 - 1 - exponent_of(value, digits);
        let fixed = fixed_text(value, digits);
        if fixed.len() <= width && decimals <= max_digits as i32 {
            return fixed;
        }
        last = scientific_text(value, digits);
        if last.len() <= width {
            return last;
        }
    }
    last
}

fn exponent_of(value: f64, digits: usize) -> i32 {
    let text = format!("{:.*e}", digits - 1, value);
    text.split_once('e')
        .and_then(|(_, exponent)| exponent.parse().ok())
        .unwrap_or(0)
}

fn trim_zeros(text: &str) -> &str {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    }
}

pub(crate) fn fixed_text(value: f64, digits: usize) -> String {
    let decimals = (digits as i32 - 1 - exponent_of(value, digits)).max(0) as usize;
    let text = format!("{value:.decimals$}");
    let trimmed = trim_zeros(&text);
    match trimmed.strip_prefix("-0.") {
        Some(rest) => format!("-.{rest}"),
        None => trimmed
            .strip_prefix("0.")
            .map_or_else(|| trimmed.to_string(), |rest| format!(".{rest}")),
    }
}

fn scientific_text(value: f64, digits: usize) -> String {
    let text = format!("{:.*e}", digits - 1, value);
    let (mantissa, exponent) = text.split_once('e').unwrap_or((&text, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{}e{sign}{:02}", trim_zeros(mantissa), exponent.abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn number(value: f64, format: &str) -> String {
        format_number(NumericValue::from_f64(value), format)
            .trim()
            .to_string()
    }

    #[test]
    fn general_format_matches_stata_observations() {
        assert_eq!(number(4.0 / 3.0, "%10.0g"), "1.3333333");
        assert_eq!(number(2.0 / 3.0, "%10.0g"), ".66666667");
        assert_eq!(number(100000.0, "%8.0g"), "100000");
        assert_eq!(number(-4.0, "%9.0g"), "-4");
        assert_eq!(number(1.5, "%9.0g"), "1.5");
        assert_eq!(number(0.0, "%9.0g"), "0");
        assert_eq!(number(1234567891.5, "%9.0g"), "1.235e+09");
        assert_eq!(number(0.048808339022, "%10.0g"), ".04880834");
        assert_eq!(number(0.00081759321, "%10.0g"), ".00081759");
    }

    #[test]
    fn fixed_and_missing_and_text() {
        assert_eq!(number(0.5, "%6.2f"), "0.50");
        assert_eq!(
            format_number(NumericValue::from_f64(f64::NAN), "%9.0g"),
            "        ."
        );
        assert_eq!(format_text("ab", "%5s"), "   ab");
        assert_eq!(format_text("ab", "%-5s"), "ab   ");
    }
}
