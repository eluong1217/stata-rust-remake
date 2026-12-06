# opendo-gui

Part of the opendo workspace. See the root README.

## App shell

egui window with a command box, results pane, review (history) pane and variables pane. Commands go through the `opendo-commands` registry only; `shell.rs` holds the testable logic.

## Do-file editor

Toggle the editor above the results pane. Syntax highlighting (`highlight.rs`), Open/Save by path, Run selection (selected text, or the current line when nothing is selected) and Run file (whole buffer). Both go through `opendo_lang::run_source` with a `Host` over the same command registry (`host.rs`), sharing macros and return code across runs. Errors print as `file, line N` plus `r(rc);`.
