# Graphics design note

Crate `opendo-graphics` (layer between `opendo-data` and `opendo-commands`). Commands in `crates/commands/src/graph.rs` build a `GraphSpec` from the dataset and put it in `DataState::graphs` (a `GraphStore`).

Flow: command -> `GraphSpec` -> `GraphStore` (named graphs, current graph) -> `build_scene` -> `Scene` of primitives -> `render_png` or `render_svg`. `graph export` renders the current graph.

Observed in Stata 13.1: `graph export` without a graph is `could not find Graph window`, r(693); a name clash is `graph NAME already exists`, r(110); width() and height() must be 8 to 16,000, r(198); an unknown suffix is r(198).

Where later tickets plug in:
- T150 (twoway layers, axis and title options): `GraphSpec` fields (`title`, axis titles, axis ranges and tick overrides in `Axis`), more `LayerKind`s (area, connected), a `twoway` command that builds several layers. Option parsing goes in `graph.rs`.
- T151 (legend, marker and line appearance): per-`Layer` style fields, a legend block in `build_scene` (`scene.rs`).
- T152 (histogram): computes bins in commands, emits a new `LayerKind::Bar` with rectangles; `Primitive::Rect` already exists.
- T153 (graph bar with over() and asyvars): categorical x axis in `Axis`, bar layers, legend entries.
- T154 (graph combine): `GraphStore::get` supplies the named specs; add a composite spec or a scene composer that places child scenes in a grid.
- Follow-ups outside T150-T154: text rendering in PNG (embedded font), and a GUI Graph window that displays the current graph's PNG.
