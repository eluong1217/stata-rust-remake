# opendo-estimate

Part of the opendo workspace. See the root README.

## OLS (T060)

`ols` fits least squares by Householder QR and drops collinear columns (flagged in `omitted`). `EStore::from_ols` builds the `e()` scalars, macros, `b` and `V`. `coefficient_table` renders the Stata-style coefficient table. The `regress` command wiring waits on the commands data layer (T051).

## Factor variables and time-series operators (T062)

`parse_terms` parses specs such as `i.a##c.x`, `ib3.a`, `ibn.a`, `2.a`, `a#b`, `L(1/3).y`, `D2.y` into terms. `TsSet` (tsset/xtset keys, `delta`) applies `L.`, `F.`, `D.`, `S.` with gaps and panel boundaries giving missing values. `expand` builds the design columns with Stata-style labels (`2.rep78`, `1b.x`, `c.x#c.z`); base-level columns are flagged `base` and carry no estimate. Factor values must be integers in 0..32740 (r(452)). Time-series operators on `i.` factors are rejected.
## Weights and variance estimators (T061)

`wls(y, x, constant, weights, vce)` fits weighted least squares with `fweight`, `aweight` or `pweight` and returns a `WlsFit` with `b`, `v`, `omitted`, `rss`, `mss`, `df_m`, `df_r`, `r2`, `r2_a`, `f` (Wald), `rmse`, the observation count `n`, the weighted count `n_eff` and the cluster count. `Vce::Ols` uses `s2 (X'WX)^-1`, `Vce::Robust` the HC1 sandwich scaled by `N/(N-k)`, and `Vce::Cluster(ids)` the cluster sandwich scaled by `G/(G-1) (N-1)/(N-k)` with `df_r = G-1`. `pweight` always uses the robust estimator. `aweight` and `pweight` are rescaled to sum to the observation count; zero weights drop the row. The log-likelihood is not computed for weighted fits. Stata comparison values are pending a maintainer run of real Stata.
## regress (T060b)

`register_regress` adds `regress depvar indepvars [if] [in] [, noconstant level(#)]`. It lives in this crate because commands cannot depend on estimate under `cargo xtask check-layers`. Rows outside `if`/`in` or with any missing value are dropped (listwise). Results go to `DataState::estimates` as a boxed `EStore` (downcast to read). With `quietly` nothing prints but results are stored. Errors: `r(100)` no varlist, `r(111)` unknown variable, `r(109)` string variable, `r(198)` bad option or level outside 10..99.99, `r(2000)` no observations, `r(101)` weights. Unverified against Stata 13.1 (pending `regress_basic` output): ANOVA header column widths and spacing, `Root MSE` number format, `F(` field widths, `reg` abbreviation length of 3, and the option abbreviations `nocons`/`l`.

## Post-estimation (T063)

`register_postestimation` adds `predict newvar [if] [in] [, xb residuals]`, `test`, `lincom` and `estimates store|restore name`. They read the `EStore` in `DataState::estimates` (r(301) when none). `predict` is missing for rows with a missing regressor or depvar and for rows outside `if`/`in`; the new variable is a `float`. `test` takes a coefficient list (joint zero), `a = b`, or parenthesised equations, and runs the F test `(Rb-r)'(RVR')^-1(Rb-r)/q` on `e(df_r)`; it sets `r(F)`, `r(df)`, `r(df_r)`, `r(p)`. Linear expressions use `[k*]coef` terms joined by `+`/`-` plus constants. Redundant or singular restrictions give r(498). `lincom exp [, level(#)]` prints one coefficient row and sets `r(estimate)`, `r(se)`, `r(df)`. `estimates store` clones the current result into `DataState::stored_estimates`; `restore` copies it back (r(111) if unknown). Unverified against Stata 13.1 (pending `postestimation` output): the constraint line and `F(`/`Prob > F` spacing, the `(1)` row label in `lincom`, and the set of `r()` scalars. Not yet supported: `predict` options other than `xb`/`residuals`, `test` with `accumulate`, `estimates dir/drop/table`, `e(sample)`.
