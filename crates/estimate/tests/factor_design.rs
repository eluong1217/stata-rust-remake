use opendo_estimate::{expand, parse_terms, Design, FvError, TsSet};
use std::collections::HashMap;

const NAN: f64 = f64::NAN;

fn vars(items: &[(&str, &[f64])]) -> HashMap<String, Vec<f64>> {
    items
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_vec()))
        .collect()
}

fn design(spec: &str, data: &HashMap<String, Vec<f64>>, ts: Option<&TsSet>) -> Design {
    expand(&parse_terms(spec).unwrap(), data, ts).unwrap()
}

fn names(d: &Design) -> Vec<&str> {
    d.columns.iter().map(|c| c.name.as_str()).collect()
}

fn column<'a>(d: &'a Design, name: &str) -> &'a [f64] {
    &d.columns.iter().find(|c| c.name == name).unwrap().values
}

#[test]
fn factor_levels_and_base() {
    let data = vars(&[("rep78", &[1.0, 2.0, 3.0, 2.0])]);
    let d = design("i.rep78", &data, None);
    assert_eq!(names(&d), ["1b.rep78", "2.rep78", "3.rep78"]);
    assert!(d.columns[0].base && !d.columns[1].base);
    assert_eq!(column(&d, "2.rep78"), [0.0, 1.0, 0.0, 1.0]);
}

#[test]
fn explicit_base_and_no_base() {
    let data = vars(&[("x", &[1.0, 2.0, 3.0])]);
    assert_eq!(names(&design("ib3.x", &data, None)), ["1.x", "2.x", "3b.x"]);
    let d = design("ibn.x", &data, None);
    assert_eq!(names(&d), ["1.x", "2.x", "3.x"]);
    assert!(d.columns.iter().all(|c| !c.base));
}

#[test]
fn single_level_indicator() {
    let data = vars(&[("x", &[1.0, 2.0, 3.0])]);
    let d = design("2.x", &data, None);
    assert_eq!(names(&d), ["2.x"]);
    assert_eq!(d.columns[0].values, [0.0, 1.0, 0.0]);
}

#[test]
fn continuous_and_interaction_names() {
    let data = vars(&[("x", &[1.0, 2.0, 3.0]), ("z", &[2.0, 3.0, 4.0])]);
    let d = design("x c.x#c.z", &data, None);
    assert_eq!(names(&d), ["x", "c.x#c.z"]);
    assert_eq!(d.columns[1].values, [2.0, 6.0, 12.0]);
}

#[test]
fn factorial_expansion_order() {
    let data = vars(&[("a", &[0.0, 1.0, 0.0, 1.0]), ("b", &[1.0, 1.0, 2.0, 2.0])]);
    let d = design("i.a##i.b", &data, None);
    assert_eq!(
        names(&d),
        [
            "0b.a",
            "1.a",
            "1b.b",
            "2.b",
            "0b.a#1b.b",
            "0b.a#2.b",
            "1.a#1b.b",
            "1.a#2.b"
        ]
    );
    assert!(d.columns[4].base && d.columns[5].base && d.columns[6].base && !d.columns[7].base);
    assert_eq!(column(&d, "1.a#2.b"), [0.0, 0.0, 0.0, 1.0]);
}

#[test]
fn three_way_order_and_bare_interaction() {
    let data = vars(&[("a", &[0.0, 1.0]), ("b", &[0.0, 1.0]), ("c", &[0.0, 1.0])]);
    let d = design("a#b", &data, None);
    assert_eq!(names(&d)[3], "1.a#1.b");
    let terms = parse_terms("a##b##c").unwrap();
    let shape: Vec<usize> = terms.iter().map(Vec::len).collect();
    assert_eq!(shape, [1, 1, 2, 1, 2, 2, 3]);
}

#[test]
fn factor_by_continuous() {
    let data = vars(&[("a", &[0.0, 1.0, 1.0]), ("x", &[5.0, 6.0, 7.0])]);
    let d = design("i.a##c.x", &data, None);
    assert_eq!(names(&d), ["0b.a", "1.a", "x", "0b.a#c.x", "1.a#c.x"]);
    assert_eq!(column(&d, "1.a#c.x"), [0.0, 6.0, 7.0]);
}

#[test]
fn duplicate_columns_dropped() {
    let data = vars(&[("a", &[0.0, 1.0]), ("b", &[0.0, 1.0])]);
    assert_eq!(names(&design("i.a i.a##i.b", &data, None)).len(), 8);
}

#[test]
fn sample_excludes_missing_and_levels_follow_sample() {
    let data = vars(&[("a", &[1.0, 2.0, 3.0]), ("x", &[1.0, 1.0, NAN])]);
    let d = design("i.a x", &data, None);
    assert_eq!(d.sample, [true, true, false]);
    assert_eq!(names(&d), ["1b.a", "2.a", "x"]);
}

#[test]
fn bad_factor_values_and_errors() {
    let terms = parse_terms("i.a").unwrap();
    for bad in [-1.0, 1.5, 40000.0] {
        let data = vars(&[("a", &[0.0, bad])]);
        let err = expand(&terms, &data, None).unwrap_err();
        assert_eq!(err.r_code(), 452);
    }
    let empty = HashMap::new();
    assert_eq!(expand(&terms, &empty, None).unwrap_err().r_code(), 111);
    assert_eq!(parse_terms("i.").unwrap_err().r_code(), 198);
    assert!(parse_terms("a#b##c").is_err());
    assert!(parse_terms("L.i.x").is_err());
    assert!(parse_terms("").is_err());
}

fn panel_data() -> (HashMap<String, Vec<f64>>, TsSet) {
    let data = vars(&[("y", &[10.0, 12.0, 15.0, 1.0, 2.0, 4.0])]);
    let time = [1.0, 2.0, 3.0, 1.0, 2.0, 4.0];
    let id = [1.0, 1.0, 1.0, 2.0, 2.0, 2.0];
    (data, TsSet::new(&time, Some(&id), 1.0).unwrap())
}

#[test]
fn lag_lead_difference_with_panels_and_gaps() {
    let (data, ts) = panel_data();
    let d = design("L.y F.y D.y S2.y D2.y", &data, Some(&ts));
    assert_eq!(names(&d), ["L.y", "F.y", "D.y", "S2.y", "D2.y"]);
    assert_eq!(d.sample, [false; 6]);
}

#[test]
fn ts_values_row_by_row() {
    let (data, ts) = panel_data();
    let y = &data["y"];
    let opts = |spec: &str| {
        let terms = parse_terms(spec).unwrap();
        ts.apply(y, &terms[0][0].ts)
    };
    let lag = opts("L.y");
    assert!(lag[0].is_nan() && lag[3].is_nan() && lag[5].is_nan());
    assert_eq!(&lag[1..3], [10.0, 12.0]);
    assert_eq!(lag[4], 1.0);
    let lead = opts("F.y");
    assert_eq!(lead[0], 12.0);
    assert!(lead[2].is_nan() && lead[4].is_nan());
    let diff = opts("D.y");
    assert_eq!(&diff[1..3], [2.0, 3.0]);
    assert!(diff[5].is_nan());
    let second = opts("D2.y");
    assert_eq!(second[2], 1.0);
    assert!(second[1].is_nan());
    assert_eq!(opts("S2.y")[2], 5.0);
    assert_eq!(opts("L.D.y")[2], 2.0);
}

#[test]
fn numlist_expands_to_terms() {
    let (data, ts) = panel_data();
    let d = design("L(1/2).y", &data, Some(&ts));
    assert_eq!(names(&d), ["L.y", "L2.y"]);
    assert_eq!(d.sample, [false, false, true, false, false, false]);
    assert_eq!(d.columns[1].values, [10.0]);
}

#[test]
fn ts_requires_tsset_and_unique_time() {
    let data = vars(&[("y", &[1.0, 2.0])]);
    let terms = parse_terms("L.y").unwrap();
    assert_eq!(expand(&terms, &data, None).unwrap_err(), FvError::NotTsset);
    let dup = TsSet::new(&[1.0, 1.0], None, 1.0).err().unwrap();
    assert_eq!(dup.r_code(), 451);
}

#[test]
fn ts_with_delta_and_interaction_label() {
    let data = vars(&[("y", &[1.0, 2.0, 3.0]), ("a", &[0.0, 1.0, 1.0])]);
    let ts = TsSet::new(&[10.0, 20.0, 30.0], None, 10.0).unwrap();
    let d = design("L.y i.a#c.L.y", &data, Some(&ts));
    assert_eq!(d.columns[0].values, [1.0, 2.0]);
    assert_eq!(names(&d), ["L.y", "1b.a#c.L.y"]);
}
