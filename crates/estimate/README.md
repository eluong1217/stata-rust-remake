# opendo-estimate

Part of the opendo workspace. See the root README.

## OLS (T060)

`ols` fits least squares by Householder QR and drops collinear columns (flagged in `omitted`). `EStore::from_ols` builds the `e()` scalars, macros, `b` and `V`. `coefficient_table` renders the Stata-style coefficient table. The `regress` command wiring waits on the commands data layer (T051).

## regress (T060b)

`register_regress` adds `regress depvar indepvars [if] [in] [, noconstant level(#)]`. It lives in this crate because commands cannot depend on estimate under `cargo xtask check-layers`. Rows outside `if`/`in` or with any missing value are dropped (listwise). Results go to `DataState::estimates` as a boxed `EStore` (downcast to read). With `quietly` nothing prints but results are stored. Errors: `r(100)` no varlist, `r(111)` unknown variable, `r(109)` string variable, `r(198)` bad option or level outside 10..99.99, `r(2000)` no observations, `r(101)` weights. Unverified against Stata 13.1 (pending `regress_basic` output): ANOVA header column widths and spacing, `Root MSE` number format, `F(` field widths, `reg` abbreviation length of 3, and the option abbreviations `nocons`/`l`.
