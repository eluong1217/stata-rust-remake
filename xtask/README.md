# xtask

Developer tasks for the opendo workspace. Run with `cargo xtask <task>`.

## Tasks

- `check-layers`: fails if a crate depends on a crate in a higher layer. Order, lowest first: dta, data, lang, eval, commands, estimate, output, apps (cli and gui share the top layer).
- `corpus verify`: check `tests/corpus` against `MANIFEST.sha256`.
- `corpus update`: regenerate the manifest.
- `frequency <dir>`: scan `.do` files under a folder of public replication do-files and print a markdown ranking of commands and `command option` pairs (statements that fail to parse are counted). Use the output to reprioritize `ROADMAP.md`.

See `tests/corpus/README.md` for the corpus layout and how to add a case.

## scorecard

`cargo xtask scorecard` writes `scorecard/SCORECARD.md` and prints it. Each corpus case is `pending` (expected output still a `NEEDS_STATA_OUTPUT` placeholder), `unsupported` (its do-file uses a command that no registered command or language construct covers) or `ready` (all commands covered, so the replay test in `crates/commands` can compare it). Implemented commands are found by scanning `crates/commands/src` for string literals on lines containing `name`, so the result is a coverage estimate, not a replay result. A per-command table shows how many cases use each command. CI regenerates the report and uploads it as an artifact.
