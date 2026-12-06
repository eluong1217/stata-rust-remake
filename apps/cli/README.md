# opendo-cli

Part of the opendo workspace. See the root README.

## Commands

The `opendo` binary reads `.dta` files:

- `opendo describe FILE`: Stata-style `describe` output.
- `opendo list FILE [--rows N]`: boxed `list` table (value labels shown).
- `opendo export FILE --to csv|parquet [--out PATH]`: writes next to FILE by default.

Failures print the message and `r(code);` to stderr and exit non-zero.
