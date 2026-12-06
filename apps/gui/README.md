# opendo-gui

Part of the opendo workspace. See the root README.

## App shell

egui window with a command box, results pane, review (history) pane and variables pane. Commands go through the `opendo-commands` registry only; `shell.rs` holds the testable logic.

## Data browser

`browser.rs` renders the dataset in a bottom panel. Only visible rows are formatted (`ScrollArea::show_rows`), so cost does not grow with row count. Numeric cells use the variable display format, missing values show as `.`/`.a`-`.z`, and the "Value labels" toggle swaps coded values for their labels. Strings show as stored.
## Portable mode

If `portable.txt` sits beside the executable, settings live in a `data` folder next to it. Otherwise they go in `~/.opendo`.
