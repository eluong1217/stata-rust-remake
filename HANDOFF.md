# Handoff note (2026-12-06)

State: branch `master`, nothing pushed to GitHub (origin/main is still the first commit).

## Merged and done
T017, T030, T031 (merged; status stays todo until a `v*` tag is pushed and the release run is seen), T051a-d, T052-T062, T060b, T071, T080, T090, T091, T093, T100, T110.

## Open
- T092 GUI do-file editor: finished on branch `worktree-agent-ab23ca09f3c0600f1` (commit 40109bb). Not merged: conflicts with T091/T093 in apps/gui/src/main.rs, apps/gui/src/shell.rs, apps/gui/README.md. Merge by hand.
- Not started: T063 post-estimation, T064 maximum likelihood, T065 panel models, T081 community package test set. Prerequisites are all merged.
- T018, T019: need a Stata newer than 13.1 (only 13.1 is available).

## Stata run needed (one run covers all)
From the project root in Stata 13.1: `do tests/run_corpus.do`. Fills the pending cases: egen_core, labels_formats, reshape_long_wide, data_merge_append, data_aggregation, data_conversion, descriptive_stats, import_export_delimited, results_scalars_matrices, ado_program, regress_basic, factor_variables_ts.
The script also overwrites display_log and the four dta_writer_* logs with Stata 13.1 errors. Revert those with `git checkout tests/corpus/display_log tests/corpus/dta_writer_118 tests/corpus/dta_writer_118_msf tests/corpus/dta_writer_119 tests/corpus/dta_writer_119_msf`, then run `cargo xtask corpus update`. Then fix whatever the real logs disagree with.
regress_basic and factor_variables_ts need their input.dta written in Stata first.

## Follow-ups
- Run `cargo test --workspace` on merged master (last full run was before the T061/T091/T093/T031/T100/T060b merges). `use_refuses_to_discard_changes` and other io tests failed once under load; suspected shared temp dir.
- Extend crates/commands/tests/corpus.rs replay to egen, merge, append, label, notes, collapse, import, export, scalar, matrix, regress (regress replay lives in crates/estimate/tests/regress.rs because of layering).
- The scorecard (xtask scorecard) misreads which commands exist.
- Output crate prints `1e+300`; Stata prints `1.00e+300` (workaround in apps/cli/src/list.rs).
- Windows CI was red on the original skeleton commit; likely CRLF vs corpus hashes. .gitattributes (`tests/corpus/** -text`) added as a probable fix. Check the real log after the first push.
- T061 acceptance (SEs match Stata to 1e-8) is unverified until Stata output exists.
- Merge-helper script used this session: /private/tmp/claude-501/mergeone.py (scratch, may be gone).
