use opendo_commands::{
    register_generation, register_matrix, register_results, register_structural, DataState,
    Registry,
};
use opendo_lang::{Context, StataError};

fn registry() -> Registry<DataState> {
    let mut registry = Registry::new();
    register_structural(&mut registry);
    register_generation(&mut registry);
    register_results(&mut registry);
    register_matrix(&mut registry);
    registry
}

fn run(
    registry: &Registry<DataState>,
    state: &mut DataState,
    line: &str,
) -> Result<(), StataError> {
    registry.execute(line, state, Context::default())
}

fn output_of(lines: &[&str]) -> Result<String, StataError> {
    let registry = registry();
    let mut state = DataState::new();
    for line in lines {
        run(&registry, &mut state, line)?;
    }
    Ok(state.output)
}

fn code_of(lines: &[&str]) -> Option<i32> {
    output_of(lines).err().map(|error| error.rc)
}

#[test]
fn scalars_define_list_and_drop() -> Result<(), StataError> {
    let output = output_of(&[
        "scalar a = 3",
        "scalar define b = a * 2 + 1",
        "scalar s = \"hi\"",
        "scalar list",
        "scalar drop a",
        "scalar list b",
    ])?;
    assert_eq!(
        output,
        "        a =          3\n        b =          7\n        s = hi\n        b =          7\n"
    );
    assert_eq!(code_of(&["scalar list nope"]), Some(111));
    assert_eq!(code_of(&["scalar 1x = 2"]), Some(198));
    Ok(())
}

#[test]
fn scalars_work_in_expressions() -> Result<(), StataError> {
    let registry = registry();
    let mut state = DataState::new();
    state.data = opendo_data::Dataset::with_observations(3);
    for line in [
        "scalar k = 10",
        "generate x = scalar(k) + _n",
        "generate y = k * 2",
        "assert x == 10 + _n",
        "assert y == 20",
    ] {
        run(&registry, &mut state, line)?;
    }
    assert!(state.data.has_variable("y"));
    Ok(())
}

#[test]
fn assert_reports_contradictions() {
    let registry = registry();
    let mut state = DataState::new();
    state.data = opendo_data::Dataset::with_observations(4);
    assert!(run(&registry, &mut state, "generate n = _n").is_ok());
    let error = run(&registry, &mut state, "assert n < 3").err();
    assert_eq!(error.map(|e| e.rc), Some(9));
    assert_eq!(state.output, "  2 contradictions in 4 observations\n");
    assert!(run(&registry, &mut state, "assert n < 3 if n < 3").is_ok());
    assert!(run(&registry, &mut state, "assert n < 3, rc0").is_ok());
    let error = run(&registry, &mut state, "assert n == 1 in 1/2").err();
    assert_eq!(error.map(|e| e.rc), Some(9));
    assert!(state
        .output
        .ends_with("  1 contradiction in 2 observations\n"));
}

#[test]
fn count_populates_return_list() -> Result<(), StataError> {
    let registry = registry();
    let mut state = DataState::new();
    state.data = opendo_data::Dataset::with_observations(5);
    run(&registry, &mut state, "count")?;
    state.output.clear();
    run(&registry, &mut state, "return list")?;
    assert_eq!(state.output, "scalars:\n                  r(N) =  5\n");
    run(&registry, &mut state, "assert r(N) == 5")?;
    state.output.clear();
    run(&registry, &mut state, "return clear")?;
    run(&registry, &mut state, "return list")?;
    run(&registry, &mut state, "ereturn list")?;
    assert_eq!(state.output, "");
    Ok(())
}

#[test]
fn matrix_define_list_and_algebra() -> Result<(), StataError> {
    let output = output_of(&[
        "matrix A = (1, 2 \\ 3, 4)",
        "matrix list A",
        "matrix B = A'",
        "matrix list B",
        "matrix C = A * B + I(2)",
        "matrix list C",
        "matrix D = 2 * A - J(2, 2, 1)",
        "matrix list D",
    ])?;
    let expected = "A[2,2]\n    c1  c2\nr1   1   2\nr2   3   4\n\
B[2,2]\n    r1  r2\nc1   1   3\nc2   2   4\n\
C[2,2]\n    r1  r2\nr1   6  11\nr2  11  26\n\
D[2,2]\n    c1  c2\nr1   1   3\nr2   5   7\n";
    assert_eq!(output, expected);
    Ok(())
}

#[test]
fn matrix_names_and_errors() -> Result<(), StataError> {
    let output = output_of(&[
        "matrix A = (1.5, 2)",
        "matrix colnames A = x y",
        "matrix rownames A = row",
        "matrix list A",
    ])?;
    assert_eq!(
        output,
        "A[1,2]\n            x         y\nrow       1.5         2\n"
    );
    assert_eq!(
        code_of(&["matrix A = (1,2)", "matrix B = A * A"]),
        Some(503)
    );
    assert_eq!(code_of(&["matrix A = (1,2\\3)"]), Some(503));
    assert_eq!(code_of(&["matrix list Z"]), Some(111));
    assert_eq!(
        code_of(&["matrix A = (1)", "matrix drop A", "matrix list A"]),
        Some(111)
    );
    Ok(())
}
