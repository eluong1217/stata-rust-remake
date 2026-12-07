# opendo-gui

Part of the opendo workspace. See the root README.

## App shell

The main window contains the menu, toolbar, History, Results, Command, Variables and Properties. Open the Do-file Editor and Data Editor from the toolbar or Window menu. They render in native egui viewports and share the main window's shell and dataset. Closing an editor preserves its state. Closing the main window exits the app.

## Data Editor

The Data Editor opens in Browse mode. Its grid formats visible rows on demand, uses variable display formats for numbers and shows Stata missing values. The Value labels toggle switches between stored codes and available labels.

## Portable mode

If `portable.txt` sits beside the executable, settings live in a `data` folder next to it. Otherwise they go in `~/.opendo`.

## Do-file Editor

Open or save a syntax-highlighted do-file. Run All executes the entire buffer. Run Selection executes selected text or the current line. Both use the same command registry and session, and command output and history appear in the main window. Runtime errors include the file, line and return code.
