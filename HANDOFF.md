# Handoff note (2026-12-07)

State: branch `master`, pushed to `origin/main`. `cargo fmt`, clippy `-D warnings`, `cargo test --workspace`, `check-layers` and `corpus verify` all pass.

## Done this session
- T147: recode, egen, tabulate summarize and logit/probit factor match the real Stata 13.1 logs (CI was red until this landed).
- T135 collapse weights, T137 margins dydx() after regress, T139 infix inline spec.
- T144 Data Editor window (Codex), T148 close do-file tabs (Codex). Both need a visual check by the maintainer.
- T124 split into T149-T161 (graphics in new ROADMAP Phase 12, plus sysuse, suest, : dir, frames, separate, tab1, binscatter2).
- New tickets T162-T171: large-data memory/speed, MCP structured results and snapshots/guardrails, file-format parity (export excel, insheet/import delimited options, infile/dictionaries, saveold/partial use, SAS XPORT, SAS/SPSS), echo do-file lines verbatim with comments.

## Next
Suggested batch: T138 (margins after logit/probit), T162 (large data), T163 (MCP structured results), T171 (echo comments). Then graphics T149 and the format tickets. T018/T019 need a Stata newer than 13.1. T158 frames and T170 SAS/SPSS have no 13.1 oracle.

## Stata run needed
From the project root in Stata 13.1: `do tests/run_corpus.do`, then `cargo xtask corpus update` and `cargo test --workspace`. Pending cases from this session: recode_rules (reset after its log stopped at r(198)), collapse_weights, infix_inline, margins_regress, data_editor_commands. logit_probit_factor and e_sample need a real input.dta written in Stata first. Restore the dta_writer_118*/119* logs afterwards with `git checkout -- tests/corpus/dta_writer_11[89]*/expected.log`.

## Findings
- Benchmark vs Stata 13 (synthetic, 1M and 10M rows): the clone is faster on compute (sort ~2x, collapse ~15x, startup 0.03 s vs ~16 s) but slower on tabulate and save/use, and save+use peaks at ~14x the .dta size in memory. Details and targets in T162.
- Open guesses to confirm with Stata output: two-way tabulate summarize title position, collapse r() code for refused stats under pw/iw, infix observation count after if/in, margins header widths.
- Codex: run `codex exec` with `< /dev/null` in the background and check a session log appears; one run hung for 2 h without it, another stalled on a network error near the end.
- Agent worktrees are created from `origin/main`, so push before starting a batch or expect stale bases (the known replay failure shows up in their reports).
