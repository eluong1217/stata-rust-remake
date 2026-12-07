use std::sync::Arc;

use arrow_array::{Float64Array, Int8Array};
use opendo_commands::{
    register_labels, register_preserve, register_sorting, register_structural, DataState, Registry,
};
use opendo_data::StorageType;
use opendo_lang::{run_source, Context, Host, MacroStore, Session, StataError};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn registry() -> Registry<DataState> {
    let mut registry = Registry::new();
    register_structural(&mut registry);
    register_labels(&mut registry);
    register_sorting(&mut registry);
    register_preserve(&mut registry);
    registry
}

fn sample() -> Result<DataState, Box<dyn std::error::Error>> {
    let mut state = DataState::new();
    state.data.add_variable(
        "sex",
        StorageType::Byte,
        Arc::new(Int8Array::from(vec![2, 1, 0])),
    )?;
    state.data.add_variable(
        "x",
        StorageType::Double,
        Arc::new(Float64Array::from(vec![1.5, 2.0, 3.0])),
    )?;
    run(&mut state, "label define sexlbl 0 \"m\" 1 \"f\" 2 \"o\"")?;
    run(&mut state, "label values sex sexlbl")?;
    run(&mut state, "sort sex")?;
    state.changed = false;
    Ok(state)
}

fn run(state: &mut DataState, line: &str) -> Result<(), StataError> {
    registry().execute(line, state, Context::default())
}

fn rc(state: &mut DataState, line: &str) -> Option<i32> {
    run(state, line).err().map(|e| e.rc)
}

#[test]
fn restore_returns_the_original_dataset() -> TestResult {
    let mut state = sample()?;
    let before = state.data.clone();
    run(&mut state, "preserve")?;
    run(&mut state, "drop if x > 1.7")?;
    run(&mut state, "sort x")?;
    assert_eq!(state.data.n_obs(), 1);
    assert!(state.changed);
    run(&mut state, "restore")?;
    assert_eq!(state.data.n_obs(), 3);
    assert_eq!(state.data.sorted_by(), ["sex"]);
    assert_eq!(state.data.value_labels(), before.value_labels());
    assert_eq!(
        format!("{:?}", state.data.column("x")),
        format!("{:?}", before.column("x"))
    );
    assert!(!state.changed);
    Ok(())
}

#[test]
fn restore_preserve_keeps_the_snapshot() -> TestResult {
    let mut state = sample()?;
    run(&mut state, "preserve")?;
    run(&mut state, "drop in 1")?;
    run(&mut state, "restore, preserve")?;
    assert_eq!(state.data.n_obs(), 3);
    run(&mut state, "drop in 1/2")?;
    run(&mut state, "restore")?;
    assert_eq!(state.data.n_obs(), 3);
    assert_eq!(rc(&mut state, "restore"), Some(622));
    Ok(())
}

#[test]
fn restore_not_discards_the_snapshot() -> TestResult {
    let mut state = sample()?;
    run(&mut state, "preserve")?;
    run(&mut state, "drop in 1")?;
    run(&mut state, "restore, not")?;
    assert_eq!(state.data.n_obs(), 2);
    assert_eq!(rc(&mut state, "restore"), Some(622));
    Ok(())
}

#[test]
fn misuse_fails() -> TestResult {
    let mut state = sample()?;
    assert_eq!(rc(&mut state, "restore"), Some(622));
    run(&mut state, "preserve")?;
    assert_eq!(rc(&mut state, "preserve"), Some(621));
    assert_eq!(rc(&mut state, "restore, bogus"), Some(198));
    Ok(())
}

struct Front {
    registry: Registry<DataState>,
    state: DataState,
    child: String,
}

impl Host for Front {
    fn execute(
        &mut self,
        command: &str,
        _macros: &mut MacroStore,
        context: Context,
    ) -> Result<(), StataError> {
        self.registry.execute(command, &mut self.state, context)
    }
    fn condition(&mut self, _e: &str, _c: Context) -> Result<bool, StataError> {
        Ok(true)
    }
    fn expand_varlist(&mut self, _v: &str) -> Result<Vec<String>, StataError> {
        Ok(Vec::new())
    }
    fn enter_do_file(&mut self) {
        self.state.enter_level();
    }
    fn leave_do_file(&mut self) {
        self.state.leave_level();
    }
    fn read_file(&mut self, _path: &str) -> Result<String, StataError> {
        Ok(self.child.clone())
    }
}

#[test]
fn preserved_data_is_restored_when_the_called_do_file_ends() -> TestResult {
    let mut front = Front {
        registry: registry(),
        state: sample()?,
        child: "preserve\ndrop in 1/2\n".to_string(),
    };
    run_source(&mut Session::default(), "main.do", "do child\n", &mut front)?;
    assert_eq!(front.state.data.n_obs(), 3);
    run_source(
        &mut Session::default(),
        "main.do",
        "preserve\ndo child\ndrop in 1\n",
        &mut front,
    )?;
    assert_eq!(front.state.data.n_obs(), 2);
    run(&mut front.state, "restore")?;
    assert_eq!(front.state.data.n_obs(), 3);
    Ok(())
}
