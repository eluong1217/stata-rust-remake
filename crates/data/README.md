# opendo-data

Arrow-backed in-memory dataset model.

- `Dataset`: ordered variables, one Arrow array per variable, observation count, dataset label, notes, characteristics, and sort state.
- `Variable`: name, `StorageType`, display format, variable label, value-label name, notes, characteristics.
- `StorageType`: `byte`, `int`, `long`, `float`, `double`, `str#` (1-2045), `strL`, with Arrow type mapping and default formats.
- `DataError`: typed errors with Stata-style `r()` codes via `return_code()`.

- `Frames`: named frames (each a `Dataset`), a current frame, and `preserve`/`restore` snapshots sharing Arrow buffers, so preserving does not copy row data. `FrameError` carries `return_code()`.
- `MissingCode`: `.` and `.a`-`.z`, with the dta sentinel for each numeric storage type.
- `NumericValue`: a number or a missing code, totally ordered: every number < `.` < `.a` < ... < `.z`; `-0` equals `0`; NaN and infinities read as `.`.
- `NumericColumn`: reads `NumericValue`s from any numeric Arrow column; `numeric_array` builds one.
- `sort_order`: stable sort permutation over numeric and string keys. Strings compare bytewise, so `""` (string missing) sorts first.

Missing values are encoding-neutral in columns: a numeric missing is an Arrow null, and the value slot under the null holds the dta sentinel of its code (byte 101-127, int 32741-32767, long 2147483621-2147483647, float `0x7f000000 + k*0x800`, double `0x7fe0000000000000 + k*2^40`). A null whose slot holds anything else is `.`. Non-null sentinel values are also read as missing.
