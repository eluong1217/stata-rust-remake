# opendo-data

Arrow-backed in-memory dataset model.

- `Dataset`: ordered variables, one Arrow array per variable, observation count, dataset label, notes, characteristics, and sort state.
- `Variable`: name, `StorageType`, display format, variable label, value-label name, notes, characteristics.
- `StorageType`: `byte`, `int`, `long`, `float`, `double`, `str#` (1-2045), `strL`, with Arrow type mapping and default formats.
- `DataError`: typed errors with Stata-style `r()` codes via `return_code()`.

Numeric missing values are Arrow nulls for now; extended missing values arrive with T021.
- `Frames`: named frames (each a `Dataset`), a current frame, and `preserve`/`restore` snapshots sharing Arrow buffers, so preserving does not copy row data. `FrameError` carries `return_code()`.
