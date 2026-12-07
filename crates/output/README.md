# opendo-output

Part of the opendo workspace. See the root README.

## Display and logging

`Output` collects console text (`take_console()`), tracks the cursor column, and mirrors every write to the open log. `run_command(command, data, rc, now, quiet)` handles `display` (and its abbreviations `di` to `displa`) and `log using` / `log close`, and returns `None` for any other command so a `Host` can chain it. `quiet` still parses `display` but prints nothing; log commands always run. `now` is the already-formatted time (`6 Dec 2026, 04:07:01`) used in the log header and footer, so the crate has no clock.

`display` items concatenate with no separator: quoted strings, compound-quoted strings, expressions (evaluated by `opendo-eval` on observation 1, `_rc` bound to the caller's value), `%fmt item`, `_col(n)`, `_skip(n)`, `_newline[(n)]`, `_continue`. `as <word>` and `in <word>` are accepted and ignored. Formats: `%w.df`, `%w.de`, `%w.dg` (`d` of 0 fits the width), `%-w...` left-justified, `c` suffix or `,` for thousands separators, `%ws` / `%-ws` for strings. Missing values print `.` or `.a` to `.z`. Syntax errors are `r(198)`, a bad format `r(120)`, a type mismatch `r(109)`.

`log using file [, text replace append]` writes Latin-1 (characters above U+00FF become `?`) and adds `.log` when there is no extension. Errors: file exists without `replace`/`append` `r(602)`, cannot open `r(603)`, log already open `r(604)`, no log open on `close` `r(606)`. `smcl`, `name()`, `log on/off`, named logs, `%tc`-style date formats and `_dup` are not supported.

The log header layout (rule, `name`, `log` with `> ` continuation lines, `log type`, `opened on`) is tested against the committed Stata 13 logs. The closing footer and the default number format (whole numbers in full, otherwise general format fitted to nine characters) are not yet confirmed; `tests/corpus/display_log` awaits Stata output (`NEEDS_STATA_OUTPUT`) to settle them, along with `%s` truncation and `_col` when the cursor is already past the column.

`LoggedFrontend` wraps `opendo_estimate::Frontend` for the CLI `run` path and the GUI shell. It routes `log using` and `log close` to `Output` (paths resolve against the `cd` directory), and after every command copies the new results text, including the `. command` echoes, into the open log. The echo of `log using` itself is not logged; the echo of `log close` is. `smcl` is accepted but plain text is written, and error messages that only the apps print are not logged. The return codes for closing with no open log (606) and reusing an existing file (602) are provisional until `tests/corpus/log_errors` has Stata output.
