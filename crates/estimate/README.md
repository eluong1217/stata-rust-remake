# opendo-estimate

Part of the opendo workspace. See the root README.

## OLS (T060)

`ols` fits least squares by Householder QR and drops collinear columns (flagged in `omitted`). `EStore::from_ols` builds the `e()` scalars, macros, `b` and `V`. `coefficient_table` renders the Stata-style coefficient table. The `regress` command wiring waits on the commands data layer (T051).

## Weights and variance estimators (T061)

`wls(y, x, constant, weights, vce)` fits weighted least squares with `fweight`, `aweight` or `pweight` and returns a `WlsFit` with `b`, `v`, `omitted`, `rss`, `mss`, `df_m`, `df_r`, `r2`, `r2_a`, `f` (Wald), `rmse`, the observation count `n`, the weighted count `n_eff` and the cluster count. `Vce::Ols` uses `s2 (X'WX)^-1`, `Vce::Robust` the HC1 sandwich scaled by `N/(N-k)`, and `Vce::Cluster(ids)` the cluster sandwich scaled by `G/(G-1) (N-1)/(N-k)` with `df_r = G-1`. `pweight` always uses the robust estimator. `aweight` and `pweight` are rescaled to sum to the observation count; zero weights drop the row. The log-likelihood is not computed for weighted fits. Stata comparison values are pending a maintainer run of real Stata.
