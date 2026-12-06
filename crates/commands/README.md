# opendo-commands

Part of the opendo workspace. See the root README.

## Command registry

`StataCommand<S>` describes one command: its full `name`, `min_abbrev` (shortest accepted prefix length), a `syntax` spec string, and `run`, which receives the parsed `Command`, the front end's state `S` and the runtime `Context`. `Registry<S>` holds commands. `resolve(word)` prefers an exact name, then the first registered command whose name starts with `word` and whose minimum abbreviation is met. `execute(text, state, context)` parses the line with `parse_command` (parse errors are `r(198)`), resolves the name and calls the handler. Unknown names fail with `command X not implemented`, `r(199)`. Front ends call `execute` from their `opendo_lang::Host`, so `run_source` reports the file and line.

## Structural data commands

`DataState` holds the dataset and the text a command printed. `register_structural` adds `clear`, `count`, `drop`, `keep`, `rename` and `order` to a `Registry<DataState>`. `if` and `in` select rows; a missing value in an `if` expression counts as true, as in Stata. `rename` applies a group atomically. `order` supports `first` (default), `last`, `before()`, `after()` and `alphabetic`. `count` prints four spaces then the number, and `drop` or `keep` with `if`/`in` print `(N observations deleted)`, both as observed in Stata 13.1. `count` does not yet store `r(N)`; that arrives with returned results.

## Value and ordering commands

`register_generation` adds `generate` and `replace`; `register_sorting` adds `sort` and `gsort`. `generate` takes an optional storage type (default `float`, or `str#` sized to the longest value), leaves rows outside `if`/`in` missing, and prints `(N missing values generated)`. `replace` keeps the variable's type, promotes it when a value does not fit (unless `nopromote`), and prints `(N real changes made)`, `(N real changes made, M to missing)` or `(N changes made)` for strings. `sort` is stable and records the sort keys; `gsort` accepts `+`/`-` prefixes and `mfirst`, puts missing values last unless `mfirst`, and records the leading ascending keys as the sort order (inferred from one Stata run). The message formats and the `gsort` behaviours are written from memory of Stata and wait on the `data_generate_sort` corpus case.

## use and save

`register_io` adds `use` and `save`, which go through the DTA bridge and write format 117. `use [varlist] [if] [in] using file` and `use file` add `.dta` when there is no extension. Without `clear`, `use` fails with `r(4)` when `DataState::changed` is set (every modifying command sets it; `use` and `save` clear it). A missing file is `r(601)`, an unreadable or non-Stata file `r(610)`. `save file [, replace]` fails with `r(602)` if the file exists and prints `file X.dta saved`. `DataState::directory` sets the folder relative paths resolve against. The `r(4)`-versus-`r(601)` order, the `r(610)` code and `use ... if/in using` are written from memory and wait on the `data_use_save` corpus case.

## describe and list

`register_describe` adds `describe` (header, variable table, `Sorted by:` line and the changed-since-saved note; `describe varlist`, `describe, short`) and `list` (boxed table with `if`, `in`, a varlist and `noobs`). `DataState::source` and `timestamp` carry the file name and the `.dta` timestamp shown in the `describe` header. Cell text goes through the display-format engine for `%w.dg`, `%w.df` and `%ws`/`%-ws`; other formats fall back to `%9.0g` rules. `size:` is observations times the bytes per observation. Verified against Stata 13.1 logs: describe layout and list boxes for five observations. Written from memory and unverified: the `separator(5)` line every five observations, the `noobs` margin, the dataset label column, `describe, short` contents, and lines wider than the 115-column linesize (no wrapped layout yet). `clean` is not implemented.

## Descriptive statistics

`register_statistics` adds `summarize`, `tabulate` and `tabstat`. `summarize [varlist] [if] [in] [, detail]` prints the Obs/Mean/Std. Dev./Min/Max table (string variables show 0 observations; no observations is `r(2000)`) or, with `detail`, percentiles, the four smallest and largest values, variance, skewness and kurtosis. Number text follows the 8-character `%9.0g` rules seen in the `example_summarize` Stata 13.1 log, including zero-padded scientific notation (`2.50e+37`); that case is replayed by `tests/statistics.rs`. Percentiles use Stata's rule (average the two neighbours when `n*p/100` is whole). `tabulate varname` prints Freq./Percent/Cum. (value labels unless `nolabel`; `missing` keeps missing values); `tabulate var1 var2` prints a count cross-tab with totals. `tabstat varlist [, stat(...) by(var)]` supports mean, sd, variance, min, max, n/count, sum, range, iqr, median, p1-p99, skewness, kurtosis, cv and semean. Weights, `row`/`column`/`cell` percentages, `tab1`/`tab2`, `columns()` and `chi2` are not implemented. The `tabulate` and `tabstat` layouts are written from memory and wait on the `descriptive_stats` corpus case; the `detail` title using the variable label is unverified.
