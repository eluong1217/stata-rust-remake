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

## Varlist resolution

`resolve_varlist(text, names)` expands a varlist against the dataset variable names in order: unique abbreviations (an exact name wins), `*`, `?` and `~` wildcards, `a-b` ranges and `_all`. Errors are `VarlistError::{NotFound, Ambiguous, NoMatch}`, all with `return_code()` 111. Exact Stata messages and codes for ambiguous abbreviations are unconfirmed until the maintainer runs Stata.

## Control flow

`parse_program(lines)` turns logical lines into `Node`s (`foreach`, `forvalues`, `while`, `if`/`else if`/`else`, `continue`, `break`, plain commands); blocks open with `{` at the end of a line and close with `}`, which may be followed by `else`. `run_program(nodes, macros, host)` runs them, expanding macros before each command and loop header and setting the loop variable as a local. The caller supplies a `ControlHost` that executes command text, evaluates condition text and expands varlists, so no expression parser is needed here. `parse_numlist` handles `a b`, `a/b`, `a(s)b`, `a b to c` and `a b : c`. Errors carry Stata return codes through `ControlError::rc`. Single-line `if cond cmd` without braces is passed to the host as a command.

`tests/corpus/loops.do` awaits Stata output (`NEEDS_STATA_OUTPUT`), including whether the loop variable survives the loop.

## Expressions

`parse_expression(text)` parses an expression into an `Expr` tree: numbers, missing values `.` and `.a`–`.z`, string and compound-string literals, variables, `_n`/`_N`, function calls `f(a, b)` and subscripts `x[_n-1]`. Operator order follows Stata's documented order of evaluation: `!` (or `~`), `^`, unary `-`, `* /`, `+ -`, `!= ~= > < >= <=`, `==`, `&`, `|`, each binary level left-associative. Errors are `ExprError`s with a 1-based column.

`tests/corpus/expr_precedence.do` holds `display` cases that discriminate between plausible precedence readings; `expr_precedence.out` holds Stata's output, or `NEEDS_STATA_OUTPUT` until the maintainer runs Stata.

## Do-file runtime

`run_source(session, file, source, host)` scans, parses and runs a do-file on top of `run_program`. It handles `do` and `run` (own local scope, positional arguments in `` `0' ``, `` `1' ``, ...; `run` is quiet), `include` (shares the caller's locals), `exit` (leaves the current file; `exit n` fails with `r(n)`), `error n`, and the `capture`/`quietly`/`noisily` prefixes. `capture` sets `Session::rc` (`_rc`) and continues; any other error stops every running file. A missing extension gets `.do`; a missing file is `r(601)`. Other commands go to the caller's `Host`, which receives a `Context` with the quiet flag and current `_rc`. Errors are `DoError`s holding the innermost file, line and return code; they display as the location and message followed by `r(###);`. `do ..., nostop` and `capture { ... }` blocks are not supported yet.

`tests/corpus/do_runtime.do` (calling `do_runtime_child.do`) awaits Stata's log (`NEEDS_STATA_OUTPUT`).

## Programs and ado files

`program define NAME [, replace]` ... `end` (or `program NAME`) stores the body unexpanded in `Session::programs`; macros expand at call time. Redefining without `replace` is `r(110)`; `program drop NAME|_all` on a missing program is `r(111)`. Calling a program gives it a fresh local scope with `` `0' `` (raw arguments) and `` `1' ``, `` `2' ``, ...; globals are shared. `exit` leaves only the program. Errors report the file and line of the definition.

Program commands: `args`, `tempvar`, `tempname`, `tempfile` (tempvars are dropped and tempfiles deleted when the program ends), `syntax` and `marksample`. `syntax` supports `varlist` (with `min=#` giving r(102) and `max=#` giving r(103)), `varname`, `newvarlist`, `namelist`, `anything`, `[if]`, `[in]`, `using/`, flag options, `Name(string|integer [n]|real [n]|varlist|varname|numlist|passthru)`, required options and `*`; uppercase letters give the minimum abbreviation. Weights are skipped. `marksample` creates a 0/1 byte variable from `if`, `in` and missing values of `` `varlist' `` (option `novarlist`) by running `generate` and `replace` through the host.

A command the host reports as `command X not implemented` (`r(199)`) is looked up as `X.ado` in `Session::ado_path` (a list of directories). The file is run once to define programs, then the program `X` is called. No search order beyond the list order, and no `sysdir` handling.
