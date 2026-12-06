use opendo_commands::{Registry, StataCommand};
use opendo_lang::{run_source, Command, Context, Host, MacroStore, Session, StataError};

struct Sample {
    name: &'static str,
    min_abbrev: usize,
}

impl StataCommand<Vec<String>> for Sample {
    fn name(&self) -> &'static str {
        self.name
    }
    fn min_abbrev(&self) -> usize {
        self.min_abbrev
    }
    fn syntax(&self) -> &'static str {
        "[varlist] [if] [in]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut Vec<String>,
        _context: Context,
    ) -> Result<(), StataError> {
        state.push(format!("{} {}", self.name, command.arguments));
        Ok(())
    }
}

fn registry() -> Registry<Vec<String>> {
    let mut registry = Registry::new();
    registry.register(Box::new(Sample {
        name: "generate",
        min_abbrev: 1,
    }));
    registry.register(Box::new(Sample {
        name: "summarize",
        min_abbrev: 2,
    }));
    registry
}

struct Front {
    registry: Registry<Vec<String>>,
    seen: Vec<String>,
}

impl Host for Front {
    fn execute(
        &mut self,
        command: &str,
        _macros: &mut MacroStore,
        context: Context,
    ) -> Result<(), StataError> {
        self.registry.execute(command, &mut self.seen, context)
    }
    fn condition(&mut self, _expression: &str, _context: Context) -> Result<bool, StataError> {
        Ok(true)
    }
    fn expand_varlist(&mut self, varlist: &str) -> Result<Vec<String>, StataError> {
        Ok(varlist.split_whitespace().map(str::to_string).collect())
    }
}

fn front() -> Front {
    Front {
        registry: registry(),
        seen: Vec::new(),
    }
}

#[test]
fn abbreviations_resolve() {
    let registry = registry();
    let name = |word: &str| registry.resolve(word).map(|c| c.name());
    assert_eq!(name("g"), Some("generate"));
    assert_eq!(name("gen"), Some("generate"));
    assert_eq!(name("generate"), Some("generate"));
    assert_eq!(name("su"), Some("summarize"));
    assert_eq!(name("summ"), Some("summarize"));
    assert_eq!(name("s"), None);
    assert_eq!(name("generated"), None);
    assert_eq!(name("sumx"), None);
}

#[test]
fn dispatch_runs_handler_with_parsed_command() {
    let registry = registry();
    let mut seen = Vec::new();
    let first = registry.execute("su price if foreign", &mut seen, Context::default());
    let second = registry.execute("by rep78: gen x = 1", &mut seen, Context::default());
    assert_eq!((first, second), (Ok(()), Ok(())));
    assert_eq!(seen, ["summarize price", "generate x"]);
}

#[test]
fn unknown_command_fails_at_file_line_with_r199() {
    let mut front = front();
    let source = "gen x = 1\nsumm x\nfrobnicate x\ngen y = 2\n";
    let error = run_source(&mut Session::default(), "main.do", source, &mut front)
        .err()
        .map(|e| (e.file, e.line, e.rc, e.message));
    assert_eq!(
        error,
        Some((
            "main.do".to_string(),
            3,
            199,
            "command frobnicate not implemented".to_string()
        ))
    );
    assert_eq!(front.seen, ["generate x", "summarize x"]);
}

#[test]
fn captured_unknown_command_sets_rc() {
    let mut front = front();
    let mut session = Session::default();
    let result = run_source(&mut session, "main.do", "capture nosuch\n", &mut front);
    assert_eq!(result, Ok(()));
    assert_eq!(session.rc, 199);
}
