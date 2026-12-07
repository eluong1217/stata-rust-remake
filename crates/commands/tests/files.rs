use opendo_commands::{register_files, register_io, register_structural, DataState, Registry};
use opendo_lang::Context;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn run(state: &mut DataState, line: &str) -> Result<(), opendo_lang::StataError> {
    let mut registry = Registry::new();
    register_structural(&mut registry);
    register_io(&mut registry);
    register_files(&mut registry);
    registry.execute(line, state, Context::default())
}

#[test]
fn cd_changes_the_directory_that_use_and_save_honor() -> TestResult {
    let root = std::fs::canonicalize(std::env::temp_dir())?.join("opendo-files-cd");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("sub"))?;
    let mut state = DataState::new();
    state.directory = Some(root.clone());
    run(&mut state, "cd sub")?;
    run(&mut state, "pwd")?;
    assert_eq!(state.output, format!("{}\n", root.join("sub").display()));
    run(&mut state, "save a")?;
    assert!(root.join("sub").join("a.dta").exists());
    state.output.clear();
    run(&mut state, "ls")?;
    run(&mut state, "dir")?;
    assert_eq!(state.output, "a.dta\na.dta\n");
    run(&mut state, "cd ..")?;
    assert_eq!(state.directory, Some(root));
    assert_eq!(run(&mut state, "cd nowhere").err().map(|e| e.rc), Some(170));
    Ok(())
}

#[test]
fn type_prints_a_file() -> TestResult {
    let root = std::env::temp_dir().join("opendo-files-type");
    std::fs::create_dir_all(&root)?;
    std::fs::write(root.join("note.txt"), "one\ntwo\n")?;
    let mut state = DataState::new();
    state.directory = Some(root);
    run(&mut state, "type note.txt")?;
    assert_eq!(state.output, "one\ntwo\n");
    assert_eq!(
        run(&mut state, "type gone.txt").err().map(|e| e.rc),
        Some(601)
    );
    Ok(())
}
