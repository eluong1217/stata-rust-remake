use opendo_commands::{DataState, Registry};
use opendo_estimate::{register_all, EStore};
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn do_file_style_data_creation_then_regress() -> TestResult {
    let mut registry = Registry::new();
    register_all(&mut registry);
    let mut state = DataState::new();
    for line in [
        "set obs 20",
        "generate x = _n",
        "generate y = 3 + 2 * x + mod(_n, 3)",
        "regress y x",
    ] {
        registry.execute(line, &mut state, Context::default())?;
    }
    state
        .estimates
        .as_ref()
        .and_then(|boxed| boxed.downcast_ref::<EStore>())
        .ok_or("no estimates")?;
    assert_eq!(state.data.n_obs(), 20);
    Ok(())
}
