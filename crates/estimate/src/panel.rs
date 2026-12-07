use std::collections::HashMap;

use crate::wls::{solve, validate_and_trim, Sample};
use crate::{ols, wls, EstimateError, OlsFit, Vce, WeightKind, WlsFit};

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
    pub n_clust: Option<usize>,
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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelOptions<'a> {
    pub weights: Option<(WeightKind, &'a [f64])>,
    pub vce: Vce<'a>,
    pub absorbed_dof: bool,
}

impl Default for PanelOptions<'_> {
    fn default() -> Self {
        PanelOptions {
            weights: None,
            vce: Vce::Ols,
            absorbed_dof: true,
        }
    }
}

struct Panel {
    index: Vec<usize>,
    sizes: Vec<usize>,
    weights: Vec<f64>,
}

impl Panel {
    fn new(keys: &[f64], w: &[f64]) -> Panel {
        let mut ids: HashMap<u64, usize> = HashMap::new();
        let mut sizes = Vec::new();
        let mut weights = Vec::new();
        let index = keys
            .iter()
            .zip(w)
            .map(|(key, weight)| {
                let next = ids.len();
                let id = *ids.entry((key + 0.0).to_bits()).or_insert(next);
                if id == sizes.len() {
                    sizes.push(0);
                    weights.push(0.0);
                }
                sizes[id] += 1;
                weights[id] += weight;
                id
            })
            .collect();
        Panel {
            index,
            sizes,
            weights,
        }
    }

    fn means(&self, values: &[f64], w: &[f64]) -> Vec<f64> {
        let mut sums = vec![0.0; self.sizes.len()];
        for ((v, weight), &g) in values.iter().zip(w).zip(&self.index) {
            sums[g] += weight * v;
        }
        sums.iter().zip(&self.weights).map(|(s, t)| s / t).collect()
    }

    fn spread(&self, group_values: &[f64]) -> Vec<f64> {
        self.index.iter().map(|&g| group_values[g]).collect()
    }
}

fn mean(values: &[f64], w: &[f64]) -> f64 {
    values.iter().zip(w).map(|(v, w)| v * w).sum::<f64>() / w.iter().sum::<f64>()
}

fn correlation(a: &[f64], b: &[f64], w: &[f64]) -> f64 {
    let (ma, mb) = (mean(a, w), mean(b, w));
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for ((x, y), w) in a.iter().zip(b).zip(w) {
        ab += w * (x - ma) * (y - mb);
        aa += w * (x - ma).powi(2);
        bb += w * (y - mb).powi(2);
    }
    ab / (aa * bb).sqrt()
}

fn sample_sd(values: &[f64]) -> f64 {
    let m = values.iter().sum::<f64>() / values.len() as f64;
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
    y: Vec<f64>,
    x: Vec<Vec<f64>>,
    w: Vec<f64>,
    clusters: Option<Vec<i64>>,
    robust: bool,
    n_eff: f64,
    panel: Panel,
    y_bar: Vec<f64>,
    x_bar: Vec<Vec<f64>>,
}

fn setup(
    y: &[f64],
    x: &[Vec<f64>],
    keys: &[f64],
    weights: Option<(WeightKind, &[f64])>,
    vce: Vce,
) -> Result<Setup, EstimateError> {
    if keys.len() != y.len() {
        return Err(EstimateError::LengthMismatch);
    }
    let mut columns = x.to_vec();
    columns.push(keys.to_vec());
    let Sample {
        y,
        x: mut columns,
        w,
        clusters,
    } = validate_and_trim(y, &columns, weights, vce)?;
    let keys = columns.pop().unwrap_or_default();
    let n_eff = match weights {
        Some((WeightKind::Frequency, _)) => w.iter().sum(),
        _ => y.len() as f64,
    };
    let panel = Panel::new(&keys, &w);
    let y_bar = panel.means(&y, &w);
    let x_bar = columns.iter().map(|c| panel.means(c, &w)).collect();
    Ok(Setup {
        y,
        x: columns,
        w,
        clusters,
        robust: matches!(vce, Vce::Robust),
        n_eff,
        panel,
        y_bar,
        x_bar,
    })
}

impl Setup {
    fn vce(&self) -> Vce<'_> {
        match &self.clusters {
            Some(ids) => Vce::Cluster(ids),
            None if self.robust => Vce::Robust,
            None => Vce::Ols,
        }
    }

    fn weights(&self, kind: Option<WeightKind>) -> Option<(WeightKind, &[f64])> {
        kind.map(|kind| (kind, self.w.as_slice()))
    }

    fn normalized_weights(&self, kind: Option<WeightKind>) -> Vec<f64> {
        match kind {
            Some(WeightKind::Analytic | WeightKind::Probability) => {
                let scale = self.w.len() as f64 / self.w.iter().sum::<f64>();
                self.w.iter().map(|w| w * scale).collect()
            }
            _ => self.w.clone(),
        }
    }
}

fn r_squares(s: &Setup, slopes: &[f64]) -> (f64, f64, f64) {
    let ones = vec![1.0; s.y.len()];
    let demean = |v: &[f64], bar: &[f64]| subtract(v, &s.panel.spread(bar), &ones);
    let y_w = demean(&s.y, &s.y_bar);
    let x_w: Vec<Vec<f64>> =
        s.x.iter()
            .zip(&s.x_bar)
            .map(|(c, bar)| demean(c, bar))
            .collect();
    let within = correlation(&linear(&x_w, slopes), &y_w, &s.w).powi(2);
    let group_ones = vec![1.0; s.y_bar.len()];
    let between = correlation(&linear(&s.x_bar, slopes), &s.y_bar, &group_ones).powi(2);
    let overall = correlation(&linear(&s.x, slopes), &s.y, &s.w).powi(2);
    (within, between, overall)
}

fn total_ss(y: &[f64], w: &[f64]) -> f64 {
    let m = mean(y, w);
    y.iter().zip(w).map(|(v, w)| w * (v - m).powi(2)).sum()
}

fn base_fit(s: &Setup) -> PanelFit {
    let sizes = &s.panel.sizes;
    PanelFit {
        n: s.n_eff as usize,
        groups: sizes.len(),
        g_min: sizes.iter().copied().min().unwrap_or(0),
        g_avg: s.y.len() as f64 / sizes.len() as f64,
        g_max: sizes.iter().copied().max().unwrap_or(0),
        b: Vec::new(),
        v: Vec::new(),
        omitted: Vec::new(),
        df_m: 0,
        df_r: 0,
        n_clust: None,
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

fn within_wls(s: &Setup, kind: Option<WeightKind>) -> Result<WlsFit, EstimateError> {
    let shift = |v: &[f64], bar: &[f64]| -> Vec<f64> {
        let grand = mean(v, &s.w);
        v.iter()
            .zip(s.panel.spread(bar))
            .map(|(a, m)| a - m + grand)
            .collect()
    };
    let y_t = shift(&s.y, &s.y_bar);
    let mut columns = vec![vec![1.0; s.y.len()]];
    columns.extend(s.x.iter().zip(&s.x_bar).map(|(c, b)| shift(c, b)));
    let mut fit = wls(&y_t, &columns, false, s.weights(kind), s.vce())?;
    let order: Vec<usize> = (1..columns.len()).chain([0]).collect();
    fit.b = order.iter().map(|&i| fit.b[i]).collect();
    fit.omitted = order.iter().map(|&i| fit.omitted[i]).collect();
    fit.v = order
        .iter()
        .map(|&i| order.iter().map(|&j| fit.v[i][j]).collect())
        .collect();
    fit.df_m = fit.omitted[..s.x.len()].iter().filter(|o| !**o).count();
    Ok(fit)
}

pub fn fixed_effects(
    y: &[f64],
    x: &[Vec<f64>],
    keys: &[f64],
    options: &PanelOptions,
) -> Result<PanelFit, EstimateError> {
    let s = setup(y, x, keys, options.weights, options.vce)?;
    let kind = options.weights.map(|(kind, _)| kind);
    let k = x.len();
    let fit = within_wls(&s, kind)?;
    let groups = s.panel.sizes.len();
    let slopes_kept = fit.df_m;
    let n = s.n_eff;
    if n <= (groups + slopes_kept) as f64 || s.y.len() <= groups + slopes_kept {
        return Err(EstimateError::InsufficientObservations);
    }
    let df_resid = n - (groups + slopes_kept) as f64;
    let clustered = s.clusters.is_some();
    let scale = if clustered && !options.absorbed_dof {
        1.0
    } else {
        (n - (slopes_kept + 1) as f64) / df_resid
    };
    let v: Vec<Vec<f64>> = fit
        .v
        .iter()
        .map(|row| row.iter().map(|a| a * scale).collect())
        .collect();
    let sigma_e2 = fit.rss / df_resid;
    let slopes = &fit.b[..k];
    let constant = fit.b[k];
    let xb = linear(&s.x, slopes);
    let u: Vec<f64> = s
        .y_bar
        .iter()
        .zip(linear(&s.x_bar, slopes))
        .map(|(yb, xbb)| yb - constant - xbb)
        .collect();
    let sigma_u = sample_sd(&u);
    let pooled = wls(&s.y, &s.x, true, s.weights(kind), Vce::Ols)?;
    let (r2_w, r2_b, r2_o) = r_squares(&s, slopes);
    let kept = kept_slopes(&fit.omitted, k);
    Ok(PanelFit {
        b: fit.b.clone(),
        wald: wald(&fit.b, &v, &kept),
        v,
        omitted: fit.omitted.clone(),
        df_m: slopes_kept,
        df_r: if clustered {
            fit.df_r
        } else {
            df_resid as usize
        },
        n_clust: fit.n_clust,
        rss: fit.rss,
        tss: total_ss(&s.y, &s.normalized_weights(kind)),
        r2_w,
        r2_b,
        r2_o,
        sigma_u,
        sigma_e: sigma_e2.sqrt(),
        rho: sigma_u.powi(2) / (sigma_u.powi(2) + sigma_e2),
        f_u: (pooled.rss - fit.rss) / (groups as f64 - 1.0) / sigma_e2,
        corr_u_xb: correlation(&s.panel.spread(&u), &xb, &s.w),
        ..base_fit(&s)
    })
}

fn harmonic_mean(sizes: &[usize]) -> f64 {
    sizes.len() as f64 / sizes.iter().map(|&t| 1.0 / t as f64).sum::<f64>()
}

pub(crate) fn swamy_arora_sigma_u2(between: &OlsFit, sigma_e2: f64, sizes: &[usize]) -> f64 {
    (between.rss / between.df_r as f64 - sigma_e2 / harmonic_mean(sizes)).max(0.0)
}

pub fn random_effects(
    y: &[f64],
    x: &[Vec<f64>],
    keys: &[f64],
    vce: Vce,
) -> Result<PanelFit, EstimateError> {
    let fe = fixed_effects(y, x, keys, &PanelOptions::default())?;
    let s = setup(y, x, keys, None, vce)?;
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
    let mut columns: Vec<Vec<f64>> =
        s.x.iter()
            .zip(&s.x_bar)
            .map(|(c, bar)| subtract(c, &s.panel.spread(bar), &theta))
            .collect();
    columns.push(theta.iter().map(|t| 1.0 - t).collect());
    let y_star = subtract(&s.y, &s.panel.spread(&s.y_bar), &theta);
    let fit = wls(&y_star, &columns, false, None, s.vce())?;
    let slopes = &fit.b[..k];
    let (r2_w, r2_b, r2_o) = r_squares(&s, slopes);
    let kept = kept_slopes(&fit.omitted, k);
    let balanced = s.panel.sizes.iter().all(|&t| t == s.panel.sizes[0]);
    Ok(PanelFit {
        b: fit.b.clone(),
        wald: wald(&fit.b, &fit.v, &kept),
        v: fit.v.clone(),
        omitted: fit.omitted.clone(),
        df_m: kept.len(),
        df_r: fit.df_r,
        n_clust: fit.n_clust,
        rss: fit.rss,
        tss: total_ss(&s.y, &s.w),
        r2_w,
        r2_b,
        r2_o,
        sigma_u: sigma_u2.sqrt(),
        sigma_e: fe.sigma_e,
        rho: sigma_u2 / (sigma_u2 + sigma_e2),
        theta: if balanced { theta_g[0] } else { f64::NAN },
        ..base_fit(&s)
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
        let fe = fixed_effects(&Y, &x, &G, &PanelOptions::default()).unwrap();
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
        let x_bar = mean(&X, &[1.0; 9]);
        let z_bar = mean(&Z, &[1.0; 9]);
        close(
            fe.b[2],
            mean(&Y, &[1.0; 9]) - fe.b[0] * x_bar - fe.b[1] * z_bar,
        );
        let pooled = ols(&Y, &x, true).unwrap();
        close(fe.f_u, (pooled.rss - fe.rss) / 2.0 / (fe.rss / 4.0));
    }

    #[test]
    fn weighted_absorbed_fit_equals_weighted_dummy_regression() {
        const W: [f64; 9] = [1.0, 2.0, 0.5, 3.0, 1.0, 2.0, 1.5, 1.0, 2.5];
        let ids = [1, 1, 2, 2, 2, 1, 3, 3, 3];
        let x = vec![X.to_vec(), Z.to_vec()];
        let mut columns = x.clone();
        columns.extend(dummies());
        for kind in [
            WeightKind::Analytic,
            WeightKind::Probability,
            WeightKind::Frequency,
        ] {
            for vce in [Vce::Ols, Vce::Robust, Vce::Cluster(&ids)] {
                let weights = Some((kind, &W[..]));
                let weights = if kind == WeightKind::Frequency {
                    Some((kind, &[1.0, 2.0, 1.0, 3.0, 1.0, 2.0, 2.0, 1.0, 3.0][..]))
                } else {
                    weights
                };
                let options = PanelOptions {
                    weights,
                    vce,
                    absorbed_dof: true,
                };
                let fe = fixed_effects(&Y, &x, &G, &options).unwrap();
                let lsdv = wls(&Y, &columns, true, weights, vce).unwrap();
                for i in 0..2 {
                    close(fe.b[i], lsdv.b[i]);
                    for j in 0..2 {
                        close(fe.v[i][j], lsdv.v[i][j]);
                    }
                }
                close(fe.rss, lsdv.rss);
                assert_eq!(fe.df_r, lsdv.df_r);
            }
        }
    }

    #[test]
    fn panel_cluster_does_not_count_absorbed_effects() {
        let x = vec![X.to_vec(), Z.to_vec()];
        let ids = [1, 1, 2, 2, 2, 3, 3, 3, 3];
        let options = |absorbed_dof| PanelOptions {
            weights: None,
            vce: Vce::Cluster(&ids),
            absorbed_dof,
        };
        let xtreg = fixed_effects(&Y, &x, &G, &options(false)).unwrap();
        let areg = fixed_effects(&Y, &x, &G, &options(true)).unwrap();
        let ratio = (9.0 - 2.0 - 3.0) / (9.0 - 2.0 - 1.0);
        close(xtreg.v[0][0], areg.v[0][0] * ratio);
        assert_eq!((xtreg.df_r, xtreg.n_clust), (2, Some(3)));
        let rows: Vec<[f64; 2]> = (0..9).map(|i| [X[i], Z[i]]).collect();
        let s = setup(&Y, &x, &G, None, Vce::Ols).unwrap();
        let demeaned: Vec<[f64; 2]> = (0..9)
            .map(|i| {
                let g = s.panel.index[i];
                [rows[i][0] - s.x_bar[0][g], rows[i][1] - s.x_bar[1][g]]
            })
            .collect();
        let resid: Vec<f64> = (0..9)
            .map(|i| {
                let g = s.panel.index[i];
                Y[i] - s.y_bar[g] - xtreg.b[0] * demeaned[i][0] - xtreg.b[1] * demeaned[i][1]
            })
            .collect();
        let mut bread = vec![vec![0.0; 2]; 2];
        let mut scores = [[0.0; 2]; 3];
        for i in 0..9 {
            crate::wls::add_outer(&mut bread, &demeaned[i], 1.0);
            let g = s.panel.index[i];
            scores[g][0] += demeaned[i][0] * resid[i];
            scores[g][1] += demeaned[i][1] * resid[i];
        }
        let mut meat = vec![vec![0.0; 2]; 2];
        scores
            .iter()
            .for_each(|u| crate::wls::add_outer(&mut meat, u, 1.0));
        let det = bread[0][0] * bread[1][1] - bread[0][1] * bread[1][0];
        let inv = [
            vec![bread[1][1] / det, -bread[0][1] / det],
            vec![-bread[1][0] / det, bread[0][0] / det],
        ];
        let hand = crate::wls::sandwich(&inv, &meat, 1.5 * 8.0 / 6.0);
        close(xtreg.v[0][0], hand[0][0]);
        close(xtreg.v[0][1], hand[0][1]);
        close(xtreg.v[1][1], hand[1][1]);
    }

    #[test]
    fn fixed_effects_f_is_wald_over_k() {
        let x = vec![X.to_vec()];
        let fe = fixed_effects(&Y, &x, &G, &PanelOptions::default()).unwrap();
        close(fe.wald, fe.b[0] * fe.b[0] / fe.v[0][0]);
        close(fe.sigma_e, (fe.rss / fe.df_r as f64).sqrt());
    }

    #[test]
    fn time_invariant_regressor_is_omitted_by_fe_only() {
        let constant_in_group: Vec<f64> = G.iter().map(|g| g * 10.0).collect();
        let x = vec![X.to_vec(), constant_in_group];
        let fe = fixed_effects(&Y, &x, &G, &PanelOptions::default()).unwrap();
        assert_eq!(fe.omitted, vec![false, true, false]);
        assert_eq!(fe.df_m, 1);
        let re = random_effects(&Y, &x[1..], &G, Vce::Ols).unwrap();
        assert_eq!(re.omitted, vec![false, false]);
        assert_eq!(
            random_effects(&Y, &x, &G, Vce::Ols),
            Err(EstimateError::InsufficientObservations)
        );
    }

    #[test]
    fn random_effects_with_zero_sigma_u_is_pooled_ols() {
        let y = [1.0, 3.0, 2.0, 2.0, 1.0, 3.0];
        let x = vec![vec![1.0, 3.0, 2.0, 1.0, 2.0, 3.0]];
        let g = [1.0, 1.0, 1.0, 2.0, 2.0, 2.0];
        let re = random_effects(&y, &x, &g, Vce::Ols).unwrap();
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
        let re = random_effects(&y, &x, &G, Vce::Ols).unwrap();
        let fe = fixed_effects(&y, &x, &G, &PanelOptions::default()).unwrap();
        let s = setup(&y, &x, &G, None, Vce::Ols).unwrap();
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
            fixed_effects(
                &[1.0, 2.0, 3.0],
                &[vec![1.0, 2.0, 4.0]],
                &one_per_group,
                &PanelOptions::default()
            ),
            Err(EstimateError::InsufficientObservations)
        );
        assert_eq!(
            fixed_effects(&[], &[], &[], &PanelOptions::default()),
            Err(EstimateError::NoObservations)
        );
        assert_eq!(
            fixed_effects(&[1.0, 2.0], &[], &[1.0], &PanelOptions::default()),
            Err(EstimateError::LengthMismatch)
        );
    }
}
