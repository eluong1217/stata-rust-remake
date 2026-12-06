# Mata subset: design spike (T110)

Status: proposal. Sources: public Mata documentation of behavior and output observed from real Stata 13.1. No StataCorp text or code is reused.

## Goals and non-goals

Goals: run small user-written Mata programs from do-files (`mata: ... end`, `mata { }`, and one-line `mata: expr`), so that matrix-heavy do-files (OLS by hand, simulations, helper functions) work.

Non-goals for v1: classes, structures, pointers, `external` globals, live `st_view` views, `pragma`, complex numbers, `optimize()`/`moptimize()`, `.mo` libraries, enforcing `matastrict`.

## Where it lives

New crate `opendo-mata`, placed between `opendo-eval` and `opendo-commands` in the layer order:

    dta < data < lang < eval < mata < commands < estimate < output < cli/gui

It depends on `opendo-data` (for `st_data`, `st_store`, `st_nobs`) and on `opendo-lang` only for line reading and number formatting. It must not depend on `commands`; the `mata` command in `commands` calls `opendo_mata::Session::run_block`. `xtask/src/layers.rs` needs one new `LAYERS` entry.

The Stata-side bridge (`st_*` functions) goes through a small trait `StataHost` implemented in `commands` (scalars, macros, matrices, variable data). This keeps `mata` free of the command session type.

## Types

Mata types are an element type (real, complex, string, numeric, pointer, transmorphic) and an organization (scalar, vector, rowvector, colvector, matrix). v1 supports:

| eltype | Rust | notes |
|---|---|---|
| real | `f64` | missing values (`.`, `.a`-`.z`) use the same sentinel encoding as `opendo-data`, so `x == .` and sorting behave as in Stata |
| string | `String` | |
| transmorphic / numeric | dynamic | accepted in declarations, checked at runtime |

Runtime values:

    enum Value { Real(RealMat), Str(StrMat), Void }
    struct RealMat { rows: usize, cols: usize, data: Vec<f64> }   // column-major
    struct StrMat  { rows: usize, cols: usize, data: Vec<String> }

Scalars, row vectors and column vectors are the same struct with 1x1, 1xn, nx1 shape. Organization is a declaration-time constraint checked on assignment and return. Empty matrices (0x0, 0xn, nx0) are legal and must be preserved.

Column-major storage matches `st_data` columns and the kernels already in `opendo-estimate`.

## Compiler vs interpreter

Decision: tree-walking interpreter over a resolved AST. No bytecode, no JIT.

Rationale: user programs are small and the cost sits in matrix kernels, which are native Rust either way. Mata's compiler is a performance and separate-compilation feature we do not need. Parsing and resolution are separate passes, so a bytecode VM can replace the evaluator later.

Pipeline:

1. Lex and parse a `mata` block into an AST: declarations, function definitions (`real matrix f(real matrix X, real scalar k)`), statements (`if/else`, `for`, `while`, `do/while`, `return`, `break`, `continue`), expressions.
2. Resolve: bind identifiers to local slots and functions to builtin ids or user functions. Undeclared variables are allowed and dynamically typed (the `matastrict off` behavior). Unknown function names fail at call time.
3. Evaluate: each expression yields a `Value`. A function call gets a fresh frame; the session holds interactively assigned globals.

The Mata expression grammar differs from the Stata one, so the `opendo-lang` expression parser is not reused. Operators needed in v1: `'` (postfix transpose), `*` (matrix product), element-wise `:*  :/  :+  :-  :==` etc. with broadcasting, `\` (stack rows), `,` (join columns), `..` and `::` ranges, `& | !`, comparisons. Precedence is written from the public precedence table and checked by display-based corpus tests (as in T044).

Subscripts: `A[i,j]`, `A[i,.]`, `A[.,j]`, `A[(1\3),.]`, and assignment into subscripts. `A[|i,j \ k,l|]` range subscripts are deferred. Out-of-range index gives error 3300 (unverified; needs a Stata 13.1 corpus case).

Statement termination: newline or `;`. `#delimit` is not honored inside Mata blocks (unverified; needs a Stata 13.1 corpus case).

## Matrix backend

Decision: own `RealMat` over `Vec<f64>` with a `linalg` module in `opendo-mata`. No `nalgebra` or `faer` in v1.

Rationale: `opendo-estimate` already hand-rolls the decompositions regress needs, and matching Stata to 1e-8 requires control over pivoting and tolerances (`invsym`, `cholesky`, `qrd`) that a general library does not give. `faer` is the escape hatch if `svd` or `eigensystem` are added.

Layering point: `estimate` sits above `mata`, so sharing code needs a new bottom crate `opendo-linalg` (between `dta` and `data`). Recommendation: extract it in the first implementation ticket only if duplication exceeds roughly 100 lines; otherwise duplicate.

v1 function groups (one ticket each):

1. Construction and shape: `J`, `I`, `e`, `rows`, `cols`, `length`, `diag`, `diagonal`, `trace`, `colshape`, `rowshape`, `vec`, `sort`, `order`, `uniqrows`, `select`, `rowsum`, `colsum`, `sum`, `min`, `max`, `abs`, `sqrt`, `exp`, `ln`, `mean`, `variance`.
2. Linear algebra: `invsym`, `luinv`/`inv`, `cholesky`, `cholsolve`, `qrd`, `solvelower`, `det`, `cross`, `quadcross`.
3. Strings and conversion: `strlen`, `substr`, `strtrim`, `strupper`, `strlower`, `strpos`, `subinstr`, `strofreal`, `strtoreal`, `sprintf`.
4. Stata interface: `st_nobs`, `st_nvar`, `st_data`, `st_view` (a copy in v1), `st_store`, `st_addvar`, `st_numscalar`, `st_strscalar`, `st_local`, `st_global`, `st_matrix`, `st_varindex`, `st_varname`.
5. Output: `printf`, `display`, `_error`, `error`, `errprintf`, `assert`, `stata()` (runs a command through the registry).

Precision: sums are plain left-to-right `f64` loops, except where documented behavior says otherwise (`quadcross` and `quadsum` use higher precision). Where undecided, a corpus case decides, with expected output marked `NEEDS_STATA_OUTPUT`.

## Printing

`mata: A` prints a matrix in Mata's own layout (numbered column headers, border lines, line-width wrapping), which differs from `matrix list`. This needs a `format_mata_matrix` verified only against corpus logs. Every format rule needs a corpus case first; do not guess.

## Errors

Mata errors map to Stata `r()` codes at the runtime boundary (3000-range for runtime errors such as conformability and subscript errors, 3499 for not found, 3598 for syntax-level problems). The evaluator returns `MataError { code: u16, message }`, which `commands` converts to its runtime error. Exact message text comes from corpus logs only.

## Integration with the do-file runtime

- The command layer collects lines of a `mata:` block until `end` (using existing logical-line handling) and passes the raw text to `opendo_mata`.
- Session state (global Mata variables and defined functions) lives in a `Session` owned by the command session and persists across blocks until `mata clear`.
- v1 `mata` subcommands: `clear`, `drop`. Others (`describe`, `which`, `set matastrict`) later.
- Whether Stata macro expansion applies inside a `mata` block body is unverified; needs a corpus case. v1 assumption: no expansion except through `st_local`.

## Staging

| Ticket (proposed) | Content | Size |
|---|---|---|
| T111 | `opendo-mata` crate, lexer, parser, AST, `Value`/`RealMat`, operators, subscripts | L |
| T112 | Statements, user functions, scope, error codes | M |
| T113 | Function groups 1 and 2 | M |
| T114 | Function groups 3 and 5, matrix printing | M |
| T115 | `StataHost`, group 4, `mata:` command wiring | M |
| T116 | Corpus: regress by hand in Mata matches `regress` | S |

## Risks and open questions

1. Matrix print format and exact error text need real Stata 13.1 runs; schedule corpus generation before T114.
2. Share linear algebra with `estimate` via a new bottom crate, or duplicate.
3. Macro expansion inside `mata` blocks (above).
4. Missing-value semantics in comparison and sorting for reals versus `st_data` values.
5. `st_view` is a copy in v1; programs writing through a view will silently differ until `data` exposes mutable column handles.
6. Element-wise ops allocate per operation; revisit with fused ops if a large `st_data` loop is too slow.
