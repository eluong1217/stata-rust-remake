use crate::dist::ln_gamma;

fn lower_series(a: f64, x: f64) -> f64 {
    let (mut term, mut sum, mut ap) = (1.0 / a, 1.0 / a, a);
    for _ in 0..1000 {
        ap += 1.0;
        term *= x / ap;
        sum += term;
        if term.abs() < sum.abs() * 1e-16 {
            break;
        }
    }
    sum * (-x + a * x.ln() - ln_gamma(a)).exp()
}

fn upper_fraction(a: f64, x: f64) -> f64 {
    let tiny = 1e-300;
    let mut b = x + 1.0 - a;
    let mut c = 1.0 / tiny;
    let mut d = 1.0 / b;
    let mut h = d;
    for i in 1..1000 {
        let i = f64::from(i);
        let an = -i * (i - a);
        b += 2.0;
        d = an * d + b;
        d = if d.abs() < tiny { 1.0 / tiny } else { 1.0 / d };
        c = b + an / c;
        if c.abs() < tiny {
            c = tiny;
        }
        let delta = d * c;
        h *= delta;
        if (delta - 1.0).abs() < 1e-16 {
            break;
        }
    }
    h * (-x + a * x.ln() - ln_gamma(a)).exp()
}

pub fn chi2_upper_tail(x: f64, df: f64) -> f64 {
    if x.is_nan() || df <= 0.0 {
        return f64::NAN;
    }
    if x <= 0.0 {
        return 1.0;
    }
    let (a, half) = (df / 2.0, x / 2.0);
    if half < a + 1.0 {
        1.0 - lower_series(a, half)
    } else {
        upper_fraction(a, half)
    }
}

pub fn normal_two_sided_p(z: f64) -> f64 {
    chi2_upper_tail(z * z, 1.0)
}

pub fn normal_quantile(two_sided_p: f64) -> f64 {
    let (mut lo, mut hi) = (0.0, 40.0);
    for _ in 0..200 {
        let mid = (lo + hi) / 2.0;
        if normal_two_sided_p(mid) > two_sided_p {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_values() {
        assert!((normal_quantile(0.05) - 1.959963984540054).abs() < 1e-8);
        assert!((normal_two_sided_p(1.0) - 0.3173105078629141).abs() < 1e-9);
        assert!((chi2_upper_tail(2.0, 2.0) - (-1.0f64).exp()).abs() < 1e-9);
        assert!((chi2_upper_tail(30.0, 2.0) - (-15.0f64).exp()).abs() < 1e-15);
        assert_eq!(chi2_upper_tail(0.0, 3.0), 1.0);
    }
}
