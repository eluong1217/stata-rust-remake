use crate::EstimateError;

#[derive(Debug, Clone, PartialEq)]
pub struct OlsFit {
    pub n: usize,
    pub has_constant: bool,
    pub b: Vec<f64>,
    pub v: Vec<Vec<f64>>,
    pub omitted: Vec<bool>,
    pub rss: f64,
    pub mss: f64,
    pub df_m: usize,
    pub df_r: usize,
    pub r2: f64,
    pub r2_a: f64,
    pub f: f64,
    pub rmse: f64,
    pub ll: f64,
}

const COLLINEARITY_TOLERANCE: f64 = 1e-10;

pub(crate) struct Qr {
    pub(crate) reflectors: Vec<(usize, Vec<f64>)>,
    pub(crate) kept: Vec<usize>,
    pub(crate) r: Vec<Vec<f64>>,
}

pub(crate) fn apply_reflector(v: &[f64], start: usize, col: &mut [f64]) {
    let dot: f64 = v[start..]
        .iter()
        .zip(&col[start..])
        .map(|(a, b)| a * b)
        .sum();
    col[start..]
        .iter_mut()
        .zip(&v[start..])
        .for_each(|(c, a)| *c -= 2.0 * dot * a);
}

pub(crate) fn qr(columns: &[Vec<f64>]) -> Qr {
    let mut cols: Vec<Vec<f64>> = columns.to_vec();
    let n = cols.first().map_or(0, Vec::len);
    let mut reflectors: Vec<(usize, Vec<f64>)> = Vec::new();
    let mut kept: Vec<usize> = Vec::new();
    for (j, col) in cols.iter_mut().enumerate() {
        let original = col.iter().map(|x| x * x).sum::<f64>().sqrt();
        for (start, v) in &reflectors {
            apply_reflector(v, *start, col);
        }
        let row = kept.len();
        if row >= n {
            continue;
        }
        let tail = col[row..].iter().map(|x| x * x).sum::<f64>().sqrt();
        if tail <= COLLINEARITY_TOLERANCE * original.max(f64::MIN_POSITIVE) {
            continue;
        }
        let mut v = vec![0.0; n];
        v[row..].copy_from_slice(&col[row..]);
        let alpha = if col[row] > 0.0 { -tail } else { tail };
        v[row] -= alpha;
        let norm = v[row..].iter().map(|x| x * x).sum::<f64>().sqrt();
        v[row..].iter_mut().for_each(|x| *x /= norm);
        apply_reflector(&v, row, col);
        reflectors.push((row, v));
        kept.push(j);
    }
    let k = kept.len();
    let r = (0..k)
        .map(|i| {
            (0..k)
                .map(|c| if i <= c { cols[kept[c]][i] } else { 0.0 })
                .collect()
        })
        .collect();
    Qr {
        reflectors,
        kept,
        r,
    }
}

pub(crate) fn back_substitute(r: &[Vec<f64>], rhs: &[f64]) -> Vec<f64> {
    let k = rhs.len();
    let mut x = vec![0.0; k];
    for i in (0..k).rev() {
        let tail: f64 = (i + 1..k).map(|c| r[i][c] * x[c]).sum();
        x[i] = (rhs[i] - tail) / r[i][i];
    }
    x
}

pub(crate) fn xtx_inverse(r: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let k = r.len();
    let r_inv_columns: Vec<Vec<f64>> = (0..k)
        .map(|c| {
            let unit: Vec<f64> = (0..k).map(|i| if i == c { 1.0 } else { 0.0 }).collect();
            back_substitute(r, &unit)
        })
        .collect();
    (0..k)
        .map(|i| {
            (0..k)
                .map(|j| {
                    (0..k)
                        .map(|m| r_inv_columns[m][i] * r_inv_columns[m][j])
                        .sum()
                })
                .collect()
        })
        .collect()
}

pub fn ols(y: &[f64], x: &[Vec<f64>], constant: bool) -> Result<OlsFit, EstimateError> {
    fit_ols(y, x, constant, false)
}

pub(crate) fn ols_saturated(
    y: &[f64],
    x: &[Vec<f64>],
    constant: bool,
) -> Result<OlsFit, EstimateError> {
    fit_ols(y, x, constant, true)
}

fn fit_ols(
    y: &[f64],
    x: &[Vec<f64>],
    constant: bool,
    allow_saturated: bool,
) -> Result<OlsFit, EstimateError> {
    let n = y.len();
    if n == 0 {
        return Err(EstimateError::NoObservations);
    }
    if x.iter().any(|c| c.len() != n) {
        return Err(EstimateError::LengthMismatch);
    }
    if y.iter().chain(x.iter().flatten()).any(|v| v.is_nan()) {
        return Err(EstimateError::MissingValue);
    }
    let mut columns = x.to_vec();
    if constant {
        columns.push(vec![1.0; n]);
    }
    let total = columns.len();
    let fit = qr(&columns);
    let mut qty = y.to_vec();
    for (start, v) in &fit.reflectors {
        apply_reflector(v, *start, &mut qty);
    }
    let k = fit.kept.len();
    if n < k || (n == k && !allow_saturated) {
        return Err(EstimateError::InsufficientObservations);
    }
    let coefficients = back_substitute(&fit.r, &qty[..k]);
    let rss: f64 = qty[k..].iter().map(|x| x * x).sum();
    let df_r = n - k;
    let sigma2 = rss / df_r as f64;
    let inverse = xtx_inverse(&fit.r);
    let mut b = vec![0.0; total];
    let mut v = vec![vec![0.0; total]; total];
    let mut omitted = vec![true; total];
    for (i, &ci) in fit.kept.iter().enumerate() {
        b[ci] = coefficients[i];
        omitted[ci] = false;
        for (j, &cj) in fit.kept.iter().enumerate() {
            v[ci][cj] = sigma2 * inverse[i][j];
        }
    }
    let has_constant = constant && !omitted[total - 1];
    let df_m = k - usize::from(has_constant);
    let nf = n as f64;
    let ybar = y.iter().sum::<f64>() / nf;
    let tss = if has_constant {
        y.iter().map(|v| (v - ybar).powi(2)).sum::<f64>()
    } else {
        y.iter().map(|v| v * v).sum::<f64>()
    };
    let mss = tss - rss;
    let r2 = if tss > 0.0 { mss / tss } else { f64::NAN };
    let dof_ratio = if has_constant {
        (nf - 1.0) / df_r as f64
    } else {
        nf / df_r as f64
    };
    let f = if df_m > 0 {
        (mss / df_m as f64) / sigma2
    } else {
        f64::NAN
    };
    Ok(OlsFit {
        n,
        has_constant,
        b,
        v,
        omitted,
        rss,
        mss,
        df_m,
        df_r,
        r2,
        r2_a: 1.0 - (1.0 - r2) * dof_ratio,
        f,
        rmse: if df_r == 0 { 0.0 } else { sigma2.sqrt() },
        ll: -0.5 * nf * ((2.0 * std::f64::consts::PI).ln() + 1.0 + (rss / nf).ln()),
    })
}
