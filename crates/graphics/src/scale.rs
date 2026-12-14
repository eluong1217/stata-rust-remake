#[derive(Debug, Clone, PartialEq)]
pub struct Axis {
    pub min: f64,
    pub max: f64,
    pub ticks: Vec<f64>,
    pub decimals: usize,
}

impl Axis {
    pub fn position(&self, value: f64) -> f64 {
        if self.max > self.min {
            (value - self.min) / (self.max - self.min)
        } else {
            0.5
        }
    }

    pub fn tick_label(&self, value: f64) -> String {
        let text = format!("{value:.*}", self.decimals);
        if text.parse::<f64>().is_ok_and(|parsed| parsed == 0.0) {
            return format!("{:.*}", self.decimals, 0.0);
        }
        text
    }
}

fn nice_step(raw: f64) -> f64 {
    let magnitude = 10f64.powf(raw.log10().floor());
    let fraction = raw / magnitude;
    let nice = if fraction <= 1.0 {
        1.0
    } else if fraction <= 2.0 {
        2.0
    } else if fraction <= 5.0 {
        5.0
    } else {
        10.0
    };
    nice * magnitude
}

fn decimals_for(step: f64) -> usize {
    let digits = -step.log10().floor();
    if digits > 0.0 {
        digits as usize
    } else {
        0
    }
}

pub fn nice_axis(values: impl Iterator<Item = f64>) -> Axis {
    let (low, high) = values
        .filter(|value| value.is_finite())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
            (low.min(value), high.max(value))
        });
    let (low, high) = if low > high {
        (0.0, 1.0)
    } else if low == high {
        (low - 1.0, high + 1.0)
    } else {
        (low, high)
    };
    let step = nice_step((high - low) / 5.0);
    let first = (low / step).floor() as i64;
    let last = (high / step).ceil() as i64;
    let ticks: Vec<f64> = (first..=last).map(|index| index as f64 * step).collect();
    Axis {
        min: first as f64 * step,
        max: last as f64 * step,
        ticks,
        decimals: decimals_for(step),
    }
}
