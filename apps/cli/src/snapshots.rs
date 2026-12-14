use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;

use opendo_commands::{DataState, Results};
use opendo_data::Dataset;
use opendo_estimate::{EStore, Frontend};
use opendo_lang::Session;

pub struct Saved {
    session: Session,
    data: Dataset,
    changed: bool,
    results: Results,
    estimates: Option<EStore>,
    stored_estimates: BTreeMap<String, EStore>,
    settings: BTreeMap<String, String>,
    source: Option<String>,
    timestamp: String,
    directory: Option<PathBuf>,
}

fn estore(any: &dyn std::any::Any) -> Option<EStore> {
    any.downcast_ref::<EStore>().cloned()
}

impl Saved {
    pub fn capture(frontend: &Frontend, session: &Session) -> Saved {
        let state = &frontend.state;
        Saved {
            session: session.clone(),
            data: state.data.clone(),
            changed: state.changed,
            results: state.results.clone(),
            estimates: state.estimates.as_deref().and_then(estore),
            stored_estimates: state
                .stored_estimates
                .iter()
                .filter_map(|(name, store)| Some((name.clone(), estore(store.as_ref())?)))
                .collect(),
            settings: state.settings.clone(),
            source: state.source.clone(),
            timestamp: state.timestamp.clone(),
            directory: state.directory.clone(),
        }
    }

    pub fn apply(&self, frontend: &mut Frontend, session: &mut Session) {
        let state: &mut DataState = &mut frontend.state;
        *session = self.session.clone();
        state.data = self.data.clone();
        state.changed = self.changed;
        state.results = self.results.clone();
        state.estimates = self
            .estimates
            .clone()
            .map(|store| Box::new(store) as Box<dyn std::any::Any>);
        state.stored_estimates = self
            .stored_estimates
            .iter()
            .map(|(name, store)| {
                (
                    name.clone(),
                    Box::new(store.clone()) as Box<dyn std::any::Any>,
                )
            })
            .collect();
        state.settings = self.settings.clone();
        state.source = self.source.clone();
        state.timestamp = self.timestamp.clone();
        state.directory = self.directory.clone();
    }

    pub fn observations(&self) -> usize {
        self.data.n_obs()
    }

    pub fn variables(&self) -> usize {
        self.data.n_vars()
    }
}

pub struct Snapshots {
    cap: usize,
    named: VecDeque<(String, Saved)>,
    undo: VecDeque<Saved>,
    counter: usize,
}

impl Snapshots {
    pub fn new(cap: usize) -> Self {
        Snapshots {
            cap: cap.max(1),
            named: VecDeque::new(),
            undo: VecDeque::new(),
            counter: 0,
        }
    }

    pub fn save(&mut self, name: Option<&str>, saved: Saved) -> String {
        let name = name.map_or_else(
            || {
                self.counter += 1;
                format!("snapshot{}", self.counter)
            },
            str::to_string,
        );
        self.named.retain(|(existing, _)| *existing != name);
        self.named.push_back((name.clone(), saved));
        while self.named.len() > self.cap {
            self.named.pop_front();
        }
        name
    }

    pub fn get(&self, name: &str) -> Option<&Saved> {
        self.named
            .iter()
            .find(|(existing, _)| existing == name)
            .map(|(_, saved)| saved)
    }

    pub fn list(&self) -> impl Iterator<Item = (&str, &Saved)> {
        self.named
            .iter()
            .map(|(name, saved)| (name.as_str(), saved))
    }

    pub fn push_undo(&mut self, saved: Saved) {
        self.undo.push_back(saved);
        while self.undo.len() > self.cap {
            self.undo.pop_front();
        }
    }

    pub fn pop_undo(&mut self) -> Option<Saved> {
        self.undo.pop_back()
    }
}
