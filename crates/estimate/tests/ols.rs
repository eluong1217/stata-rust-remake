use opendo_estimate::{coefficient_table, ols, t_quantile, t_two_sided_p, EStore};

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-8 * b.abs().max(1.0)
}

fn simple() -> opendo_estimate::OlsFit {
    let x = vec![vec![1.0, 2.0, 3.0, 4.0, 5.0]];
    ols(&[2.0, 4.0, 5.0, 4.0, 5.0], &x, true).unwrap()
}

#[test]
fn simple_regression_matches_hand_computation() {
    let fit = simple();
    assert!(close(fit.b[0], 0.6));
    assert!(close(fit.b[1], 2.2));
    assert!(close(fit.rss, 2.4));
    assert!(close(fit.r2, 0.6));
    assert!(close(fit.v[0][0].sqrt(), (0.8f64 / 10.0).sqrt()));
    assert_eq!((fit.df_m, fit.df_r), (1, 3));
    assert!(close(fit.r2_a, 1.0 - 0.4 * 4.0 / 3.0));
    assert!(close(fit.f, 4.5));
}

#[test]
fn distributions_match_known_values() {
    assert!(close(t_quantile(0.05, 3.0), 3.182446305));
    assert!((t_two_sided_p(3.182446305, 3.0) - 0.05).abs() < 1e-8);
}

#[test]
fn collinear_column_is_omitted() {
    let x = vec![
        vec![1.0, 2.0, 3.0, 4.0, 5.0],
        vec![2.0, 4.0, 6.0, 8.0, 10.0],
    ];
    let fit = ols(&[2.0, 4.0, 5.0, 4.0, 5.0], &x, true).unwrap();
    assert_eq!(fit.omitted, vec![false, true, false]);
    assert!(close(fit.b[0], 0.6));
    assert_eq!(fit.df_m, 1);
}

#[test]
fn no_constant_uses_uncentered_r2() {
    let x = vec![vec![1.0, 2.0, 3.0]];
    let fit = ols(&[2.0, 4.0, 6.0], &x, false).unwrap();
    assert!(close(fit.b[0], 2.0));
    assert!(close(fit.r2, 1.0));
}

#[test]
fn estore_holds_results() {
    let fit = simple();
    let store = EStore::from_ols(&fit, "y", vec!["x".into(), "_cons".into()]);
    assert_eq!(store.scalars["N"], 5.0);
    assert!(close(store.scalars["r2"], 0.6));
    assert_eq!(store.macros["cmd"], "regress");
    assert_eq!(store.b.len(), 2);
}

#[test]
fn table_has_stata_layout() {
    let fit = simple();
    let table = coefficient_table(&fit, "y", &["x".into(), "_cons".into()], 95.0);
    let lines: Vec<&str> = table.lines().collect();
    assert_eq!(lines[0].len(), 78);
    assert!(lines[2].starts_with("-------------+"));
    assert!(lines[3].starts_with("           x |"));
    assert!(lines[3].contains(".6"));
    assert!(lines[4].contains("2.2"));
}

#[test]
fn t_quantile_is_accurate_to_ten_digits() {
    assert!((t_quantile(0.05, 6.0) - 2.446_911_851_144_979).abs() < 1e-11);
}
