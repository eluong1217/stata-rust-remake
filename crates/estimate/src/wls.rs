use std::collections::HashMap;

use crate::ols::{apply_reflector, back_substitute, qr, xtx_inverse};
use crate::{f_upper_tail, EstimateError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeightKind {
    Frequency,
    Analytic,
    Probability,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vce<'a> {
    Ols,
    Robust,
    Cluster(&'a [i64]),
}

#[derive(Debug, Clone, PartialEq)]
pub struct WlsFit {
    pub n: usize,
    pub n_eff: f64,
    pub n_clust: Option<usize>,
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
    pub f_p: f64,
    pub rmse: f64,
}

pub(crate) struct Sample {
    pub y: Vec<f64>,
    pub x: Vec<Vec<f64>>,
    pub w: Vec<f64>,
    pub clusters: Option<Vec<i64>>,
}

pub(crate) fn validate_and_trim(
    y: &[f64],
    x: &[Vec<f64>],
    weights: Option<(WeightKind, &[f64])>,
    vce: Vce,
) -> Result<Sample, EstimateError> {
    let n = y.len();
    let lengths_ok = x.iter().all(|c| c.len() == n)
        && weights.map_or(true, |(_, w)| w.len() == n)
        && match vce {
            Vce::Cluster(ids) => ids.len() == n,
            _ => true,
        };
    if !lengths_ok {
        return Err(EstimateError::LengthMismatch);
    }
    let w: Vec<f64> = weights.map_or_else(|| vec![1.0; n], |(_, w)| w.to_vec());
    if y.iter()
        .chain(x.iter().flatten())
        .chain(&w)
        .any(|v| v.is_nan())
    {
        return Err(EstimateError::MissingValue);
    }
    if w.iter().any(|&v| v < 0.0) {
        return Err(EstimateError::NegativeWeight);
    }
    if matches!(weights, Some((WeightKind::Frequency, _))) && w.iter().any(|v| v.fract() != 0.0) {
        return Err(EstimateError::NonIntegerFrequencyWeight);
    }
    let keep: Vec<usize> = (0..n).filter(|&i| w[i] > 0.0).collect();
    if keep.is_empty() {
        return Err(EstimateError::NoObservations);
    }
    let pick = |c: &[f64]| keep.iter().map(|&i| c[i]).collect::<Vec<f64>>();
    Ok(Sample {
        y: pick(y),
        x: x.iter().map(|c| pick(c)).collect(),
        w: pick(&w),
        clusters: match vce {
            Vce::Cluster(ids) => Some(keep.iter().map(|&i| ids[i]).collect()),
            _ => None,
        },
    })
}

fn normalize_to_count(w: &mut [f64]) {
    let scale = w.len() as f64 / w.iter().sum::<f64>();
    w.iter_mut().for_each(|v| *v *= scale);
}

pub(crate) fn add_outer(m: &mut [Vec<f64>], row: &[f64], scale: f64) {
    for (i, a) in row.iter().enumerate() {
        for (j, b) in row.iter().enumerate() {
            m[i][j] += scale * a * b;
        }
    }
}

fn matmul(a: &[Vec<f64>], b: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let k = b.first().map_or(0, Vec::len);
    a.iter()
        .map(|row| {
            (0..k)
                .map(|j| row.iter().zip(b).map(|(r, b_row)| r * b_row[j]).sum())
                .collect()
        })
        .collect()
}

pub(crate) fn solve(a: &[Vec<f64>], rhs: &[f64]) -> Option<Vec<f64>> {
    let k = rhs.len();
    let mut m: Vec<Vec<f64>> = a
        .iter()
        .zip(rhs)
        .map(|(row, r)| row.iter().copied().chain([*r]).collect())
        .collect();
    for col in 0..k {
        let pivot = (col..k).max_by(|&i, &j| m[i][col].abs().total_cmp(&m[j][col].abs()))?;
        if m[pivot][col].abs() < 1e-300 {
            return None;
        }
        m.swap(col, pivot);
        for r in 0..k {
            if r != col {
                let factor = m[r][col] / m[col][col];
                for c in col..=k {
                    let delta = factor * m[col][c];
                    m[r][c] -= delta;
                }
            }
        }
    }
    Some((0..k).map(|i| m[i][k] / m[i][i]).collect())
}

fn cluster_scores(rows: &[Vec<f64>], resid: &[f64], w: &[f64], ids: &[i64]) -> Vec<Vec<f64>> {
    let k = rows.first().map_or(0, Vec::len);
    let mut sums: HashMap<i64, Vec<f64>> = HashMap::new();
    for (i, id) in ids.iter().enumerate() {
        let entry = sums.entry(*id).or_insert_with(|| vec![0.0; k]);
        for (s, x) in entry.iter_mut().zip(&rows[i]) {
            *s += w[i] * resid[i] * x;
        }
    }
    sums.into_values().collect()
}

pub(crate) fn sandwich(inverse: &[Vec<f64>], meat: &[Vec<f64>], scale: f64) -> Vec<Vec<f64>> {
    let mut v = matmul(&matmul(inverse, meat), inverse);
    v.iter_mut().flatten().for_each(|x| *x *= scale);
    v
}

pub(crate) fn wald_f(slopes: &[f64], v: &[Vec<f64>]) -> f64 {
    let df_m = slopes.len();
    if df_m == 0 {
        return f64::NAN;
    }
    let sub: Vec<Vec<f64>> = (0..df_m).map(|i| v[i][..df_m].to_vec()).collect();
    match solve(&sub, slopes) {
        Some(z) => slopes.iter().zip(&z).map(|(a, b)| a * b).sum::<f64>() / df_m as f64,
        None => f64::NAN,
    }
}

pub fn wls(
    y: &[f64],
    x: &[Vec<f64>],
    constant: bool,
    weights: Option<(WeightKind, &[f64])>,
    vce: Vce,
) -> Result<WlsFit, EstimateError> {
    let kind = weights.map(|(k, _)| k);
    let mut sample = validate_and_trim(y, x, weights, vce)?;
    if matches!(kind, Some(WeightKind::Analytic | WeightKind::Probability)) {
        normalize_to_count(&mut sample.w);
    }
    let Sample { y, x, w, clusters } = sample;
    let n = y.len();
    let w_sum: f64 = w.iter().sum();
    let n_eff = if kind == Some(WeightKind::Frequency) {
        w_sum
    } else {
        n as f64
    };
    let mut columns = x;
    if constant {
        columns.push(vec![1.0; n]);
    }
    let total = columns.len();
    let sqrt_w: Vec<f64> = w.iter().map(|v| v.sqrt()).collect();
    let scaled: Vec<Vec<f64>> = columns
        .iter()
        .map(|c| c.iter().zip(&sqrt_w).map(|(a, s)| a * s).collect())
        .collect();
    let fit = qr(&scaled);
    let k = fit.kept.len();
    let kf = k as f64;
    if n_eff <= kf || n <= k {
        return Err(EstimateError::InsufficientObservations);
    }
    let mut qty: Vec<f64> = y.iter().zip(&sqrt_w).map(|(a, s)| a * s).collect();
    for (start, v) in &fit.reflectors {
        apply_reflector(v, *start, &mut qty);
    }
    let coefficients = back_substitute(&fit.r, &qty[..k]);
    let inverse = xtx_inverse(&fit.r);
    let rows: Vec<Vec<f64>> = (0..n)
        .map(|i| fit.kept.iter().map(|&c| columns[c][i]).collect())
        .collect();
    let resid: Vec<f64> = (0..n)
        .map(|i| {
            let fitted: f64 = rows[i].iter().zip(&coefficients).map(|(a, b)| a * b).sum();
            y[i] - fitted
        })
        .collect();
    let rss: f64 = resid.iter().zip(&w).map(|(e, w)| w * e * e).sum();
    let has_constant = constant && fit.kept.last() == Some(&(total - 1));
    let df_m = k - usize::from(has_constant);
    let tss = if has_constant {
        let ybar = y.iter().zip(&w).map(|(a, w)| a * w).sum::<f64>() / w_sum;
        y.iter()
            .zip(&w)
            .map(|(a, w)| w * (a - ybar).powi(2))
            .sum::<f64>()
    } else {
        y.iter().zip(&w).map(|(a, w)| w * a * a).sum::<f64>()
    };
    let mss = tss - rss;
    let r2 = if tss > 0.0 { mss / tss } else { f64::NAN };

    let n_clust = clusters.as_ref().map(|ids| {
        let mut unique = ids.clone();
        unique.sort_unstable();
        unique.dedup();
        unique.len()
    });
    let df_resid = n_eff - kf;
    let robust = !matches!(vce, Vce::Ols) || kind == Some(WeightKind::Probability);
    let (core, df_r) = match (&clusters, n_clust) {
        (Some(ids), Some(g)) => {
            if g < 2 {
                return Err(EstimateError::TooFewClusters);
            }
            let mut meat = vec![vec![0.0; k]; k];
            for u in cluster_scores(&rows, &resid, &w, ids) {
                add_outer(&mut meat, &u, 1.0);
            }
            let gf = g as f64;
            let scale = gf / (gf - 1.0) * (n_eff - 1.0) / df_resid;
            (sandwich(&inverse, &meat, scale), g - 1)
        }
        _ if robust => {
            let squared = matches!(kind, Some(WeightKind::Analytic | WeightKind::Probability));
            let mut meat = vec![vec![0.0; k]; k];
            for i in 0..n {
                let weight = if squared { w[i] * w[i] } else { w[i] };
                add_outer(&mut meat, &rows[i], weight * resid[i] * resid[i]);
            }
            (
                sandwich(&inverse, &meat, n_eff / df_resid),
                df_resid as usize,
            )
        }
        _ => {
            let s2 = rss / df_resid;
            let v = inverse
                .iter()
                .map(|r| r.iter().map(|a| a * s2).collect())
                .collect();
            (v, df_resid as usize)
        }
    };

    let mut b = vec![0.0; total];
    let mut v = vec![vec![0.0; total]; total];
    let mut omitted = vec![true; total];
    for (i, &ci) in fit.kept.iter().enumerate() {
        b[ci] = coefficients[i];
        omitted[ci] = false;
        for (j, &cj) in fit.kept.iter().enumerate() {
            v[ci][cj] = core[i][j];
        }
    }
    let f = wald_f(&coefficients[..df_m], &core);
    let dof_ratio = if has_constant {
        (n_eff - 1.0) / df_resid
    } else {
        n_eff / df_resid
    };
    Ok(WlsFit {
        n,
        n_eff,
        n_clust,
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
        f_p: if f.is_nan() {
            f64::NAN
        } else {
            f_upper_tail(f, df_m as f64, df_r as f64)
        },
        rmse: (rss / df_resid).sqrt(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOL: f64 = 1e-10;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() <= TOL * b.abs().max(1.0), "{a} vs {b}");
    }

    fn close_all(a: &[Vec<f64>], b: &[Vec<f64>]) {
        a.iter()
            .flatten()
            .zip(b.iter().flatten())
            .for_each(|(p, q)| close(*p, *q));
    }

    #[test]
    fn robust_constant_only_hand_value() {
        let fit = wls(&[1.0, 2.0, 3.0, 6.0], &[], true, None, Vce::Robust).unwrap();
        close(fit.b[0], 3.0);
        close(fit.v[0][0], 14.0 / 16.0 * 4.0 / 3.0);
        assert_eq!(fit.df_r, 3);
    }

    #[test]
    fn cluster_constant_only_hand_value() {
        let ids = [1, 1, 2, 2];
        let fit = wls(&[1.0, 2.0, 3.0, 6.0], &[], true, None, Vce::Cluster(&ids)).unwrap();
        close(fit.v[0][0], 36.0 / 16.0);
        assert_eq!((fit.df_r, fit.n_clust), (1, Some(2)));
    }

    #[test]
    fn singleton_clusters_equal_robust() {
        let y = [1.0, 3.0, 2.0, 7.0, 5.0, 4.0];
        let x = vec![vec![1.0, 2.0, 3.0, 4.0, 5.0, 7.0]];
        let ids = [10, 20, 30, 40, 50, 60];
        let robust = wls(&y, &x, true, None, Vce::Robust).unwrap();
        let cluster = wls(&y, &x, true, None, Vce::Cluster(&ids)).unwrap();
        close_all(&robust.v, &cluster.v);
        close(robust.f, cluster.f);
    }

    #[test]
    fn homoskedastic_matches_ols() {
        let y = [1.0, 3.0, 2.0, 7.0, 5.0];
        let x = vec![vec![1.0, 2.0, 3.0, 4.0, 5.0]];
        let a = crate::ols(&y, &x, true).unwrap();
        let b = wls(&y, &x, true, None, Vce::Ols).unwrap();
        close_all(&a.v, &b.v);
        close(a.f, b.f);
        close(a.r2_a, b.r2_a);
        close(a.rmse, b.rmse);
    }

    #[test]
    fn fweight_equals_replication() {
        let y = [1.0, 3.0, 2.0, 7.0];
        let x = vec![vec![1.0, 2.0, 3.0, 5.0]];
        let w = [2.0, 1.0, 3.0, 2.0];
        let ry = [1.0, 1.0, 3.0, 2.0, 2.0, 2.0, 7.0, 7.0];
        let rx = vec![vec![1.0, 1.0, 2.0, 3.0, 3.0, 3.0, 5.0, 5.0]];
        for vce in [Vce::Ols, Vce::Robust] {
            let weighted = wls(&y, &x, true, Some((WeightKind::Frequency, &w)), vce).unwrap();
            let replicated = wls(&ry, &rx, true, None, vce).unwrap();
            close_all(&weighted.v, &replicated.v);
            close(weighted.rss, replicated.rss);
            close(weighted.r2, replicated.r2);
            close(weighted.f, replicated.f);
            close(weighted.rmse, replicated.rmse);
            assert_eq!(weighted.df_r, replicated.df_r);
            assert_eq!(weighted.n_eff, 8.0);
        }
    }

    #[test]
    fn aweight_hand_value_and_scale_invariance() {
        let fit = wls(
            &[1.0, 3.0],
            &[],
            true,
            Some((WeightKind::Analytic, &[1.0, 3.0])),
            Vce::Ols,
        )
        .unwrap();
        close(fit.b[0], 2.5);
        close(fit.rss, 1.5);
        close(fit.v[0][0], 0.75);
        let scaled = wls(
            &[1.0, 3.0],
            &[],
            true,
            Some((WeightKind::Analytic, &[10.0, 30.0])),
            Vce::Ols,
        )
        .unwrap();
        close(scaled.v[0][0], 0.75);
        close(scaled.rmse, fit.rmse);
    }

    #[test]
    fn pweight_is_robust_with_hand_value() {
        let fit = wls(
            &[1.0, 3.0],
            &[],
            true,
            Some((WeightKind::Probability, &[1.0, 3.0])),
            Vce::Ols,
        )
        .unwrap();
        close(fit.v[0][0], 0.5625);
        let explicit = wls(
            &[1.0, 3.0],
            &[],
            true,
            Some((WeightKind::Probability, &[1.0, 3.0])),
            Vce::Robust,
        )
        .unwrap();
        close(explicit.v[0][0], fit.v[0][0]);
    }

    #[test]
    fn zero_weights_drop_rows() {
        let y = [1.0, 99.0, 3.0, 2.0];
        let x = vec![vec![1.0, 5.0, 2.0, 4.0]];
        let w = [1.0, 0.0, 1.0, 1.0];
        let a = wls(&y, &x, true, Some((WeightKind::Analytic, &w)), Vce::Robust).unwrap();
        let b = wls(
            &[1.0, 3.0, 2.0],
            &[vec![1.0, 2.0, 4.0]],
            true,
            None,
            Vce::Robust,
        )
        .unwrap();
        assert_eq!(a.n, 3);
        close_all(&a.v, &b.v);
    }

    #[test]
    fn weight_errors() {
        let y = [1.0, 2.0, 3.0];
        let x = vec![vec![1.0, 2.0, 4.0]];
        let run = |kind, w: &[f64]| wls(&y, &x, true, Some((kind, w)), Vce::Ols).unwrap_err();
        assert_eq!(
            run(WeightKind::Analytic, &[1.0, -1.0, 1.0]),
            EstimateError::NegativeWeight
        );
        assert_eq!(
            run(WeightKind::Frequency, &[1.0, 1.5, 1.0]),
            EstimateError::NonIntegerFrequencyWeight
        );
        assert_eq!(
            run(WeightKind::Frequency, &[1.0, 1.0]),
            EstimateError::LengthMismatch
        );
        assert_eq!(
            wls(&y, &x, true, None, Vce::Cluster(&[1, 1, 1])).unwrap_err(),
            EstimateError::TooFewClusters
        );
        assert_eq!(EstimateError::NegativeWeight.r_code(), 402);
    }

    #[test]
    fn collinear_column_is_omitted_under_robust() {
        let y = [1.0, 3.0, 2.0, 7.0, 5.0];
        let x = vec![
            vec![1.0, 2.0, 3.0, 4.0, 5.0],
            vec![2.0, 4.0, 6.0, 8.0, 10.0],
        ];
        let fit = wls(&y, &x, true, None, Vce::Robust).unwrap();
        assert_eq!(fit.omitted, vec![false, true, false]);
        assert_eq!(fit.v[1][1], 0.0);
        assert_eq!(fit.df_m, 1);
    }
}
