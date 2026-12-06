# opendo-estimate

Part of the opendo workspace. See the root README.

## OLS (T060)

`ols` fits least squares by Householder QR and drops collinear columns (flagged in `omitted`). `EStore::from_ols` builds the `e()` scalars, macros, `b` and `V`. `coefficient_table` renders the Stata-style coefficient table. The `regress` command wiring waits on the commands data layer (T051).

## Factor variables and time-series operators (T062)

`parse_terms` parses specs such as `i.a##c.x`, `ib3.a`, `ibn.a`, `2.a`, `a#b`, `L(1/3).y`, `D2.y` into terms. `TsSet` (tsset/xtset keys, `delta`) applies `L.`, `F.`, `D.`, `S.` with gaps and panel boundaries giving missing values. `expand` builds the design columns with Stata-style labels (`2.rep78`, `1b.x`, `c.x#c.z`); base-level columns are flagged `base` and carry no estimate. Factor values must be integers in 0..32740 (r(452)). Time-series operators on `i.` factors are rejected.
## Weights and variance estimators (T061)

`wls(y, x, constant, weights, vce)` fits weighted least squares with `fweight`, `aweight` or `pweight` and returns a `WlsFit` with `b`, `v`, `omitted`, `rss`, `mss`, `df_m`, `df_r`, `r2`, `r2_a`, `f` (Wald), `rmse`, the observation count `n`, the weighted count `n_eff` and the cluster count. `Vce::Ols` uses `s2 (X'WX)^-1`, `Vce::Robust` the HC1 sandwich scaled by `N/(N-k)`, and `Vce::Cluster(ids)` the cluster sandwich scaled by `G/(G-1) (N-1)/(N-k)` with `df_r = G-1`. `pweight` always uses the robust estimator. `aweight` and `pweight` are rescaled to sum to the observation count; zero weights drop the row. The log-likelihood is not computed for weighted fits. Stata comparison values are pending a maintainer run of real Stata.
