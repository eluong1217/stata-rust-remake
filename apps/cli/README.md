# opendo-cli

Part of the opendo workspace. See the root README.

## Commands

The `opendo` binary reads `.dta` files:

- `opendo describe FILE`: Stata-style `describe` output.
- `opendo list FILE [--rows N]`: boxed `list` table (value labels shown).
- `opendo export FILE --to csv|parquet [--out PATH]`: writes next to FILE by default.
- `opendo run FILE.do`: runs a do-file with every implemented command (the `opendo_estimate::Frontend` shared with the GUI and MCP server), prints the log, and on failure prints `file, line N: message` and `r(code);` to stderr.

Failures print the message and `r(code);` to stderr and exit non-zero.

## MCP server

`opendo mcp` speaks JSON-RPC (one message per line) over stdio and exposes six tools:

- `run_do` (`path` or `source`): runs a do-file in a session that persists between calls and returns the printed output plus `structuredContent` (`rc`, `r`/`e` scalars, macros and matrices with row/column names, and a `dataset` summary with N, variables, sorted_by, changed); errors come back with `isError`, `r(code);` and the same JSON.
- `results`: the same JSON without running anything.
- `data` (`varlist`, `if`, `in`, `rows` cap, default 100): rows of the session dataset; missing values are `null` and listed in `missing` with their code (`.`, `.a`, ...).
- `describe`, `list`, `export`: same as the subcommands above.
