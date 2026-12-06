# opendo-estimate

Part of the opendo workspace. See the root README.

## OLS (T060)

`ols` fits least squares by Householder QR and drops collinear columns (flagged in `omitted`). `EStore::from_ols` builds the `e()` scalars, macros, `b` and `V`. `coefficient_table` renders the Stata-style coefficient table. The `regress` command wiring waits on the commands data layer (T051).

## Factor variables and time-series operators (T062)

`parse_terms` parses specs such as `i.a##c.x`, `ib3.a`, `ibn.a`, `2.a`, `a#b`, `L(1/3).y`, `D2.y` into terms. `TsSet` (tsset/xtset keys, `delta`) applies `L.`, `F.`, `D.`, `S.` with gaps and panel boundaries giving missing values. `expand` builds the design columns with Stata-style labels (`2.rep78`, `1b.x`, `c.x#c.z`); base-level columns are flagged `base` and carry no estimate. Factor values must be integers in 0..32740 (r(452)). Time-series operators on `i.` factors are rejected.
