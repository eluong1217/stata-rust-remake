use opendo_commands::{register_ado, register_generation, register_graph, DataState, Registry};
use opendo_graphics::{build_scene, Primitive};
use opendo_lang::{Context, StataError};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn run(state: &mut DataState, line: &str) -> Result<(), StataError> {
    let mut registry = Registry::new();
    register_ado(&mut registry);
    register_generation(&mut registry);
    register_graph(&mut registry);
    registry.execute(line, state, Context::default())
}

fn state_with_data(tag: &str) -> Result<DataState, Box<dyn std::error::Error>> {
    let root = std::fs::canonicalize(std::env::temp_dir())?.join(format!("opendo-graph-{tag}"));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root)?;
    let mut state = DataState::new();
    state.directory = Some(root);
    run(&mut state, "set obs 5")?;
    run(&mut state, "generate x = _n")?;
    run(&mut state, "generate y = x^2")?;
    run(&mut state, "generate str1 s = \"a\"")?;
    Ok(state)
}

fn dims(path: &std::path::Path) -> Result<(u32, u32), Box<dyn std::error::Error>> {
    let bytes = std::fs::read(path)?;
    Ok((
        u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]),
        u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]),
    ))
}

fn root(state: &DataState) -> Result<std::path::PathBuf, &'static str> {
    state.directory.clone().ok_or("no directory")
}

#[test]
fn scatter_builds_a_spec_with_one_point_per_row() -> TestResult {
    let mut state = state_with_data("scatter")?;
    run(&mut state, "scatter y x")?;
    let spec = state.graphs.current().ok_or("no graph")?;
    assert_eq!(spec.layers.len(), 1);
    assert_eq!(spec.layers[0].points().count(), 5);
    assert_eq!(spec.x_title, "x");
    assert_eq!((spec.x_axis().min, spec.x_axis().max), (1.0, 5.0));
    assert_eq!(spec.y_axis().max, 25.0);
    run(&mut state, "scatter y x if x > 2")?;
    let spec = state.graphs.current().ok_or("no graph")?;
    assert_eq!(spec.layers[0].points().count(), 3);
    run(&mut state, "scatter y x x")?;
    let spec = state.graphs.current().ok_or("no graph")?;
    assert_eq!(spec.layers.len(), 2);
    Ok(())
}

#[test]
fn line_breaks_at_missing_values() -> TestResult {
    let mut state = state_with_data("line")?;
    run(&mut state, "replace y = . in 3")?;
    run(&mut state, "line y x")?;
    let spec = state.graphs.current().ok_or("no graph")?;
    assert_eq!(spec.layers[0].runs.len(), 2);
    let scene = build_scene(spec, 400, 300);
    assert_eq!(scene.count(|p| matches!(p, Primitive::Polyline { .. })), 2);
    Ok(())
}

#[test]
fn syntax_errors_match_stata() -> TestResult {
    let mut state = state_with_data("errors")?;
    assert_eq!(run(&mut state, "scatter y").err().map(|e| e.rc), Some(102));
    assert_eq!(
        run(&mut state, "scatter y s").err().map(|e| e.rc),
        Some(109)
    );
    assert_eq!(
        run(&mut state, "scatter y nosuch").err().map(|e| e.rc),
        Some(111)
    );
    assert_eq!(
        run(&mut state, "scatter y x, bogus").err().map(|e| e.rc),
        Some(198)
    );
    assert_eq!(run(&mut state, "graph foo").err().map(|e| e.rc), Some(198));
    Ok(())
}

#[test]
fn export_without_a_graph_fails_with_693() -> TestResult {
    let mut state = state_with_data("nograph")?;
    let error = run(&mut state, "graph export a.png")
        .err()
        .ok_or("no error")?;
    assert_eq!(error.rc, 693);
    assert_eq!(error.message, "could not find Graph window");
    run(&mut state, "scatter y x")?;
    run(&mut state, "graph drop _all")?;
    assert_eq!(
        run(&mut state, "graph export a.png").err().map(|e| e.rc),
        Some(693)
    );
    assert_eq!(
        run(&mut state, "graph drop zz").err().map(|e| e.rc),
        Some(111)
    );
    Ok(())
}

#[test]
fn name_replace_semantics() -> TestResult {
    let mut state = state_with_data("names")?;
    run(&mut state, "scatter y x, name(g1)")?;
    let error = run(&mut state, "scatter y x, name(g1)")
        .err()
        .ok_or("no error")?;
    assert_eq!(
        (error.rc, error.message.as_str()),
        (110, "graph g1 already exists")
    );
    run(&mut state, "line y x, name(g1, replace)")?;
    assert_eq!(state.graphs.current_name(), Some("g1"));
    assert_eq!(
        state.graphs.get("g1").ok_or("missing")?.layers[0].kind,
        opendo_graphics::LayerKind::Line
    );
    run(&mut state, "scatter y x")?;
    run(&mut state, "scatter y x")?;
    assert_eq!(
        state.graphs.names().collect::<Vec<_>>(),
        vec!["Graph", "g1"]
    );
    run(&mut state, "graph drop g1")?;
    assert_eq!(state.graphs.names().collect::<Vec<_>>(), vec!["Graph"]);
    Ok(())
}

#[test]
fn export_png_and_svg_with_requested_width() -> TestResult {
    let mut state = state_with_data("export")?;
    run(&mut state, "scatter y x")?;
    let dir = root(&state)?;
    run(&mut state, "graph export a.png, width(300)")?;
    assert_eq!(dims(&dir.join("a.png"))?, (300, 218));
    assert!(state.output.contains("(file a.png written in PNG format)"));
    run(&mut state, "graph export h.png, width(500) height(500)")?;
    assert_eq!(dims(&dir.join("h.png"))?, (500, 500));
    run(&mut state, "graph export b.svg, width(321)")?;
    let svg = std::fs::read_to_string(dir.join("b.svg"))?;
    assert!(svg.contains("width=\"321\""));
    assert_eq!(svg.matches("<circle").count(), 5);
    assert!(svg.contains(">y</text>"));
    Ok(())
}

#[test]
fn export_option_errors() -> TestResult {
    let mut state = state_with_data("export-errors")?;
    run(&mut state, "scatter y x")?;
    run(&mut state, "graph export a.png, width(100)")?;
    let rc = |state: &mut DataState, line: &str| run(state, line).err().map(|e| e.rc);
    assert_eq!(rc(&mut state, "graph export a.png"), Some(602));
    assert_eq!(
        rc(&mut state, "graph export a.png, replace width(7)"),
        Some(198)
    );
    assert_eq!(
        rc(&mut state, "graph export a.png, replace width(16001)"),
        Some(198)
    );
    assert_eq!(
        rc(&mut state, "graph export a.png, replace height(abc)"),
        Some(198)
    );
    assert_eq!(rc(&mut state, "graph export d.xyz"), Some(198));
    assert_eq!(rc(&mut state, "graph export"), Some(198));
    assert_eq!(
        rc(&mut state, "graph export a.png, replace width(200)"),
        None
    );
    Ok(())
}
