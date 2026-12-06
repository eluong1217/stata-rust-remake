# opendo-eval

Part of the opendo workspace. See the root README.

## Evaluator

`evaluate(expr, dataset)` evaluates a parsed `opendo_lang::Expr` over every observation at once and returns a `Column`: `Numeric(Vec<NumericValue>)` or `Text(Vec<String>)`. `Column::into_array(storage_type)` turns the result into an Arrow array for a `Dataset` variable.

Rules:

- All arithmetic is done in double. Float variables are widened exactly, so a float holding 0.1 does not equal the literal `0.1` but equals `float(0.1)`. Rounding to float happens only in `float()` and when storing into a `float` variable.
- Any missing operand in arithmetic or a math function gives `.`, including `.a + 1`. Division by zero, domain errors and results beyond the largest double give `.`.
- Comparisons always give 0 or 1. Missing values sort above every number, with `. < .a < … < .z`. Strings compare bytewise.
- `&`, `|` and `!` treat any nonzero value, including missing, as true.
- `_n`, `_N` and `x[exp]` subscripts are supported. Out-of-range subscripts give `.` or `""`; fractional subscripts are truncated.
- Variable names may be unique abbreviations; `_pi` is π unless a variable has that name.
- Storing truncates toward zero for integer types, turns out-of-range values into `.`, keeps extended missing codes, and cuts `str#` values at the width.
- Errors are `EvalError`s with `return_code()`: 109 type mismatch, 111 unknown variable, 133 unknown function, 198 wrong argument count.

Functions: `abs sqrt exp ln log log10 floor ceil int trunc sign sin cos tan asin acos atan float round mod min max missing cond substr strlen strupper strlower strtrim strpos real`. `string()` waits for display formats.

## Known limits

- Columns are evaluated whole and immutable. Stata's `replace x = x[_n-1]` sees values already replaced in earlier rows; the command layer must handle that.
- Transcendental functions use Rust's libm, which may differ from Stata by an ulp.
- Confirmed against real Stata 13 output in `tests/corpus/eval_generate`: `round` ties go toward +infinity, `mod` with a negative divisor is `.`, `log10` is `ln(x)/ln(10)`, and `round`, `int`, `trunc`, `floor` and `ceil` keep an extended missing code such as `.z`. Other behaviors listed in the corpus case are checked bit for bit by `tests/corpus.rs`.

## Corpus

`tests/corpus/eval_generate/case.do` builds a small dataset with `input` and runs `generate` lines. `tests/corpus.rs` replays the input block and every `generate` line, then compares each variable bit for bit with `expected.dta` once the maintainer replaces the `NEEDS_STATA_OUTPUT` placeholders.
