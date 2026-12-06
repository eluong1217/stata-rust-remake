use std::sync::Arc;

use arrow_array::{Float64Array, Int8Array};
use opendo_commands::{
    register_generation, register_sorting, register_structural, DataState, Registry,
};
use opendo_data::StorageType;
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
