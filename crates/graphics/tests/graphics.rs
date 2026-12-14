use opendo_graphics::{
    build_scene, nice_axis, render_png, render_svg, GraphSpec, GraphStore, Layer, Point, Primitive,
    StoreError,
};

fn points(pairs: &[(f64, f64)]) -> Vec<Point> {
    pairs.iter().map(|&(x, y)| Point { x, y }).collect()
}

fn spec() -> GraphSpec {
    GraphSpec {
        title: Some("T".into()),
        x_title: "x".into(),
        y_title: "Y label".into(),
        layers: vec![
            Layer::scatter("y", points(&[(1.0, 1.0), (2.0, 4.0), (10.0, 100.0)])),
            Layer::line("z", vec![points(&[(1.0, 2.0), (2.0, 3.0)])]),
        ],
    }
}

#[test]
fn axis_ranges_cover_data_with_nice_ticks() {
    let axis = nice_axis([1.0, 10.0].into_iter());
    assert_eq!((axis.min, axis.max), (0.0, 10.0));
    assert_eq!(axis.ticks, vec![0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
    let small = nice_axis([0.1, 0.9].into_iter());
    assert_eq!(small.tick_label(0.2), "0.2");
    let flat = nice_axis([3.0, 3.0].into_iter());
    assert!(flat.min < 3.0 && flat.max > 3.0);
}

#[test]
fn scene_has_one_mark_per_point_and_labels() {
    let scene = build_scene(&spec(), 550, 400);
    assert_eq!(scene.count(|p| matches!(p, Primitive::Circle { .. })), 3);
    assert_eq!(scene.count(|p| matches!(p, Primitive::Polyline { .. })), 1);
    let texts: Vec<&str> = scene.texts().collect();
    assert!(texts.contains(&"Y label") && texts.contains(&"x") && texts.contains(&"T"));
    assert_eq!((scene.y_axis.min, scene.y_axis.max), (0.0, 100.0));
}

#[test]
fn svg_has_requested_width() {
    let scene = build_scene(&spec(), 321, 200);
    let svg = render_svg(&scene);
    assert!(svg.contains("<svg") && svg.contains("width=\"321\" height=\"200\""));
    assert_eq!(svg.matches("<circle").count(), 3);
    assert_eq!(svg.matches("<polyline").count(), 1);
    assert!(svg.contains(">Y label</text>"));
}

#[test]
fn png_has_requested_pixel_size() -> Result<(), Box<dyn std::error::Error>> {
    let scene = build_scene(&spec(), 300, 218);
    let bytes = render_png(&scene)?;
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    assert_eq!((width, height), (300, 218));
    Ok(())
}

#[test]
fn store_names_and_replace() -> Result<(), StoreError> {
    let mut store = GraphStore::new();
    assert!(store.current().is_none());
    store.insert(None, false, spec())?;
    store.insert(None, false, GraphSpec::default())?;
    assert_eq!(store.current_name(), Some("Graph"));
    store.insert(Some("a"), false, spec())?;
    assert_eq!(
        store.insert(Some("a"), false, spec()),
        Err(StoreError::NameExists("a".into()))
    );
    store.insert(Some("a"), true, GraphSpec::default())?;
    assert_eq!(store.names().collect::<Vec<_>>(), vec!["Graph", "a"]);
    assert!(store.remove("a"));
    assert!(store.current().is_none());
    Ok(())
}
