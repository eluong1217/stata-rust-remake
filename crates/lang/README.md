# opendo-lang

Part of the opendo workspace. See the root README.

## Line handling

`logical_lines(source)` turns do-file text into `LogicalLine`s (text plus first and last physical line numbers). It strips `*`, `//` and `/* */` comments, joins `///` continuations and multi-line block comments, and honors `#delimit ;` and `#delimit cr`.

Tricky cases whose exact Stata output is not yet known live in `tests/corpus` as `.do` files with `.lines` files marked `NEEDS_STATA_OUTPUT`.
