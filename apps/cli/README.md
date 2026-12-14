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

`opendo mcp` speaks JSON-RPC (one message per line) over stdio and exposes ten tools:

- `run_do` (`path` or `source`): runs a do-file in a session that persists between calls and returns the printed output plus `structuredContent` (`rc`, `r`/`e` scalars, macros and matrices with row/column names, and a `dataset` summary with N, variables, sorted_by, changed); errors come back with `isError`, `r(code);` and the same JSON.
- `results`: the same JSON without running anything.
- `data` (`varlist`, `if`, `in`, `rows` cap, default 100): rows of the session dataset; missing values are `null` and listed in `missing` with their code (`.`, `.a`, ...).
- `snapshot` (`name`, optional), `restore` (`name`), `snapshots`, `undo`: save and restore the dataset, r()/e() results, stored estimates and macros of the session. `undo` restores the state from before the last `run_do` (history is capped like snapshots). Reusing a snapshot name replaces it; past the cap the oldest is evicted. A missing snapshot gives r(111).
- `describe`, `list`, `export`: same as the subcommands above.

### Guardrails

Set when the server starts: `opendo mcp [--root DIR] [--read-only] [--time-limit SECS] [--max-snapshots N]`.

- `--root DIR`: the session starts in DIR; `save`, `export`, `esttab`/`estout using`, `log`, `file open ... write`, `erase`, `copy`, `mkdir`, `estimates save`, `graph export`, `cd` and the `export` tool are refused with r(603) when the resolved path (after `..` and symlinks) is outside DIR, and no file is created. `shell`, `!` and `ssc` are refused outright because they cannot be confined. Reads are not restricted.
- `--read-only`: every write command above and the `export` tool are refused with r(603); in-memory work still runs.
- `--time-limit SECS`: a `run_do` call that runs longer is stopped with r(1) (`--Break--`). The limit is checked between commands and at each loop condition, so a single long-running command is not interrupted.
- `--max-snapshots N` (default 20): how many named snapshots (and undo steps) are kept.
