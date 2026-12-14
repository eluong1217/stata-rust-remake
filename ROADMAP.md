# Roadmap

Generated from tickets.csv.

## Phase 0 Setup

- T001: Workspace scaffold
- T002: CI pipeline
- T003: Layering enforcement
- T004: Oracle corpus infrastructure

## Phase 1 DTA

- T010: Header and version detection
- T011: Variable metadata
- T012: Data section and missing values
- T013: strL support
- T014: Value labels and characteristics
- T015: Text encoding
- T016: Writer
- T017: Fuzzing and robustness

## Phase 2 Data

- T020: Dataset model
- T021: Missing value semantics
- T022: Frames and preserve/restore
- T023: DTA bridge and CSV/Parquet I/O

## Phase 3 CLI v0

- T030: describe and export commands
- T031: Release builds

## Phase 4 Language

- T040: Line handling
- T041: Macro expander
- T042: Command grammar parser
- T043: Varlist resolution
- T044: Expression parser
- T045: Vectorized evaluator
- T046: Control flow
- T047: Do-file runtime
- T048: Logging and display

## Phase 5 Commands

- T050: Command registry
- T051a: Data management: session state and structural commands
- T051b: Data management: generate, replace, sort, gsort
- T051c: Data management: use and save
- T051d: Data management: describe and list
- T052: Labels and formats
- T053: egen core
- T054: merge and append
- T055: reshape
- T056: Aggregation and conversion
- T057: Descriptive statistics
- T058: Import and export
- T059: Scalars and returned results

## Phase 6 Estimation

- T060: OLS and results store
- T061: Variance estimators and weights
- T062: Factor variables and TS operators
- T063: Post-estimation
- T064: Maximum likelihood models
- T065: Panel models

## Phase 7 Compatibility

- T070: Command-frequency study
- T071: Compatibility scorecard

## Phase 8 Ado programs

- T080: Program definitions
- T081: Community package test set

## Phase 9 GUI

- T090: App shell
- T091: Data browser
- T092: Do-file editor
- T093: Portable mode

## Phase 10 Agents

- T100: MCP server
- T163: MCP results as structured JSON
- T164: MCP snapshots, undo and write guardrails

## Phase 11 Mata

- T110: Mata design spike

## Phase 12 Graphics

- T149: Graphics design and core (scatter, line, graph export)
- T150: twoway layers and axis/title options
- T151: Legend, marker and line appearance
- T152: histogram
- T153: graph bar with over() and asyvars
- T154: graph combine
- T176: Text in PNG graph exports
- T178: graph dir and graph display
