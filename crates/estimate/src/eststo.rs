use opendo_commands::{DataState, Registry, StataCommand};
use opendo_lang::{Command, Context, StataError};

use crate::post::current;
use crate::EStore;

pub(crate) const OWNED_KEY: &str = "_eststo";
pub(crate) const TITLE_KEY: &str = "_eststo_title";

pub fn register_eststo(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Eststo));
}

fn owned(state: &DataState, name: &str) -> bool {
    state
        .stored_estimates
        .get(name)
        .and_then(|boxed| boxed.downcast_ref::<EStore>())
        .is_some_and(|store| store.macros.contains_key(OWNED_KEY))
}

fn next_name(state: &DataState) -> String {
    let highest = state
        .stored_estimates
        .keys()
        .filter(|name| owned(state, name))
        .filter_map(|name| name.strip_prefix("est")?.parse::<usize>().ok())
        .max()
        .unwrap_or(0);
    format!("est{}", highest + 1)
}

fn title(options: &str) -> Result<Option<String>, StataError> {
    let options = options.trim();
    if options.is_empty() {
        return Ok(None);
    }
    options
        .strip_prefix("title(")
        .and_then(|rest| rest.strip_suffix(')'))
        .map(|text| Some(text.trim().trim_matches('"').to_string()))
        .ok_or_else(|| StataError::new(198, format!("option {options} not allowed")))
}

struct Eststo;

impl StataCommand<DataState> for Eststo {
    fn name(&self) -> &'static str {
        "eststo"
    }
    fn min_abbrev(&self) -> usize {
        6
    }
    fn syntax(&self) -> &'static str {
        "[name] [, title(string)] [: command] | clear"
    }
    fn takes_colon_prefix(&self) -> bool {
        true
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        context: Context,
    ) -> Result<(), StataError> {
        let (names, options) = command.raw.split_once(',').unwrap_or((&command.raw, ""));
        let words: Vec<&str> = names.split_whitespace().collect();
        if words == ["clear"] {
            let doomed: Vec<String> = state
                .stored_estimates
                .keys()
                .filter(|name| owned(state, name))
                .cloned()
                .collect();
            for name in doomed {
                state.stored_estimates.remove(&name);
            }
            return Ok(());
        }
        let title = title(options)?;
        let name = match words.as_slice() {
            [] => next_name(state),
            [name] => (*name).to_string(),
            _ => return Err(StataError::new(198, "invalid syntax")),
        };
        let mut store = current(state)?.clone();
        store.macros.insert(OWNED_KEY.to_string(), "1".to_string());
        if let Some(title) = title {
            store.macros.insert(TITLE_KEY.to_string(), title);
        }
        state.stored_estimates.insert(name.clone(), Box::new(store));
        if !context.quiet {
            state.print(&format!("({name} stored)"));
        }
        Ok(())
    }
}
