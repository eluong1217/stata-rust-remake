# opendo-graphics

Part of the opendo workspace. See the root README.

A renderer-neutral graph model plus PNG and SVG renderers. It sits above `opendo-data` in the layering and below `opendo-commands`, so it knows nothing about datasets or commands.

- `GraphSpec`: optional title, x and y axis titles, and `Layer`s (`Scatter` or `Line`, each a list of point runs; a line run ends at a missing value).
- `nice_axis` and `Axis`: tick positions on 1, 2, 5 steps; the axis range is the tick range that covers the data.
- `build_scene(spec, width, height)`: lays the graph out as drawing primitives (rectangles, lines, polylines, circles, text). Both renderers consume the same `Scene`, which is also what tests inspect.
- `render_svg` and `render_png`.
- `GraphStore`: named graphs in memory and the current graph. Unnamed graphs take the name `Graph` and replace the previous one silently; an explicit name needs `replace` to overwrite.

## Library choice

PNG uses `tiny-skia`: pure Rust, small, anti-aliased paths, and already in the workspace lockfile through the GUI. `plotters` was rejected because it brings its own layout and font stack and would not share a scene with the SVG writer. SVG is written by hand.

## Known gaps

- PNG output draws no text (tick labels, titles); SVG has all text. Rasterised text needs a font; a follow-up ticket should embed one.
- Stata 13.1 does not export SVG (`output-file suffix "svg" not recognized`); opendo accepts it as an extension.
- The default export width (1243) and the 4:5.5 aspect ratio come from one Stata 13.1 run on a high-DPI Mac, where `width(300)` produced a 600 pixel file. opendo writes exactly the requested width.
- Colours and sizes approximate the default look and are not pixel-compared.
