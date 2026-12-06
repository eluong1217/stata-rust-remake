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
