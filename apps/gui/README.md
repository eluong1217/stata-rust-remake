# opendo-gui

Part of the opendo workspace. See the root README.

## App shell

egui window with a command box, results pane, review (history) pane and variables pane. Commands go through the `opendo-commands` registry only; `shell.rs` holds the testable logic.

## Portable mode

If `portable.txt` sits beside the executable, settings live in a `data` folder next to it. Otherwise they go in `~/.opendo`.
