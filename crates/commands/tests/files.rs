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
    assert!(state.output.lines().any(|line| line.ends_with(" a.dta")));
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

#[cfg(unix)]
mod listing {
    use super::*;

    fn fixture(name: &str) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
        let root = std::fs::canonicalize(std::env::temp_dir())?.join(name);
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root)?;
        std::fs::write(root.join("b.txt"), "hello\n")?;
        std::fs::write(root.join("a.txt"), "xy")?;
        std::fs::write(root.join("c.dta"), "")?;
        std::fs::write(root.join(".hidden"), "")?;
        Ok(root)
    }

    fn is_entry(line: &str, name: &str, size: usize) -> bool {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let mode = fields.first().copied().unwrap_or("");
        mode.len() >= 10
            && "-dl".contains(&mode[..1])
            && fields.get(4).copied() == Some(size.to_string().as_str())
            && fields.last().copied() == Some(name)
    }

    #[test]
    fn ls_prints_blank_line_total_and_visible_files() -> TestResult {
        let mut state = DataState::new();
        state.directory = Some(fixture("opendo-ls-plain")?);
        run(&mut state, "ls")?;
        let lines: Vec<&str> = state.output.lines().collect();
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[0], "");
        assert!(lines[1].starts_with("total "));
        assert!(lines[1][6..].chars().all(|c| c.is_ascii_hexdigit()));
        assert!(is_entry(lines[2], "a.txt", 2));
        assert!(is_entry(lines[3], "b.txt", 6));
        assert!(is_entry(lines[4], "c.dta", 0));
        Ok(())
    }

    #[test]
    fn dir_matches_ls() -> TestResult {
        let mut state = DataState::new();
        state.directory = Some(fixture("opendo-ls-dir")?);
        run(&mut state, "ls")?;
        let first = std::mem::take(&mut state.output);
        run(&mut state, "dir")?;
        assert_eq!(first, state.output);
        Ok(())
    }

    #[test]
    fn pattern_lists_only_matches_without_total() -> TestResult {
        let mut state = DataState::new();
        state.directory = Some(fixture("opendo-ls-pattern")?);
        run(&mut state, "ls *.txt")?;
        let lines: Vec<&str> = state.output.lines().collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "");
        assert!(is_entry(lines[1], "a.txt", 2));
        assert!(is_entry(lines[2], "b.txt", 6));
        assert_eq!(run(&mut state, "ls *.zzz").err().map(|e| e.rc), Some(601));
        Ok(())
    }

    #[test]
    fn missing_directory_fails() -> TestResult {
        let mut state = DataState::new();
        state.directory = Some(fixture("opendo-ls-missing")?);
        assert_eq!(run(&mut state, "ls nowhere").err().map(|e| e.rc), Some(170));
        Ok(())
    }
}
