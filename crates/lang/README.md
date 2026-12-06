# opendo-lang

Part of the opendo workspace. See the root README.

## Line handling

`logical_lines(source)` turns do-file text into `LogicalLine`s (text plus first and last physical line numbers). It strips `*`, `//` and `/* */` comments, joins `///` continuations and multi-line block comments, and honors `#delimit ;` and `#delimit cr`.

Tricky cases whose exact Stata output is not yet known live in `tests/corpus` as `.do` files with `.lines` files marked `NEEDS_STATA_OUTPUT`.

## Macro expansion

`MacroStore` holds local and global macros. `expand(text)` substitutes `` `name' ``, `$name` and `${name}` (inner macros first, values re-expanded unless wrapped in `macval()`), passes compound quotes through, applies `++x`/`x++`/`--x`/`x--`, and evaluates inline `` `: fn ...' `` extended functions. `define(scope, body)` handles the text after `local`/`global`: plain or quoted values, `++x`/`--x`, and `: word count`, `: word # of`, `: list ...`. `= exp` definitions return `ExpressionUnsupported` until the expression evaluator lands.

`tests/corpus/macro_*.do` cases use only `local`, `global` and `display` with a single string literal. Each has a `.out` file holding the display output lines, one per `display`, or `NEEDS_STATA_OUTPUT` until the maintainer runs Stata.
