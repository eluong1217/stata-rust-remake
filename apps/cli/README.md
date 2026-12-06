# opendo-cli

Part of the opendo workspace. See the root README.

## Commands

The `opendo` binary reads `.dta` files:

- `opendo describe FILE`: Stata-style `describe` output.
- `opendo list FILE [--rows N]`: boxed `list` table (value labels shown).
- `opendo export FILE --to csv|parquet [--out PATH]`: writes next to FILE by default.

Failures print the message and `r(code);` to stderr and exit non-zero.

## MCP server

`opendo mcp` speaks JSON-RPC (one message per line) over stdio and exposes four tools:

- `run_do` (`path` or `source`): runs a do-file in a session that persists between calls and returns the printed output; errors come back with `isError` and `r(code);`.
- `describe`, `list`, `export`: same as the subcommands above.
