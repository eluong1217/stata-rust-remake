# opendo-commands

Part of the opendo workspace. See the root README.

## Command registry

`StataCommand<S>` describes one command: its full `name`, `min_abbrev` (shortest accepted prefix length), a `syntax` spec string, and `run`, which receives the parsed `Command`, the front end's state `S` and the runtime `Context`. `Registry<S>` holds commands. `resolve(word)` prefers an exact name, then the first registered command whose name starts with `word` and whose minimum abbreviation is met. `execute(text, state, context)` parses the line with `parse_command` (parse errors are `r(198)`), resolves the name and calls the handler. Unknown names fail with `command X not implemented`, `r(199)`. Front ends call `execute` from their `opendo_lang::Host`, so `run_source` reports the file and line.

## Structural data commands

`DataState` holds the dataset and the text a command printed. `register_structural` adds `clear`, `count`, `drop`, `keep`, `rename` and `order` to a `Registry<DataState>`. `if` and `in` select rows; a missing value in an `if` expression counts as true, as in Stata. `rename` applies a group atomically. `order` supports `first` (default), `last`, `before()`, `after()` and `alphabetic`. `count` prints four spaces then the number, and `drop` or `keep` with `if`/`in` print `(N observations deleted)`, both as observed in Stata 13.1. `count` does not yet store `r(N)`; that arrives with returned results.
