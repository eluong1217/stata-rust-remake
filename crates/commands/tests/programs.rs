use std::sync::Arc;

use arrow_array::{Float32Array, Float64Array, Int8Array};
use opendo_commands::{
    register_describe, register_generation, register_io, register_sorting, register_structural,
    DataState, Registry,
};
use opendo_data::{dataset_from_dta, StorageType};
use opendo_dta::read_dta;
use opendo_eval::{evaluate, Column};
use opendo_lang::{
    parse_expression, resolve_varlist, run_source, Context, Host, MacroScope, MacroStore, Session,
    StataError,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct Front {
    registry: Registry<DataState>,
    state: DataState,
}

impl Host for Front {
    fn execute(
        &mut self,
        command: &str,
        macros: &mut MacroStore,
        context: Context,
    ) -> Result<(), StataError> {
        if let Some(body) = command.strip_prefix("local ") {
            return macros
                .define(MacroScope::Local, body)
                .map_err(|e| StataError::new(198, e.to_string()));
        }
        if command.starts_with("version") {
            return Ok(());
        }
        if command == "display _rc" {
            self.state.print(&context.rc.to_string());
            return Ok(());
        }
        self.registry.execute(command, &mut self.state, context)
    }

    fn condition(&mut self, _expression: &str, _context: Context) -> Result<bool, StataError> {
        Ok(true)
    }

    fn expand_varlist(&mut self, varlist: &str) -> Result<Vec<String>, StataError> {
        let names: Vec<&str> = self.state.data.variable_names().collect();
        resolve_varlist(varlist, &names).map_err(|e| StataError::new(111, e.to_string()))
    }
}

fn front() -> Result<Front, Box<dyn std::error::Error>> {
    let mut registry = Registry::new();
    register_structural(&mut registry);
    register_generation(&mut registry);
    register_sorting(&mut registry);
    let mut state = DataState::new();
    state.data.add_variable(
        "id",
        StorageType::Byte,
        Arc::new(Int8Array::from(vec![1, 2, 3, 4])),
    )?;
    state.data.add_variable(
        "x",
        StorageType::Double,
        Arc::new(Float64Array::from(vec![
            Some(5.0),
            Some(-2.0),
            None,
            Some(3.0),
        ])),
    )?;
    Ok(Front { registry, state })
}

fn numbers(front: &Front, name: &str) -> Result<Vec<Option<f64>>, Box<dyn std::error::Error>> {
    match evaluate(&parse_expression(name)?, &front.state.data)? {
        Column::Numeric(values) => Ok(values.iter().map(|v| v.as_number()).collect()),
        Column::Text(_) => Err("text".into()),
    }
}

const MARKPOS: &str = "*! markpos 1.0
program define markpos
    version 13
    syntax varname [if] [in], GENerate(name) [Cutoff(real 0)]
    marksample touse
    tempvar flag
    quietly generate byte `flag' = `varlist' > `cutoff' if `touse'
    quietly generate byte `generate' = `flag'
end
";

#[test]
fn hand_written_ado_program_runs_unmodified() -> TestResult {
    let dir = std::env::temp_dir().join("opendo-ado-markpos");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("markpos.ado"), MARKPOS)?;
    let mut front = front()?;
    let mut session = Session {
        ado_path: vec![dir.to_string_lossy().into_owned()],
        ..Session::default()
    };
    let source = "markpos x if id > 1, gen(res)\nmarkpos x, generate(all) cutoff(4)\n";
    run_source(&mut session, "main.do", source, &mut front)?;
    assert_eq!(numbers(&front, "res")?, [None, Some(0.0), None, Some(1.0)]);
    assert_eq!(
        numbers(&front, "all")?,
        [Some(1.0), Some(0.0), None, Some(0.0)]
    );
    let names: Vec<&str> = front.state.data.variable_names().collect();
    assert_eq!(names, ["id", "x", "res", "all"]);
    Ok(())
}

#[test]
fn ado_program_corpus_case() -> TestResult {
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/ado_program");
    let case = std::fs::read_to_string(dir.join("case.do"))?;
    let log = std::fs::read_to_string(dir.join("expected.log"))?;
    let source = case
        .split_once("save input, replace\n")
        .and_then(|(_, rest)| rest.split_once("save expected"))
        .map(|(body, _)| body)
        .ok_or("case.do layout changed")?;
    let mut front = front()?;
    register_io(&mut front.registry);
    front.state.directory = Some(dir.clone());
    let mut session = Session::default();
    run_source(&mut session, "case.do", source, &mut front)?;
    let lines: Vec<&str> = log.lines().collect();
    let expected_rcs: Vec<&str> = lines
        .windows(2)
        .filter(|pair| pair[0] == ". display _rc")
        .map(|pair| pair[1])
        .collect();
    let printed: Vec<&str> = front.state.output.lines().collect();
    assert_eq!(printed, expected_rcs);
    let file = std::fs::File::open(dir.join("expected.dta"))?;
    let expected = dataset_from_dta(&read_dta(&mut std::io::BufReader::new(file))?)?;
    let names: Vec<&str> = front.state.data.variable_names().collect();
    assert_eq!(names, expected.variable_names().collect::<Vec<_>>());
    for name in names {
        assert_eq!(
            front.state.data.storage_type(name)?,
            expected.storage_type(name)?,
            "storage type of {name}"
        );
        assert_eq!(
            front.state.data.column(name)?.to_data(),
            expected.column(name)?.to_data(),
            "values of {name}"
        );
    }
    Ok(())
}

#[test]
fn pkg_rowstats_corpus_case() -> TestResult {
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus/pkg_rowstats");
    let case = std::fs::read_to_string(dir.join("case.do"))?;
    let log = std::fs::read_to_string(dir.join("expected.log"))?;
    let source = case
        .split_once("end\n")
        .map(|(_, rest)| rest)
        .ok_or("case.do layout changed")?;
    let mut front = front()?;
    register_describe(&mut front.registry);
    front.state.data = opendo_data::Dataset::new();
    front.state.data.add_variable(
        "id",
        StorageType::Byte,
        Arc::new(Int8Array::from(vec![1, 2, 3])),
    )?;
    for (name, values) in [
        ("a", [Some(1.0), Some(4.0), None]),
        ("b", [Some(2.0), None, None]),
        ("c", [Some(3.0), Some(6.0), None]),
    ] {
        front.state.data.add_variable(
            name,
            StorageType::Float,
            Arc::new(Float32Array::from(values.to_vec())),
        )?;
    }
    let mut session = Session::default();
    run_source(&mut session, "case.do", source, &mut front)?;
    let want: Vec<&str> = log
        .split_once(". rowstats a b c, prefix(r)")
        .and_then(|(_, rest)| rest.split_once("end of do-file"))
        .map(|(body, _)| body)
        .ok_or("log layout changed")?
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty() && !line.starts_with('.'))
        .collect();
    let got: Vec<&str> = front
        .state
        .output
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty())
        .collect();
    assert_eq!(got, want);
    Ok(())
}

#[test]
fn syntax_errors_surface_stata_codes() -> TestResult {
    let mut front = front()?;
    let mut session = Session::default();
    let define = format!("{}\n", MARKPOS.trim_start_matches("*! markpos 1.0\n"));
    let rc = |front: &mut Front, session: &mut Session, call: &str| {
        run_source(session, "main.do", &format!("{define}{call}"), front)
            .err()
            .map(|e| e.rc)
    };
    assert_eq!(rc(&mut front, &mut session, "markpos"), Some(100));
    session.programs.clear();
    assert_eq!(
        rc(&mut front, &mut session, "markpos x, gen(a) bogus"),
        Some(198)
    );
    session.programs.clear();
    assert_eq!(rc(&mut front, &mut session, "markpos x"), Some(198));
    Ok(())
}
