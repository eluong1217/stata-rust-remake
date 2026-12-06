use crate::fverror::FvError;
use crate::fvparse::{TsKind, TsOp};
use std::collections::HashMap;

pub struct TsSet {
    keys: Vec<Option<(i64, i64)>>,
    rows: HashMap<(i64, i64), usize>,
}

impl TsSet {
    pub fn new(time: &[f64], panel: Option<&[f64]>, delta: f64) -> Result<Self, FvError> {
        if panel.is_some_and(|p| p.len() != time.len()) {
            return Err(FvError::LengthMismatch);
        }
        let mut keys = Vec::with_capacity(time.len());
        let mut rows = HashMap::new();
        for (i, &t) in time.iter().enumerate() {
            let p = panel.map_or(0.0, |p| p[i]);
            if !t.is_finite() || p.is_nan() {
                keys.push(None);
                continue;
            }
            let key = (p.to_bits() as i64, (t / delta).round() as i64);
            if rows.insert(key, i).is_some() {
                return Err(FvError::RepeatedTime);
            }
            keys.push(Some(key));
        }
        Ok(TsSet { keys, rows })
    }

    fn shift(&self, x: &[f64], offset: i64) -> Vec<f64> {
        self.keys
            .iter()
            .map(|key| {
                key.and_then(|(p, t)| self.rows.get(&(p, t + offset)))
                    .map_or(f64::NAN, |&j| x[j])
            })
            .collect()
    }

    fn difference(&self, x: &[f64], lag: i64) -> Vec<f64> {
        let lagged = self.shift(x, -lag);
        x.iter().zip(lagged).map(|(a, b)| a - b).collect()
    }

    pub fn apply(&self, x: &[f64], ops: &[TsOp]) -> Vec<f64> {
        let mut values = x.to_vec();
        for op in ops.iter().rev() {
            let n = i64::from(op.n);
            values = match op.kind {
                TsKind::L => self.shift(&values, -n),
                TsKind::F => self.shift(&values, n),
                TsKind::S => self.difference(&values, n),
                TsKind::D => (0..n).fold(values, |v, _| self.difference(&v, 1)),
            };
        }
        values
    }
}
