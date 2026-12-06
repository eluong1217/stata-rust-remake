# opendo-estimate

Part of the opendo workspace. See the root README.

## OLS (T060)

`ols` fits least squares by Householder QR and drops collinear columns (flagged in `omitted`). `EStore::from_ols` builds the `e()` scalars, macros, `b` and `V`. `coefficient_table` renders the Stata-style coefficient table. The `regress` command wiring waits on the commands data layer (T051).
