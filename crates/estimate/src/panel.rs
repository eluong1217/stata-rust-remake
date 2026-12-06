use std::collections::HashMap;

use crate::wls::solve;
use crate::{ols, EstimateError, OlsFit};

#[derive(Debug, Clone, PartialEq)]
pub struct PanelFit {
    pub n: usize,
    pub groups: usize,
    pub g_min: usize,
    pub g_avg: f64,
    pub g_max: usize,
    pub b: Vec<f64>,
    pub v: Vec<Vec<f64>>,
    pub omitted: Vec<bool>,
    pub df_m: usize,
    pub df_r: usize,
    pub rss: f64,
    pub tss: f64,
    pub wald: f64,
    pub r2_w: f64,
    pub r2_b: f64,
    pub r2_o: f64,
    pub sigma_u: f64,
    pub sigma_e: f64,
    pub rho: f64,
    pub f_u: f64,
    pub corr_u_xb: f64,
    pub theta: f64,
}

struct Panel {
    index: Vec<usize>,
    sizes: Vec<usize>,
}

impl Panel {
    fn new(keys: &[f64]) -> Panel {
        let mut ids: HashMap<u64, usize> = HashMap::new();
        let mut sizes = Vec::new();
        let index = keys
            .iter()
            .map(|key| {
                let next = ids.len();
                let id = *ids.entry((key + 0.0).to_bits()).or_insert(next);
                if id == sizes.len() {
                    sizes.push(0);
                }
                sizes[id] += 1;
                id
            })
            .collect();
        Panel { index, sizes }
    }

    fn means(&self, values: &[f64]) -> Vec<f64> {
        let mut sums = vec![0.0; self.sizes.len()];
        for (v, &g) in values.iter().zip(&self.index) {
            sums[g] += v;
        }
        sums.iter()
            .zip(&self.sizes)
            .map(|(s, &t)| s / t as f64)
            .collect()
    }

    fn spread(&self, group_values: &[f64]) -> Vec<f64> {
        self.index.iter().map(|&g| group_values[g]).collect()
    }
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

fn correlation(a: &[f64], b: &[f64]) -> f64 {
    let (ma, mb) = (mean(a), mean(b));
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        ab += (x - ma) * (y - mb);
        aa += (x - ma).powi(2);
        bb += (y - mb).powi(2);
    }
    ab / (aa * bb).sqrt()
}

fn sample_sd(values: &[f64]) -> f64 {
    let m = mean(values);
    let ss: f64 = values.iter().map(|v| (v - m).powi(2)).sum();
    (ss / (values.len() as f64 - 1.0)).sqrt()
}

fn linear(x: &[Vec<f64>], b: &[f64]) -> Vec<f64> {
    let n = x.first().map_or(0, Vec::len);
    (0..n)
        .map(|i| x.iter().zip(b).map(|(c, b)| c[i] * b).sum())
        .collect()
}

fn subtract(a: &[f64], b: &[f64], scale: &[f64]) -> Vec<f64> {
    a.iter()
        .zip(b)
        .zip(scale)
        .map(|((a, b), s)| a - s * b)
        .collect()
}

fn wald(b: &[f64], v: &[Vec<f64>], slopes: &[usize]) -> f64 {
    let coefficients: Vec<f64> = slopes.iter().map(|&i| b[i]).collect();
    let sub: Vec<Vec<f64>> = slopes
        .iter()
        .map(|&i| slopes.iter().map(|&j| v[i][j]).collect())
        .collect();
    match solve(&sub, &coefficients) {
        Some(z) if !slopes.is_empty() => coefficients.iter().zip(&z).map(|(a, b)| a * b).sum(),
        _ => f64::NAN,
    }
}

fn kept_slopes(omitted: &[bool], k: usize) -> Vec<usize> {
    (0..k).filter(|&i| !omitted[i]).collect()
}

struct Setup {
    panel: Panel,
    y_bar: Vec<f64>,
    x_bar: Vec<Vec<f64>>,
}

fn setup(y: &[f64], x: &[Vec<f64>], keys: &[f64]) -> Result<Setup, EstimateError> {
    let n = y.len();
    if n == 0 {
        return Err(EstimateError::NoObservations);
    }
    if keys.len() != n || x.iter().any(|c| c.len() != n) {
        return Err(EstimateError::LengthMismatch);
    }
    if y.iter()
        .chain(keys)
        .chain(x.iter().flatten())
        .any(|v| v.is_nan())
    {
        return Err(EstimateError::MissingValue);
    }
    let panel = Panel::new(keys);
    let y_bar = panel.means(y);
    let x_bar = x.iter().map(|c| panel.means(c)).collect();
    Ok(Setup {
        panel,
        y_bar,
        x_bar,
    })
}

fn r_squares(s: &Setup, y: &[f64], x: &[Vec<f64>], slopes: &[f64]) -> (f64, f64, f64) {
    let ones = vec![1.0; y.len()];
    let demean = |v: &[f64], bar: &[f64]| subtract(v, &s.panel.spread(bar), &ones);
    let y_w = demean(y, &s.y_bar);
    let x_w: Vec<Vec<f64>> = x
        .iter()
        .zip(&s.x_bar)
        .map(|(c, bar)| demean(c, bar))
        .collect();
    let within = correlation(&linear(&x_w, slopes), &y_w).powi(2);
    let between = correlation(&linear(&s.x_bar, slopes), &s.y_bar).powi(2);
    let overall = correlation(&linear(x, slopes), y).powi(2);
    (within, between, overall)
}

fn total_ss(y: &[f64]) -> f64 {
    let m = mean(y);
    y.iter().map(|v| (v - m).powi(2)).sum()
}

fn base_fit(s: &Setup, n: usize) -> PanelFit {
    let sizes = &s.panel.sizes;
    PanelFit {
        n,
        groups: sizes.len(),
        g_min: sizes.iter().copied().min().unwrap_or(0),
        g_avg: n as f64 / sizes.len() as f64,
        g_max: sizes.iter().copied().max().unwrap_or(0),
        b: Vec::new(),
        v: Vec::new(),
        omitted: Vec::new(),
        df_m: 0,
        df_r: 0,
        rss: 0.0,
        tss: 0.0,
        wald: f64::NAN,
        r2_w: f64::NAN,
        r2_b: f64::NAN,
        r2_o: f64::NAN,
        sigma_u: f64::NAN,
        sigma_e: f64::NAN,
        rho: f64::NAN,
        f_u: f64::NAN,
        corr_u_xb: f64::NAN,
        theta: f64::NAN,
    }
}

fn within_ols(s: &Setup, y: &[f64], x: &[Vec<f64>]) -> Result<OlsFit, EstimateError> {
    let shift = |v: &[f64], bar: &[f64]| -> Vec<f64> {
        let grand = mean(v);
        v.iter()
            .zip(s.panel.spread(bar))
            .map(|(a, m)| a - m + grand)
            .collect()
    };
    let y_t = shift(y, &s.y_bar);
    let mut columns = vec![vec![1.0; y.len()]];
    columns.extend(x.iter().zip(&s.x_bar).map(|(c, b)| shift(c, b)));
    let mut fit = ols(&y_t, &columns, false)?;
    let order: Vec<usize> = (1..columns.len()).chain([0]).collect();
    fit.b = order.iter().map(|&i| fit.b[i]).collect();
    fit.omitted = order.iter().map(|&i| fit.omitted[i]).collect();
    fit.v = order
        .iter()
        .map(|&i| order.iter().map(|&j| fit.v[i][j]).collect())
        .collect();
    fit.df_m = fit.omitted[..x.len()].iter().filter(|o| !**o).count();
    Ok(fit)
}

pub fn fixed_effects(y: &[f64], x: &[Vec<f64>], keys: &[f64]) -> Result<PanelFit, EstimateError> {
    let s = setup(y, x, keys)?;
    let n = y.len();
    let k = x.len();
    let fit = within_ols(&s, y, x)?;
    let groups = s.panel.sizes.len();
    let slopes_kept = fit.df_m;
    if n <= groups + slopes_kept {
        return Err(EstimateError::InsufficientObservations);
    }
    let df_r = n - groups - slopes_kept;
    let scale = fit.df_r as f64 / df_r as f64;
    let v: Vec<Vec<f64>> = fit
        .v
        .iter()
        .map(|row| row.iter().map(|a| a * scale).collect())
        .collect();
    let sigma_e2 = fit.rss / df_r as f64;
    let slopes = &fit.b[..k];
    let constant = fit.b[k];
    let xb = linear(x, slopes);
    let u: Vec<f64> = s
        .y_bar
        .iter()
        .zip(linear(&s.x_bar, slopes))
        .map(|(yb, xbb)| yb - constant - xbb)
        .collect();
    let sigma_u = sample_sd(&u);
    let pooled = ols(y, x, true)?;
    let (r2_w, r2_b, r2_o) = r_squares(&s, y, x, slopes);
    let kept = kept_slopes(&fit.omitted, k);
    Ok(PanelFit {
        b: fit.b.clone(),
        wald: wald(&fit.b, &v, &kept),
        v,
        omitted: fit.omitted.clone(),
        df_m: slopes_kept,
        df_r,
        rss: fit.rss,
        tss: total_ss(y),
        r2_w,
        r2_b,
        r2_o,
        sigma_u,
        sigma_e: sigma_e2.sqrt(),
        rho: sigma_u.powi(2) / (sigma_u.powi(2) + sigma_e2),
        f_u: (pooled.rss - fit.rss) / (groups as f64 - 1.0) / sigma_e2,
        corr_u_xb: correlation(&s.panel.spread(&u), &xb),
        ..base_fit(&s, n)
    })
}

fn harmonic_mean(sizes: &[usize]) -> f64 {
    sizes.len() as f64 / sizes.iter().map(|&t| 1.0 / t as f64).sum::<f64>()
}

pub(crate) fn swamy_arora_sigma_u2(between: &OlsFit, sigma_e2: f64, sizes: &[usize]) -> f64 {
    (between.rss / between.df_r as f64 - sigma_e2 / harmonic_mean(sizes)).max(0.0)
}

pub fn random_effects(y: &[f64], x: &[Vec<f64>], keys: &[f64]) -> Result<PanelFit, EstimateError> {
    let fe = fixed_effects(y, x, keys)?;
    let s = setup(y, x, keys)?;
    let n = y.len();
    let k = x.len();
    let sigma_e2 = fe.sigma_e.powi(2);
    let between = ols(&s.y_bar, &s.x_bar, true)?;
    let sigma_u2 = swamy_arora_sigma_u2(&between, sigma_e2, &s.panel.sizes);
    let theta_g: Vec<f64> = s
        .panel
        .sizes
        .iter()
        .map(|&t| 1.0 - (sigma_e2 / (t as f64 * sigma_u2 + sigma_e2)).sqrt())
        .collect();
    let theta = s.panel.spread(&theta_g);
    let mut columns: Vec<Vec<f64>> = x
        .iter()
        .zip(&s.x_bar)
        .map(|(c, bar)| subtract(c, &s.panel.spread(bar), &theta))
        .collect();
    columns.push(theta.iter().map(|t| 1.0 - t).collect());
    let y_star = subtract(y, &s.panel.spread(&s.y_bar), &theta);
    let fit = ols(&y_star, &columns, false)?;
    let slopes = &fit.b[..k];
    let (r2_w, r2_b, r2_o) = r_squares(&s, y, x, slopes);
    let kept = kept_slopes(&fit.omitted, k);
    let balanced = s.panel.sizes.iter().all(|&t| t == s.panel.sizes[0]);
    Ok(PanelFit {
        b: fit.b.clone(),
        wald: wald(&fit.b, &fit.v, &kept),
        v: fit.v.clone(),
        omitted: fit.omitted.clone(),
        df_m: kept.len(),
        df_r: fit.df_r,
        rss: fit.rss,
        tss: total_ss(y),
        r2_w,
        r2_b,
        r2_o,
        sigma_u: sigma_u2.sqrt(),
        sigma_e: fe.sigma_e,
        rho: sigma_u2 / (sigma_u2 + sigma_e2),
        theta: if balanced { theta_g[0] } else { f64::NAN },
        ..base_fit(&s, n)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const Y: [f64; 9] = [3.0, 5.0, 4.0, 8.0, 9.0, 7.0, 12.0, 11.0, 15.0];
    const X: [f64; 9] = [1.0, 2.0, 3.0, 2.0, 4.0, 3.0, 6.0, 5.0, 8.0];
    const Z: [f64; 9] = [0.5, 1.0, 0.0, 2.0, 1.0, 1.0, 3.0, 4.0, 2.0];
    const G: [f64; 9] = [1.0, 1.0, 2.0, 2.0, 2.0, 3.0, 3.0, 3.0, 3.0];

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() <= 1e-9 * b.abs().max(1.0), "{a} vs {b}");
    }

    fn dummies() -> Vec<Vec<f64>> {
        [2.0, 3.0]
            .iter()
            .map(|g| G.iter().map(|v| f64::from(v == g)).collect())
            .collect()
    }

    #[test]
    fn fixed_effects_equal_dummy_regression() {
        let x = vec![X.to_vec(), Z.to_vec()];
        let fe = fixed_effects(&Y, &x, &G).unwrap();
        let mut columns = x.clone();
        columns.extend(dummies());
        let lsdv = ols(&Y, &columns, true).unwrap();
        for i in 0..2 {
            close(fe.b[i], lsdv.b[i]);
            for j in 0..2 {
                close(fe.v[i][j], lsdv.v[i][j]);
            }
        }
        close(fe.rss, lsdv.rss);
        assert_eq!(fe.df_r, lsdv.df_r);
        assert_eq!((fe.df_r, fe.groups, fe.g_min, fe.g_max), (4, 3, 2, 4));
        close(1.0 - fe.rss / fe.tss, lsdv.r2);
        let x_bar = mean(&X);
        let z_bar = mean(&Z);
        close(fe.b[2], mean(&Y) - fe.b[0] * x_bar - fe.b[1] * z_bar);
        let pooled = ols(&Y, &x, true).unwrap();
        close(fe.f_u, (pooled.rss - fe.rss) / 2.0 / (fe.rss / 4.0));
    }

    #[test]
    fn fixed_effects_f_is_wald_over_k() {
        let x = vec![X.to_vec()];
        let fe = fixed_effects(&Y, &x, &G).unwrap();
        close(fe.wald, fe.b[0] * fe.b[0] / fe.v[0][0]);
        close(fe.sigma_e, (fe.rss / fe.df_r as f64).sqrt());
    }

    #[test]
    fn time_invariant_regressor_is_omitted_by_fe_only() {
        let constant_in_group: Vec<f64> = G.iter().map(|g| g * 10.0).collect();
        let x = vec![X.to_vec(), constant_in_group];
        let fe = fixed_effects(&Y, &x, &G).unwrap();
        assert_eq!(fe.omitted, vec![false, true, false]);
        assert_eq!(fe.df_m, 1);
        let re = random_effects(&Y, &x[1..], &G).unwrap();
        assert_eq!(re.omitted, vec![false, false]);
        assert_eq!(
            random_effects(&Y, &x, &G),
            Err(EstimateError::InsufficientObservations)
        );
    }

    #[test]
    fn random_effects_with_zero_sigma_u_is_pooled_ols() {
        let y = [1.0, 3.0, 2.0, 2.0, 1.0, 3.0];
        let x = vec![vec![1.0, 3.0, 2.0, 1.0, 2.0, 3.0]];
        let g = [1.0, 1.0, 1.0, 2.0, 2.0, 2.0];
        let re = random_effects(&y, &x, &g).unwrap();
        assert_eq!(re.sigma_u, 0.0);
        assert_eq!(re.theta, 0.0);
        let pooled = ols(&y, &x, true).unwrap();
        close(re.b[0], pooled.b[0]);
        close(re.b[1], pooled.b[1]);
        close(re.v[0][0], pooled.v[0][0]);
        close(re.wald, pooled.f);
    }

    #[test]
    fn random_effects_match_hand_transformed_regression() {
        let x = vec![X.to_vec()];
        let offsets = [0.0, 9.0, -3.0, 6.0];
        let y: Vec<f64> = Y
            .iter()
            .zip(&G)
            .map(|(y, g)| y + offsets[*g as usize])
            .collect();
        let re = random_effects(&y, &x, &G).unwrap();
        let fe = fixed_effects(&y, &x, &G).unwrap();
        let s = setup(&y, &x, &G).unwrap();
        let between = ols(&s.y_bar, &s.x_bar, true).unwrap();
        let se2 = fe.sigma_e.powi(2);
        let tbar = 3.0 / (1.0 / 2.0 + 1.0 / 3.0 + 1.0 / 4.0);
        let su2 = (between.rss / 1.0 - se2 / tbar).max(0.0);
        assert!(su2 > 0.0);
        close(re.sigma_u, su2.sqrt());
        let theta: Vec<f64> = [2.0, 2.0, 3.0, 3.0, 3.0, 4.0, 4.0, 4.0, 4.0]
            .iter()
            .map(|t| 1.0 - (se2 / (t * su2 + se2)).sqrt())
            .collect();
        let spread_y = s.panel.spread(&s.y_bar);
        let spread_x = s.panel.spread(&s.x_bar[0]);
        let ys: Vec<f64> = (0..9).map(|i| y[i] - theta[i] * spread_y[i]).collect();
        let xs: Vec<f64> = (0..9).map(|i| X[i] - theta[i] * spread_x[i]).collect();
        let cs: Vec<f64> = theta.iter().map(|t| 1.0 - t).collect();
        let hand = ols(&ys, &[xs, cs], false).unwrap();
        close(re.b[0], hand.b[0]);
        close(re.b[1], hand.b[1]);
        close(re.v[0][0], hand.v[0][0]);
        assert!(re.theta.is_nan());
    }

    #[test]
    fn errors() {
        let one_per_group = [1.0, 2.0, 3.0];
        assert_eq!(
            fixed_effects(&[1.0, 2.0, 3.0], &[vec![1.0, 2.0, 4.0]], &one_per_group),
            Err(EstimateError::InsufficientObservations)
        );
        assert_eq!(
            fixed_effects(&[], &[], &[]),
            Err(EstimateError::NoObservations)
        );
        assert_eq!(
            fixed_effects(&[1.0, 2.0], &[], &[1.0]),
            Err(EstimateError::LengthMismatch)
        );
    }
}
