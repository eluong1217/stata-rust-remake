<div align="center">
  <h1>opendo</h1>
  <p><strong>Run do-files and read .dta files without a Stata license, built for agents.</strong></p>
  <p>Use opendo from the command line, the desktop app, or an MCP client.</p>
  <p>
    <a href="https://github.com/eluong1217/stata-rust-remake/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/eluong1217/stata-rust-remake/ci.yml?branch=main&amp;style=flat-square" alt="CI"></a>
    <a href="https://github.com/eluong1217/stata-rust-remake/releases/latest"><img src="https://img.shields.io/github/v/release/eluong1217/stata-rust-remake?style=flat-square" alt="Latest release"></a>
    <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue?style=flat-square" alt="MIT OR Apache-2.0"></a>
  </p>
  <p>
    <a href="#features">Features</a> · <a href="#installation">Installation</a> · <a href="#usage">Usage</a> · <a href="#building-from-source">Build from source</a> · <a href="#roadmap">Roadmap</a>
  </p>
</div>

## Why opendo

The built-in MCP server lets agents run do-files and inspect or export datasets while keeping a session open between runs. You can use the same `.do` and `.dta` inputs as Stata for supported workflows, and fast startup keeps short batch jobs quick.

| Operation (1M rows unless noted) | opendo | Stata 13.1 |
| --- | ---: | ---: |
| Startup (batch mode) | 0.03 s | ~16 s |
| Build dataset (`set obs` + four `generate` commands) | ≤0.09 s | 0.28 s |
| `sort` | 0.37 s | 0.76 s |
| `summarize, detail` | 0.09 s | 0.80 s |
| `regress` | 0.07 s | 0.18 s |
| `egen` mean by group | 0.17 s | 1.12 s |
| `collapse` by group | 0.22 s | 3.14 s |
| `tabulate` (100 groups, Stata faster) | 0.85 s | 0.33 s |
| `save` + `use` (Stata faster) | 0.44 s | 0.07 s |
| `collapse` by group (10M rows) | 2.5 s | 37 s |
| Peak memory during `save` + `use` (10M rows, tracked in [T162](tickets.csv)) | 3.2 GB | ~0.3 GB |

<sub>Measured on 2026-12-07 in one benchmark session with synthetic datasets of 1M and 10M rows, each with four numeric variables. Stata 13.1 used its timer command with commands run quietly, taking the best of three. opendo was timed as whole runs minus a setup-only run. Both ran on the same Apple Silicon Mac under load. These informal measurements are not a rigorous benchmark.</sub>

## Table of contents

- [Why opendo](#why-opendo)
- [Features](#features)
- [Installation](#installation)
- [Usage](#usage)
- [Building from source](#building-from-source)
- [Roadmap](#roadmap)
- [Contributing](#contributing)
- [Notes](#notes)
- [License](#license)

## Features

**Agents & MCP**

<p align="center"><img src="docs/readme/features/agents.png" width="100%" alt="An agent running do-files through the opendo MCP server"></p>

- **Built-in MCP server:** Start `opendo mcp` over standard input and output. It exposes `run_do`, `describe`, `list`, and `export`.
- **Persistent session:** Run a do-file from a path or pass inline source to `run_do`. The tool returns printed output and keeps the session between calls.

Structured JSON results and session snapshots are planned in T163 and T164. See the [roadmap](#roadmap).

**Data in and out**

<p align="center"><img src="docs/readme/features/formats.png" width="100%" alt="Data moving between opendo and supported file formats"></p>

- **Stata datasets:** Read `.dta` releases 113, 114, 115, and 117–119. The Rust library writes releases 117–119, and the do-file `save` command writes release 117.
- **Delimited, Excel, and fixed-width text:** Use `import delimited`, `export delimited`, `import excel`, and `infix` with inline column specifications.
- **CSV and Parquet export:** Convert a `.dta` file with the `opendo export` CLI command.

**Commands & estimation**

<p align="center"><img src="docs/readme/features/speed.png" width="100%" alt="Illustration of quick startup and data processing"></p>

- **Data management:** Generate, replace, and recode values, sort observations, merge and append datasets, reshape between wide and long layouts, and work with labels and formats.
- **Grouped and descriptive statistics:** Compute grouped values with `egen`, aggregate with `collapse` and supported weights, and inspect distributions with `summarize, detail`, `tabulate`, and `tabstat`.
- **Regression and maximum likelihood:** Fit linear models with `regress` and binary outcome models with `logit` and `probit`. Use `margins, dydx()` after `regress`.
- **Panel models:** Set panel identifiers with `xtset`, fit fixed- and random-effects models with `xtreg`, and absorb group effects with `areg`.
- **Estimates and tables:** Store and restore models with `estimates` and format tables with `esttab`, including CSV, RTF, and LaTeX output.

**Desktop app**

<p align="center"><img src="docs/readme/features/gui.png" width="100%" alt="Illustration of the opendo desktop workspace and editors"></p>

- **Interactive workspace:** Run commands in an egui desktop app with Results, History, and Variables panes.
- **Do-file Editor:** Open scripts in tabs and run the whole file or the selected lines.
- **Data Editor:** Browse, filter, and edit the current dataset in a grid.

**Compatibility & clean-room**

<p align="center"><img src="docs/readme/features/compat.png" width="100%" alt="opendo comparing results against a corpus of Stata outputs"></p>

- **Compatibility tests:** CI replays corpus cases against recorded Stata 13.1 output and checks the corpus manifest.
- **Clean-room implementation:** Work from public format specifications, public behavior documentation, and output observed by running real Stata.

## Installation

Download the CLI, desktop app, or both from the [latest GitHub release](https://github.com/eluong1217/stata-rust-remake/releases/latest). The release workflow publishes standalone binaries. In the filenames below, `<tag>` is the release tag.

<details>
<summary>macOS (Apple Silicon)</summary>

Download `opendo-<tag>-aarch64-apple-darwin` for the CLI or `opendo-gui-<tag>-aarch64-apple-darwin` for the desktop app. Rename each downloaded file to `opendo` or `opendo-gui` as appropriate, then make it executable with `chmod +x opendo` or `chmod +x opendo-gui`. Run it from the download directory with `./opendo` or `./opendo-gui`, or move it to a directory on your `PATH`.

</details>

<details>
<summary>Windows (x86-64)</summary>

Download `opendo-<tag>-x86_64-pc-windows-msvc.exe` for the CLI or `opendo-gui-<tag>-x86_64-pc-windows-msvc.exe` for the desktop app. Rename them to `opendo.exe` and `opendo-gui.exe`, respectively. In PowerShell, run either executable from its directory with the `./` prefix, or place it in a directory on your `PATH`.

</details>

<details>
<summary>Linux (x86-64)</summary>

Download `opendo-<tag>-x86_64-unknown-linux-gnu` for the CLI or `opendo-gui-<tag>-x86_64-unknown-linux-gnu` for the desktop app. Rename each downloaded file to `opendo` or `opendo-gui` as appropriate, then make it executable with `chmod +x opendo` or `chmod +x opendo-gui`. Run it from the download directory with `./opendo` or `./opendo-gui`, or move it to a directory on your `PATH`.

</details>

## Usage

| To… | Do this |
| --- | --- |
| Run a do-file | `opendo run analysis.do` |
| Describe a dataset | `opendo describe data.dta` |
| List the first 10 observations | `opendo list data.dta --rows 10` |
| Export a dataset to CSV | `opendo export data.dta --to csv --out data.csv` |
| Export a dataset to Parquet | `opendo export data.dta --to parquet --out data.parquet` |
| Start the MCP server | `opendo mcp` |
| Launch the desktop app | `opendo-gui` |

For an MCP client that uses an `mcpServers` configuration, use the following example. If the client cannot find `opendo` on its `PATH`, set `command` to the full executable path.

```json
{
  "mcpServers": {
    "opendo": {
      "command": "opendo",
      "args": ["mcp"]
    }
  }
}
```

## Building from source

Install stable Rust with [rustup](https://rustup.rs/), then build and check the workspace.

```sh
git clone https://github.com/eluong1217/stata-rust-remake.git
cd stata-rust-remake
cargo build --release
cargo test --workspace
cargo xtask check-layers
cargo xtask corpus verify
cargo xtask scorecard
```

The release binaries are in `target/release/`. The scorecard reports corpus coverage in `scorecard/SCORECARD.md`.

## Roadmap

- **Large datasets (T162):** Lower peak memory during `.dta` reads and writes and speed up `tabulate`.
- **MCP (T163–T164):** Return structured JSON results and add session snapshots, undo, and write guardrails.
- **Graphics (T149–T154):** Add scatter and line plots, graph export, layered plots, histograms, bar charts, and graph combinations.
- **File-format parity (T165–T170):** Add Excel export, more delimited import options, dictionary files, `saveold`, partial dataset reads, and SAS and SPSS support.
- **Verbatim log echo (T171):** Preserve do-file source lines and comments in logs.

See the [roadmap](ROADMAP.md) and [ticket list](tickets.csv) for phases, dependencies, and status.

## Contributing

Follow the [agent guide](AGENTS.md) to pick an eligible ticket, work on one ticket at a time, and run the workspace checks. The [clean-room rules](PROMPT.md#clean-room-rules-non-negotiable) limit sources to public format specifications, public behavior documentation, and output observed by running Stata, and prohibit copying, line-by-line paraphrasing, or decompiling StataCorp code, built-in `.ado` files, or help files. Maintainer-generated corpus outputs are the only Stata-authored files allowed in the repository.

## Notes

Stata is a registered trademark of StataCorp LLC; opendo is not affiliated with or endorsed by StataCorp.

The recorded `.log` and `.dta` outputs in [tests/corpus](tests/corpus/) were generated by running real Stata on the project's own test do-files.

## License

[MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE).
