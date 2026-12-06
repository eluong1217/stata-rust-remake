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

## Aggregation and conversion

`register_aggregation` adds `collapse`, `contract` and `duplicates`; `register_conversion` adds `encode`, `decode`, `destring` and `tostring`. `collapse` takes `(stat) [target=]var` groups with `by()` and `cw`; statistics are mean, sum, count, min, max, sd, semean, median, `p#`, iqr, first, last, firstnm and lastnm. Percentiles use the `summarize, detail` definition, `count` is stored as long, `sum` as double, and other statistics as float unless the source is double. Weights are rejected with `r(101)`. `contract` supports `freq()`, `cfreq()`, `percent()`, `cpercent()`, `format()` and `nomiss`. `duplicates` supports `report`, `tag, gen()` and `drop` (with `force` when a varlist is given); `list` and `examples` are not implemented. `encode` numbers distinct strings in byte order and builds a value label; `decode` maps codes back to text. `destring` picks the smallest of byte, int, long or double (float with `float`) and handles `ignore()` and `force`; `tostring` formats with `%12.0g` (or `format()`) and refuses lossy conversions without `force`. Written from memory and waiting on the `data_aggregation` and `data_conversion` corpus cases: message texts, return codes 7, 182 and 198 for the error paths, result storage types, the `duplicates` table layout, `duplicates tag` storage type, whether `encode` copies the variable label, and what `decode` yields for unlabeled values.
