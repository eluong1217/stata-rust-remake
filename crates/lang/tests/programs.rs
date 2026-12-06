use std::collections::HashMap;

use opendo_lang::{run_source, Context, Host, MacroScope, MacroStore, Session, StataError};

#[derive(Default)]
struct Recorder {
    files: HashMap<String, String>,
    seen: Vec<String>,
}

impl Host for Recorder {
    fn execute(
        &mut self,
        command: &str,
        macros: &mut MacroStore,
        _context: Context,
    ) -> Result<(), StataError> {
        if let Some(body) = command.strip_prefix("local ") {
            return macros
                .define(MacroScope::Local, body)
                .map_err(|e| StataError::new(198, e.to_string()));
        }
        let word = command.split_whitespace().next().unwrap_or("");
        if !matches!(word, "display" | "drop") {
            return Err(StataError::new(
                199,
                format!("command {word} not implemented"),
            ));
        }
        self.seen.push(command.to_string());
        Ok(())
    }

    fn condition(&mut self, expression: &str, _context: Context) -> Result<bool, StataError> {
        let (left, right) = expression.split_once("==").unwrap_or(("1", "1"));
        Ok(left.trim() == right.trim())
    }

    fn expand_varlist(&mut self, varlist: &str) -> Result<Vec<String>, StataError> {
        Ok(varlist.split_whitespace().map(str::to_string).collect())
    }

    fn read_file(&mut self, path: &str) -> Result<String, StataError> {
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| StataError::new(601, format!("file {path} not found")))
    }
}

fn run(
    source: &str,
    files: &[(&str, &str)],
) -> (Vec<String>, Result<(), opendo_lang::DoError>, Session) {
    let mut host = Recorder {
        files: files
            .iter()
            .map(|(n, b)| (n.to_string(), b.to_string()))
            .collect(),
        seen: Vec::new(),
    };
    let mut session = Session {
        ado_path: vec!["ado".to_string()],
        ..Session::default()
    };
    let result = run_source(&mut session, "main.do", source, &mut host);
    (host.seen, result, session)
}

#[test]
fn args_and_locals_are_scoped_to_the_call() {
    let source = "program define show\n args first second\n display `first'|`second'|`0'\nend\nlocal first outer\nshow a \"b c\"\nshow z\ndisplay `first'";
    let (seen, result, _) = run(source, &[]);
    assert_eq!(result, Ok(()));
    assert_eq!(
        seen,
        ["display a|b c|a \"b c\"", "display z||z", "display outer"]
    );
}

#[test]
fn control_flow_and_exit_inside_programs() {
    let source = "program define loop\n forvalues i = 1/3 {\n  display `i'\n  if `i' == 2 {\n   exit\n  }\n }\n display not reached\nend\nloop\ndisplay after";
    let (seen, result, _) = run(source, &[]);
    assert_eq!(result, Ok(()));
    assert_eq!(seen, ["display 1", "display 2", "display after"]);
}

#[test]
fn redefine_and_drop_use_stata_codes() {
    let define = "program define p\n display x\nend\n";
    let rc = |tail: &str| run(&format!("{define}{tail}"), &[]).1.err().map(|e| e.rc);
    assert_eq!(rc("program define p\n display y\nend"), Some(110));
    assert_eq!(rc("program define p, replace\n display y\nend"), None);
    assert_eq!(rc("program drop p\np"), Some(199));
    assert_eq!(rc("program drop nosuch"), Some(111));
    assert_eq!(rc("capture program drop nosuch\np"), None);
}

#[test]
fn errors_inside_programs_report_definition_file_and_line() {
    let source = "program define bad\n display ok\n bogus here\nend\nbad";
    let (seen, result, _) = run(source, &[]);
    let error = result.unwrap_err();
    assert_eq!(
        (error.file.as_str(), error.line, error.rc),
        ("main.do", 3, 199)
    );
    assert_eq!(seen, ["display ok"]);
}

#[test]
fn ado_files_are_found_on_the_ado_path() {
    let ado = "*! tiny\nprogram define tiny\n args word\n display `word'\nend\n";
    let (seen, result, session) = run("tiny hello\ntiny again", &[("ado/tiny.ado", ado)]);
    assert_eq!(result, Ok(()));
    assert_eq!(seen, ["display hello", "display again"]);
    assert!(session.programs.contains_key("tiny"));
    let (_, result, _) = run("nosuch", &[]);
    assert_eq!(result.unwrap_err().rc, 199);
}

#[test]
fn tempnames_are_unique_and_tempvars_are_dropped() {
    let source = "program define t\n tempvar a b\n tempname n\n display `a' `b' `n'\nend\nt\nt";
    let (seen, result, _) = run(source, &[]);
    assert_eq!(result, Ok(()));
    assert_eq!(
        seen,
        [
            "display __000001 __000002 __000003",
            "drop __000001",
            "drop __000002",
            "display __000004 __000005 __000006",
            "drop __000004",
            "drop __000005"
        ]
    );
}
