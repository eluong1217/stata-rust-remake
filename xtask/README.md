# xtask

Developer tasks for the opendo workspace. Run with `cargo run -p xtask -- <task>`, or `cargo xtask <task>` once the cargo alias exists.

## Tasks

- `corpus verify`: check `tests/corpus` against `MANIFEST.sha256`.
- `corpus update`: regenerate the manifest.

See `tests/corpus/README.md` for the corpus layout and how to add a case.
