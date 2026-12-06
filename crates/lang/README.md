# opendo-lang

Part of the opendo workspace. See the root README.

## Line handling

`logical_lines(source)` turns do-file text into `LogicalLine`s (text plus first and last physical line numbers). It strips `*`, `//` and `/* */` comments, joins `///` continuations and multi-line block comments, and honors `#delimit ;` and `#delimit cr`.

Tricky cases whose exact Stata output is not yet known live in `tests/corpus` as `.do` files with `.lines` files marked `NEEDS_STATA_OUTPUT`.

## Macro expansion

`MacroStore` holds local and global macros. `expand(text)` substitutes `` `name' ``, `$name` and `${name}` (inner macros first, values re-expanded unless wrapped in `macval()`), passes compound quotes through, applies `++x`/`x++`/`--x`/`x--`, and evaluates inline `` `: fn ...' `` extended functions. `define(scope, body)` handles the text after `local`/`global`: plain or quoted values, `++x`/`--x`, and `: word count`, `: word # of`, `: list ...`. `= exp` definitions return `ExpressionUnsupported` until the expression evaluator lands.

`tests/corpus/macro_*.do` cases use only `local`, `global` and `display` with a single string literal. Each has a `.out` file holding the display output lines, one per `display`, or `NEEDS_STATA_OUTPUT` until the maintainer runs Stata.

## Command grammar

`parse_command(text, line)` parses one logical line into a `Command`: `quietly`/`noisily`/`capture` and `by`/`bysort varlist [, options]:` prefixes, the command name, the varlist-position `arguments`, `= exp`, `if`, `in`, `[weight=exp]` and `, options` (each `name` or `name(argument)`). Clauses are found only outside quotes, compound quotes, parentheses and brackets. `raw` keeps the text after the command name; `local`, `global`, `display`, `foreach`, `forvalues`, `while`, `if` and `else` have free syntax, so only `raw` is filled for them. Errors are `ParseError`s with line and 1-based column. Expressions, ranges and varlists stay as text for later stages.

## Expressions

`parse_expression(text)` parses an expression into an `Expr` tree: numbers, missing values `.` and `.a`–`.z`, string and compound-string literals, variables, `_n`/`_N`, function calls `f(a, b)` and subscripts `x[_n-1]`. Operator order follows Stata's documented order of evaluation: `!` (or `~`), `^`, unary `-`, `* /`, `+ -`, `!= ~= > < >= <=`, `==`, `&`, `|`, each binary level left-associative. Errors are `ExprError`s with a 1-based column.

`tests/corpus/expr_precedence.do` holds `display` cases that discriminate between plausible precedence readings; `expr_precedence.out` holds Stata's output, or `NEEDS_STATA_OUTPUT` until the maintainer runs Stata.
