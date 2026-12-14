use std::collections::BTreeMap;

use crate::dist::{chi2_upper_tail, normal_cdf, normal_density};
use crate::linear::solve;
use crate::ols::qr;
use crate::wls::{add_outer, sandwich, validate_and_trim, wald_f, Sample};
use crate::{EstimateError, Vce, WeightKind};

const MAX_ITERATIONS: usize = 300;
const MAX_HALVINGS: usize = 60;
const FORWARD_INCREMENT: f64 = 0.125;
const MAX_FORWARD_SCALE: f64 = 2.0;

pub(crate) struct Contribution {
    pub ll: f64,
    pub d1: f64,
    pub d2: f64,
}

pub(crate) struct Maximum {
    pub b: Vec<f64>,
    pub ll: f64,
    pub neg_hessian_inverse: Vec<Vec<f64>>,
    pub log: Vec<f64>,
}

struct Evaluation {
    ll: f64,
    gradient: Vec<f64>,
    neg_hessian: Vec<Vec<f64>>,
}

fn index(row: &[f64], b: &[f64]) -> f64 {
    row.iter().zip(b).map(|(x, b)| x * b).sum()
}

fn evaluate<M>(rows: &[Vec<f64>], y: &[bool], w: &[f64], b: &[f64], model: &M) -> Evaluation
where
    M: Fn(bool, f64) -> Contribution,
{
    let k = b.len();
    let mut evaluation = Evaluation {
        ll: 0.0,
        gradient: vec![0.0; k],
        neg_hessian: vec![vec![0.0; k]; k],
    };
    for ((row, &outcome), &weight) in rows.iter().zip(y).zip(w) {
        let c = model(outcome, index(row, b));
        evaluation.ll += weight * c.ll;
        evaluation
            .gradient
            .iter_mut()
            .zip(row)
            .for_each(|(g, x)| *g += weight * c.d1 * x);
        add_outer(&mut evaluation.neg_hessian, row, -weight * c.d2);
    }
    evaluation
}

fn inverse(matrix: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let k = matrix.len();
    let columns = (0..k)
        .map(|c| {
            solve(
                matrix,
                &(0..k)
                    .map(|i| f64::from(u8::from(i == c)))
                    .collect::<Vec<_>>(),
            )
        })
        .collect::<Option<Vec<_>>>()?;
    Some(
        (0..k)
            .map(|i| (0..k).map(|j| columns[j][i]).collect())
            .collect(),
    )
}

fn reldif(a: f64, b: f64) -> f64 {
    (a - b).abs() / (b.abs() + 1.0)
}

pub(crate) fn newton_raphson<M>(
    rows: &[Vec<f64>],
    y: &[bool],
    w: &[f64],
    start: Vec<f64>,
    model: M,
) -> Result<Maximum, EstimateError>
where
    M: Fn(bool, f64) -> Contribution,
{
    let mut b = start;
    let mut current = evaluate(rows, y, w, &b, &model);
    let mut log = vec![current.ll];
    for _ in 0..MAX_ITERATIONS {
        let step = solve(&current.neg_hessian, &current.gradient)
            .ok_or(EstimateError::ConvergenceNotAchieved)?;
        let try_scale = |scale: f64| {
            let candidate: Vec<f64> = b.iter().zip(&step).map(|(b, s)| b + scale * s).collect();
            let evaluation = evaluate(rows, y, w, &candidate, &model);
            (candidate, evaluation)
        };
        let mut scale = 1.0;
        let (mut next_b, mut next) = loop {
            let (candidate, evaluation) = try_scale(scale);
            if evaluation.ll >= current.ll || scale < 0.5f64.powi(MAX_HALVINGS as i32) {
                break (candidate, evaluation);
            }
            scale /= 2.0;
        };
        let mut increment = FORWARD_INCREMENT;
        while (1.0..MAX_FORWARD_SCALE).contains(&scale) {
            let (candidate, evaluation) = try_scale(scale + increment);
            if evaluation.ll.is_nan() || evaluation.ll <= next.ll {
                break;
            }
            scale += increment;
            increment *= 2.0;
            (next_b, next) = (candidate, evaluation);
        }
        if !next.ll.is_finite() {
            return Err(EstimateError::ConvergenceNotAchieved);
        }
        let coefficient_change = next_b
            .iter()
            .zip(&b)
            .map(|(a, b)| reldif(*a, *b))
            .fold(0.0, f64::max);
        let ll_change = reldif(next.ll, current.ll);
        let scaled_gradient = solve(&next.neg_hessian, &next.gradient)
            .map(|s| {
                s.iter()
                    .zip(&next.gradient)
                    .map(|(s, g)| s * g)
                    .sum::<f64>()
            })
            .ok_or(EstimateError::ConvergenceNotAchieved)?;
        b = next_b;
        current = next;
        log.push(current.ll);
        if scaled_gradient < 1e-5 && (coefficient_change < 1e-6 || ll_change < 1e-7) {
            let neg_hessian_inverse =
                inverse(&current.neg_hessian).ok_or(EstimateError::ConvergenceNotAchieved)?;
            return Ok(Maximum {
                b,
                ll: current.ll,
                neg_hessian_inverse,
                log,
            });
        }
    }
    Err(EstimateError::ConvergenceNotAchieved)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Logit,
    Probit,
}

fn log_one_plus_exp(t: f64) -> f64 {
    if t > 0.0 {
        t + (-t).exp().ln_1p()
    } else {
        t.exp().ln_1p()
    }
}

impl Link {
    pub fn probability(self, xb: f64) -> f64 {
        match self {
            Link::Logit => 1.0 / (1.0 + (-xb).exp()),
            Link::Probit => normal_cdf(xb),
        }
    }

    fn start(self, mean: f64) -> f64 {
        match self {
            Link::Logit => (mean / (1.0 - mean)).ln(),
            Link::Probit => crate::dist::normal_quantile(mean),
        }
    }

    pub(crate) fn contribution(self, outcome: bool, xb: f64) -> Contribution {
        let sign = if outcome { 1.0 } else { -1.0 };
        match self {
            Link::Logit => {
                let p = self.probability(xb);
                Contribution {
                    ll: -log_one_plus_exp(-sign * xb),
                    d1: f64::from(u8::from(outcome)) - p,
                    d2: -p * (1.0 - p),
                }
            }
            Link::Probit => {
                let z = sign * xb;
                let cdf = normal_cdf(z);
                let mills = if cdf > 0.0 {
                    normal_density(z) / cdf
                } else {
                    -z
                };
                Contribution {
                    ll: cdf.ln(),
                    d1: sign * mills,
                    d2: -mills * (mills + z),
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct BinaryFit {
    pub n: usize,
    pub n_clust: Option<usize>,
    pub b: Vec<f64>,
    pub v: Vec<Vec<f64>>,
    pub omitted: Vec<bool>,
    pub ll: f64,
    pub ll_0: f64,
    pub log: Vec<f64>,
    pub df_m: usize,
    pub chi2: f64,
    pub chi2_p: f64,
    pub r2_p: f64,
}

fn cluster_meat(rows: &[Vec<f64>], scores: &[f64], ids: &[i64]) -> (Vec<Vec<f64>>, usize) {
    let k = rows.first().map_or(0, Vec::len);
    let mut sums: BTreeMap<i64, Vec<f64>> = BTreeMap::new();
    for ((row, score), id) in rows.iter().zip(scores).zip(ids) {
        let entry = sums.entry(*id).or_insert_with(|| vec![0.0; k]);
        entry.iter_mut().zip(row).for_each(|(s, x)| *s += score * x);
    }
    let mut meat = vec![vec![0.0; k]; k];
    sums.values().for_each(|u| add_outer(&mut meat, u, 1.0));
    (meat, sums.len())
}

pub fn binary_ml(
    y: &[f64],
    x: &[Vec<f64>],
    constant: bool,
    link: Link,
    weights: Option<(WeightKind, &[f64])>,
    vce: Vce,
) -> Result<BinaryFit, EstimateError> {
    let Sample { y, x, w, clusters } = validate_and_trim(y, x, weights, vce)?;
    let frequency = matches!(weights, Some((WeightKind::Frequency, _)));
    let vce = match (&clusters, weights) {
        (Some(ids), _) => Vce::Cluster(ids),
        (None, Some((WeightKind::Probability, _))) => Vce::Robust,
        _ => vce,
    };
    let n = y.len();
    let n_eff = if frequency { w.iter().sum() } else { n as f64 };
    let outcome: Vec<bool> = y.iter().map(|&v| v != 0.0).collect();
    let successes = outcome.iter().filter(|&&o| o).count();
    if successes == 0 || successes == n {
        return Err(EstimateError::OutcomeDoesNotVary);
    }
    let success_share = outcome
        .iter()
        .zip(&w)
        .filter(|(o, _)| **o)
        .map(|(_, w)| w)
        .sum::<f64>()
        / w.iter().sum::<f64>();
    let mut columns = x.to_vec();
    if constant {
        columns.push(vec![1.0; n]);
    }
    let total = columns.len();
    let kept = qr(&columns).kept;
    let has_constant = constant && kept.last() == Some(&(total - 1));
    let rows: Vec<Vec<f64>> = (0..n)
        .map(|i| kept.iter().map(|&c| columns[c][i]).collect())
        .collect();
    let mut start = vec![0.0; kept.len()];
    if has_constant {
        if let Some(last) = start.last_mut() {
            *last = link.start(success_share);
        }
    }
    let model = |o: bool, xb: f64| link.contribution(o, xb);
    let ll_0 = evaluate(&rows, &outcome, &w, &start, &model).ll;
    let maximum = newton_raphson(&rows, &outcome, &w, start, model)?;
    let df_m = kept.len() - usize::from(has_constant);

    let scores: Vec<f64> = rows
        .iter()
        .zip(&outcome)
        .map(|(row, &o)| link.contribution(o, index(row, &maximum.b)).d1)
        .collect();
    if maximum.ll > -1e-5 {
        return Err(EstimateError::PerfectPrediction);
    }
    let (core, n_clust) = match vce {
        Vce::Ols => (maximum.neg_hessian_inverse.clone(), None),
        Vce::Robust => {
            let mut meat = vec![vec![0.0; kept.len()]; kept.len()];
            for ((row, score), weight) in rows.iter().zip(&scores).zip(&w) {
                let factor = if frequency { *weight } else { weight * weight };
                add_outer(&mut meat, row, factor * score * score);
            }
            (
                sandwich(&maximum.neg_hessian_inverse, &meat, n_eff / (n_eff - 1.0)),
                None,
            )
        }
        Vce::Cluster(ids) => {
            let weighted: Vec<f64> = scores.iter().zip(&w).map(|(s, w)| s * w).collect();
            let (meat, g) = cluster_meat(&rows, &weighted, ids);
            if g < 2 {
                return Err(EstimateError::TooFewClusters);
            }
            let gf = g as f64;
            (
                sandwich(&maximum.neg_hessian_inverse, &meat, gf / (gf - 1.0)),
                Some(g),
            )
        }
    };
    let chi2 = match vce {
        Vce::Ols if constant => 2.0 * (maximum.ll - ll_0),
        _ => wald_f(&maximum.b[..df_m], &core) * df_m as f64,
    };

    let mut b = vec![0.0; total];
    let mut v = vec![vec![0.0; total]; total];
    let mut omitted = vec![true; total];
    for (i, &ci) in kept.iter().enumerate() {
        b[ci] = maximum.b[i];
        omitted[ci] = false;
        for (j, &cj) in kept.iter().enumerate() {
            v[ci][cj] = core[i][j];
        }
    }
    Ok(BinaryFit {
        n: n_eff as usize,
        n_clust,
        b,
        v,
        omitted,
        ll: maximum.ll,
        ll_0,
        log: maximum.log,
        df_m,
        chi2,
        chi2_p: chi2_upper_tail(chi2, df_m as f64),
        r2_p: 1.0 - maximum.ll / ll_0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dist::normal_quantile;

    fn close(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol * b.abs().max(1.0), "{a} vs {b}");
    }

    fn saturated_data() -> (Vec<f64>, Vec<Vec<f64>>) {
        let x = [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0];
        let y = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0];
        (y.to_vec(), vec![x.to_vec()])
    }

    fn bernoulli_ll(successes: f64, n: f64) -> f64 {
        let p = successes / n;
        successes * p.ln() + (n - successes) * (1.0 - p).ln()
    }

    #[test]
    fn logit_saturated_binary_regressor_is_exact() {
        let (y, x) = saturated_data();
        let fit = binary_ml(&y, &x, true, Link::Logit, None, Vce::Ols).unwrap();
        let logit = |p: f64| (p / (1.0 - p)).ln();
        let (p0, p1) = (0.2, 4.0 / 6.0);
        close(fit.b[1], logit(p0), 1e-8);
        close(fit.b[0], logit(p1) - logit(p0), 1e-8);
        let var0 = 1.0 / (5.0 * p0 * (1.0 - p0));
        let var1 = 1.0 / (6.0 * p1 * (1.0 - p1));
        close(fit.v[1][1], var0, 1e-8);
        close(fit.v[0][0], var0 + var1, 1e-8);
        close(fit.v[0][1], -var0, 1e-8);
        close(
            fit.ll,
            bernoulli_ll(1.0, 5.0) + bernoulli_ll(4.0, 6.0),
            1e-12,
        );
        close(fit.ll_0, bernoulli_ll(5.0, 11.0), 1e-12);
        close(fit.chi2, 2.0 * (fit.ll - fit.ll_0), 1e-12);
        assert_eq!((fit.n, fit.df_m), (11, 1));
        assert_eq!(fit.log[0], fit.ll_0);
    }

    #[test]
    fn probit_saturated_binary_regressor_is_exact() {
        let (y, x) = saturated_data();
        let fit = binary_ml(&y, &x, true, Link::Probit, None, Vce::Ols).unwrap();
        let (p0, p1) = (0.2, 4.0 / 6.0);
        let (z0, z1) = (normal_quantile(p0), normal_quantile(p1));
        close(fit.b[1], z0, 1e-8);
        close(fit.b[0], z1 - z0, 1e-8);
        let var = |p: f64, z: f64, n: f64| p * (1.0 - p) / (n * normal_density(z).powi(2));
        close(fit.v[1][1], var(p0, z0, 5.0), 1e-8);
        close(fit.v[0][0], var(p0, z0, 5.0) + var(p1, z1, 6.0), 1e-8);
        close(
            fit.ll,
            bernoulli_ll(1.0, 5.0) + bernoulli_ll(4.0, 6.0),
            1e-12,
        );
    }

    #[test]
    fn score_is_zero_at_optimum_with_continuous_regressor() {
        let x = vec![vec![0.5, 1.2, 2.0, 2.2, 3.1, 3.3, 4.0, 4.8, 5.5, 6.1]];
        let y = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 1.0];
        for link in [Link::Logit, Link::Probit] {
            let fit = binary_ml(&y, &x, true, link, None, Vce::Ols).unwrap();
            let mut gradient = [0.0, 0.0];
            for i in 0..y.len() {
                let xb = fit.b[0] * x[0][i] + fit.b[1];
                let d1 = link.contribution(y[i] != 0.0, xb).d1;
                gradient[0] += d1 * x[0][i];
                gradient[1] += d1;
            }
            assert!(gradient.iter().all(|g| g.abs() < 1e-6), "{gradient:?}");
            assert!(fit.ll > fit.ll_0 && fit.r2_p > 0.0 && fit.r2_p < 1.0);
            assert!(fit.log.windows(2).all(|w| w[1] >= w[0]));
        }
    }

    #[test]
    fn robust_and_cluster_constant_only_hand_values() {
        let y = [1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0];
        let p = 3.0 / 8.0;
        let information = 8.0 * p * (1.0 - p);
        let robust = binary_ml(&y, &[], true, Link::Logit, None, Vce::Robust).unwrap();
        close(robust.v[0][0], 8.0 / 7.0 / information, 1e-10);
        let ids = [1, 1, 1, 1, 2, 2, 2, 2];
        let cluster = binary_ml(&y, &[], true, Link::Logit, None, Vce::Cluster(&ids)).unwrap();
        let (u1, u2) = (2.0 - 4.0 * p, 1.0 - 4.0 * p);
        close(
            cluster.v[0][0],
            2.0 * (u1 * u1 + u2 * u2) / information.powi(2),
            1e-10,
        );
        assert_eq!(cluster.n_clust, Some(2));
    }

    #[test]
    fn fweights_equal_replicated_rows() {
        let x = [0.5, 1.2, 2.0, 2.2, 3.1, 3.3, 4.0];
        let y = [0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0];
        let w = [2.0, 1.0, 3.0, 1.0, 2.0, 1.0, 2.0];
        let ids = [1, 1, 2, 2, 3, 3, 3];
        let repeat = |v: &[f64]| -> Vec<f64> {
            v.iter()
                .zip(&w)
                .flat_map(|(a, n)| std::iter::repeat(*a).take(*n as usize))
                .collect()
        };
        let repeated_ids: Vec<i64> = ids
            .iter()
            .zip(&w)
            .flat_map(|(a, n)| std::iter::repeat(*a).take(*n as usize))
            .collect();
        let weights = Some((WeightKind::Frequency, &w[..]));
        for link in [Link::Logit, Link::Probit] {
            for (vce, long_vce) in [
                (Vce::Ols, Vce::Ols),
                (Vce::Robust, Vce::Robust),
                (Vce::Cluster(&ids), Vce::Cluster(&repeated_ids)),
            ] {
                let weighted = binary_ml(&y, &[x.to_vec()], true, link, weights, vce).unwrap();
                let long =
                    binary_ml(&repeat(&y), &[repeat(&x)], true, link, None, long_vce).unwrap();
                assert_eq!(weighted.n, 12);
                assert_eq!(weighted.n, long.n);
                close(weighted.ll, long.ll, 1e-10);
                close(weighted.ll_0, long.ll_0, 1e-10);
                close(weighted.chi2, long.chi2, 1e-8);
                for (a, b) in weighted.b.iter().zip(&long.b) {
                    close(*a, *b, 1e-8);
                }
                for (a, b) in weighted.v.iter().flatten().zip(long.v.iter().flatten()) {
                    close(*a, *b, 1e-8);
                }
            }
        }
    }

    #[test]
    fn pweight_constant_only_sandwich_hand_value() {
        let y = [1.0, 0.0, 0.0, 1.0, 1.0, 0.0];
        let w = [1.0, 2.0, 3.0, 1.5, 0.5, 2.0];
        let total: f64 = w.iter().sum();
        let p = (1.0 + 1.5 + 0.5) / total;
        let information = total * p * (1.0 - p);
        let meat: f64 = y.iter().zip(&w).map(|(y, w)| (w * (y - p)).powi(2)).sum();
        let expected = 6.0 / 5.0 * meat / information.powi(2);
        let weights = Some((WeightKind::Probability, &w[..]));
        for vce in [Vce::Ols, Vce::Robust] {
            let fit = binary_ml(&y, &[], true, Link::Logit, weights, vce).unwrap();
            close(fit.b[0], (p / (1.0 - p)).ln(), 1e-8);
            close(fit.v[0][0], expected, 1e-8);
            assert_eq!(fit.n, 6);
        }
        let scaled: Vec<f64> = w.iter().map(|w| w * 10.0).collect();
        let fit = binary_ml(
            &y,
            &[],
            true,
            Link::Logit,
            Some((WeightKind::Probability, &scaled)),
            Vce::Ols,
        )
        .unwrap();
        close(fit.v[0][0], expected, 1e-8);
    }

    #[test]
    fn collinear_regressor_is_omitted() {
        let x = vec![vec![0.0, 1.0, 2.0, 3.0, 4.0], vec![0.0, 2.0, 4.0, 6.0, 8.0]];
        let y = [0.0, 1.0, 0.0, 1.0, 1.0];
        let fit = binary_ml(&y, &x, true, Link::Logit, None, Vce::Ols).unwrap();
        assert_eq!(fit.omitted, vec![false, true, false]);
        assert_eq!(fit.df_m, 1);
    }

    #[test]
    fn errors() {
        let constant_outcome = binary_ml(&[1.0, 1.0], &[], true, Link::Logit, None, Vce::Ols);
        assert_eq!(constant_outcome, Err(EstimateError::OutcomeDoesNotVary));
        let separated = binary_ml(
            &[0.0, 0.0, 1.0, 1.0],
            &[vec![1.0, 2.0, 3.0, 4.0]],
            true,
            Link::Logit,
            None,
            Vce::Ols,
        );
        assert_eq!(separated, Err(EstimateError::PerfectPrediction));
    }
}
