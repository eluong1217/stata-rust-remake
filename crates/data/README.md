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

I/O:

- `dataset_from_dta` / `dataset_to_dta`: convert an `opendo_dta::DtaFile` to and from a `Dataset`, keeping variable metadata, value-label tables, characteristics, dataset label, sort order, and extended missing codes. `dataset_to_dta` writes little-endian files with an empty timestamp for the requested release. Dataset and variable notes are written as `note0`/`noteN` characteristics; on read they become notes (`note0` is derived and dropped). Binary strL values cannot be held in a text column and give `IoError::BinaryStrL`.
- `read_csv` / `write_csv`: header row required; empty, `.` and `.a`-`.z` cells are numeric missing; all-numeric columns become the smallest of byte/int/long/double, other columns `str#` or `strL` (over 2045 bytes). Unusable or duplicate headers become `v#`. Extended missing codes are written as `.a`-`.z`, system missing as an empty cell.
- `read_parquet` / `write_parquet`: Arrow types map to Stata types (booleans to byte, 64-bit and unsigned integers to double, strings to `str#`/`strL`); nulls are missing. Labels, formats and extended missing codes are not stored in Parquet.
- `IoError`: typed errors with `return_code()`.
