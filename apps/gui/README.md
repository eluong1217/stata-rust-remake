# opendo-gui

Part of the opendo workspace. See the root README.

## App shell

egui window in a dark theme (constants in `theme.rs`) with menu bar, toolbar, history, colored results, command box, variables and properties panels. Commands go through the `opendo-commands` registry only; `shell.rs` holds the testable logic.

## Data browser

`browser.rs` renders the dataset in a bottom panel. Only visible rows are formatted (`ScrollArea::show_rows`), so cost does not grow with row count. Numeric cells use the variable display format, missing values show as `.`/`.a`-`.z`, and the "Value labels" toggle swaps coded values for their labels. Strings show as stored.

## Portable mode

If `portable.txt` sits beside the executable, settings live in a `data` folder next to it. Otherwise they go in `~/.opendo`.

## Do-file editor

Toggle the editor above the results pane. Syntax highlighting (`highlight.rs`), Open/Save by path, Run selection (selected text, or the current line when nothing is selected) and Run file (whole buffer). Both go through `opendo_lang::run_source` with a `Host` over the same command registry (`host.rs`), sharing macros and return code across runs. Errors print as `file, line N` plus `r(rc);`.
