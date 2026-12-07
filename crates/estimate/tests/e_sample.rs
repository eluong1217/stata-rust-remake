use std::error::Error;
use std::sync::Arc;

use arrow_array::Float64Array;
use opendo_commands::{DataState, Registry};
use opendo_data::StorageType;
use opendo_estimate::register_all;
use opendo_eval::{evaluate, Column};
use opendo_lang::{Context, Expr};

type TestResult = Result<(), Box<dyn Error>>;

fn state() -> Result<DataState, Box<dyn Error>> {
    let mut state = DataState::new();
    let columns = [
        ("y", [2.0, 4.0, 5.0, 4.0, 5.0, 9.0].map(Some).to_vec()),
        (
            "x",
            vec![Some(1.0), Some(2.0), Some(3.0), Some(4.0), Some(5.0), None],
        ),
        ("z", [1.0, 0.0, 1.0, 0.0, 1.0, 1.0].map(Some).to_vec()),
    ];
    for (name, values) in columns {
        state.data.add_variable(
            name,
            StorageType::Double,
            Arc::new(Float64Array::from(values)),
        )?;
    }
    Ok(state)
}

fn column(state: &DataState, name: &str) -> Result<Vec<Option<f64>>, Box<dyn Error>> {
    match evaluate(&Expr::Variable(name.to_string()), &state.data)? {
        Column::Numeric(values) => Ok(values.into_iter().map(|v| v.as_number()).collect()),
        Column::Text(_) => Err("text".into()),
    }
}

#[test]
fn e_sample_marks_rows_used_and_survives_sort_and_restore() -> TestResult {
    let mut state = state()?;
    let mut registry = Registry::new();
    register_all(&mut registry);
    let mut run = |text: &str| registry.execute(text, &mut state, Context::default());
    run("generate pre = e(sample)")?;
    run("regress y x if z == 1")?;
    run("generate s = e(sample)")?;
    run("predict r if e(sample), residuals")?;
    run("sort x")?;
    run("generate s2 = e(sample)")?;
    run("estimates store m1")?;
    run("regress y x")?;
    run("estimates restore m1")?;
    run("generate s3 = e(sample)")?;
    run("regress y x")?;
    run("generate s4 = e(sample)")?;
    run("ereturn clear")?;
    run("generate s5 = e(sample)")?;
    assert_eq!(column(&state, "pre")?, vec![Some(0.0); 6]);
    let used = [1.0, 0.0, 1.0, 0.0, 1.0, 0.0].map(Some).to_vec();
    assert_eq!(column(&state, "s")?, used);
    let r = column(&state, "r")?;
    assert!(r[0].is_some() && r[2].is_some() && r[4].is_some());
    assert!(r[1].is_none() && r[3].is_none() && r[5].is_none());
    let after = column(&state, "s2")?;
    let x = column(&state, "x")?;
    for (flag, x) in after.iter().zip(&x) {
        let expected = matches!(x, Some(v) if [1.0, 3.0, 5.0].contains(v));
        assert_eq!(*flag, Some(f64::from(expected)));
    }
    assert_eq!(column(&state, "s3")?, after);
    assert_eq!(column(&state, "s4")?.iter().flatten().sum::<f64>(), 5.0);
    assert_eq!(column(&state, "s5")?, vec![Some(0.0); 6]);
    Ok(())
}
