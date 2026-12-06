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
## Panel models (T065)

`register_panel` adds `xtset panelvar [timevar]`, `xtreg depvar indepvars [if] [in] [, fe re level(#)]` (default `re`) and `areg depvar indepvars [if] [in], absorb(varname) [level(#)]`. `fixed_effects` runs OLS on `y - ybar_i + ybar` (same slopes and `V` as the dummy-variable regression, `df_r = N - G - k`); `_cons` is the grand-mean intercept. Time-invariant regressors are omitted under `fe`. `random_effects` uses Swamy-Arora: `sigma_e^2` from the within fit, `sigma_u^2 = rss_between/(G - K) - sigma_e^2/T_harmonic` (truncated at 0), `theta_i = 1 - sqrt(sigma_e^2/(T_i sigma_u^2 + sigma_e^2))`, then OLS on the theta-demeaned data with `V = rss*/(N - K) (X*'X*)^-1`, z statistics and a Wald chi2. R-squared within/between/overall are squared correlations. `chi2_upper_tail`, `normal_two_sided_p` and `normal_quantile` back the z tables. `xtset` stores the panel and time variable in the dataset chars `_TSpanel` and `_TStvar`. Only the default VCE is supported; weights give `r(101)`. Errors: `r(459)` panel variable not set, `r(198)` bad option or missing `absorb()`, `r(2001)` too few observations. Unverified against Stata 13.1 (pending `panel_models` output): `sigma_u` under `fe` (taken as the SD of `u_i` over groups), the RE variance scale (`rss*/(N-K)` rather than `sigma_e^2`), the harmonic mean `T` in `sigma_u^2` for unbalanced panels, all header and table layouts, the `xtset` display and char names, and the `areg` absorbed F line.
