use opendo_data::NumericValue;

use crate::display::fixed_text;

const TEXT_WIDTH: usize = 8;
const FIXED_DIGITS: usize = 7;

pub struct Moments {
    pub sorted: Vec<f64>,
    pub sum: f64,
    pub mean: f64,
    pub variance: Option<f64>,
    pub skewness: Option<f64>,
    pub kurtosis: Option<f64>,
}

fn finite(value: f64) -> Option<f64> {
    value.is_finite().then_some(value)
}

pub fn observed(values: impl Iterator<Item = NumericValue>) -> Vec<f64> {
    values.filter_map(NumericValue::as_number).collect()
}

impl Moments {
    pub fn new(mut values: Vec<f64>) -> Self {
        values.sort_by(f64::total_cmp);
        let count = values.len() as f64;
        let sum: f64 = values.iter().sum();
        let mean = sum / count;
        let power = |exponent: i32| {
            values
                .iter()
                .map(|v| (v - mean).powi(exponent))
                .sum::<f64>()
        };
        let variance = finite(power(2) / (count - 1.0));
        let central2 = power(2) / count;
        let skewness = finite(power(3) / count / central2.powf(1.5));
        let kurtosis = finite(power(4) / count / (central2 * central2));
        Moments {
            sorted: values,
            sum,
            mean,
            variance,
            skewness,
            kurtosis,
        }
    }

    pub fn count(&self) -> usize {
        self.sorted.len()
    }

    pub fn minimum(&self) -> f64 {
        self.sorted[0]
    }

    pub fn maximum(&self) -> f64 {
        self.sorted[self.sorted.len() - 1]
    }

    pub fn std_dev(&self) -> Option<f64> {
        self.variance.map(f64::sqrt)
    }

    pub fn percentile(&self, percent: f64) -> f64 {
        let count = self.sorted.len();
        let position = count as f64 * percent / 100.0;
        let index = position.ceil() as usize;
        if position.fract() == 0.0 && index < count {
            (self.sorted[index - 1] + self.sorted[index]) / 2.0
        } else {
            self.sorted[index.clamp(1, count) - 1]
        }
    }
}

fn scientific_padded(value: f64) -> String {
    let sign = if value < 0.0 { "-" } else { "" };
    let probe = format!("{:e}", value.abs());
    let exponent: i32 = probe
        .split_once('e')
        .and_then(|(_, e)| e.parse().ok())
        .unwrap_or(0);
    let exponent_width = if exponent.abs() >= 100 { 5 } else { 4 };
    let decimals = TEXT_WIDTH.saturating_sub(sign.len() + 2 + exponent_width);
    let text = format!("{:.*e}", decimals, value.abs());
    let (mantissa, raw) = text.split_once('e').unwrap_or((&text, "0"));
    let raw: i32 = raw.parse().unwrap_or(0);
    let exponent_sign = if raw < 0 { '-' } else { '+' };
    format!("{sign}{mantissa}e{exponent_sign}{:02}", raw.abs())
}

pub fn stat_text(value: Option<f64>) -> String {
    let Some(value) = value else {
        return ".".to_string();
    };
    if value == 0.0 {
        return "0".to_string();
    }
    (1..=FIXED_DIGITS)
        .rev()
        .map(|digits| fixed_text(value, digits))
        .find(|text| text.len() <= TEXT_WIDTH)
        .unwrap_or_else(|| scientific_padded(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_matches_stata_summarize_output() {
        let text = |v: f64| stat_text(Some(v));
        assert_eq!(text(58.043092), "58.04309");
        assert_eq!(text(2.5e37), "2.50e+37");
        assert_eq!(text(2.5e299), "2.5e+299");
        assert_eq!(text(-0.5), "-.5");
        assert_eq!(text(33.0), "33");
        assert_eq!(stat_text(None), ".");
    }

    #[test]
    fn percentiles_average_on_exact_positions() {
        let moments = Moments::new(vec![3.0, 1.0, 2.0, 4.0]);
        assert_eq!(moments.percentile(50.0), 2.5);
        assert_eq!(moments.percentile(10.0), 1.0);
        assert_eq!(moments.percentile(99.0), 4.0);
        assert_eq!(moments.variance, Some(5.0 / 3.0));
    }
}
