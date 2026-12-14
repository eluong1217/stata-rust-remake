use std::any::Any;
use std::collections::BTreeMap;
use std::path::PathBuf;

use opendo_data::Dataset;
use opendo_graphics::GraphStore;
use opendo_lang::StataError;

use crate::results::Results;

#[derive(Debug)]
struct Snapshot {
    data: Dataset,
    changed: bool,
}

#[derive(Debug, Default)]
pub struct DataState {
    pub data: Dataset,
    pub output: String,
    pub changed: bool,
    pub directory: Option<PathBuf>,
    pub source: Option<String>,
    pub timestamp: String,
    pub results: Results,
    pub graphs: GraphStore,
    pub estimates: Option<Box<dyn Any>>,
    pub stored_estimates: BTreeMap<String, Box<dyn Any>>,
    pub settings: BTreeMap<String, String>,
    pub new_locals: Vec<(String, String)>,
    preserved: Vec<Option<Snapshot>>,
}

impl DataState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn enter_level(&mut self) {
        self.preserved.push(None);
    }

    pub fn leave_level(&mut self) {
        if let Some(Some(snapshot)) = self.preserved.pop() {
            self.apply(snapshot);
        }
    }

    pub fn preserve(&mut self) -> Result<(), StataError> {
        if self.preserved.is_empty() {
            self.preserved.push(None);
        }
        if self.preserved.last().is_some_and(Option::is_some) {
            return Err(StataError::new(621, "data already preserved"));
        }
        let snapshot = self.snapshot();
        self.set_preserved(Some(snapshot));
        Ok(())
    }

    pub fn restore(&mut self, keep_snapshot: bool, discard: bool) -> Result<(), StataError> {
        let slot = self.preserved.last_mut().and_then(Option::take);
        let snapshot = slot.ok_or_else(|| StataError::new(622, "data not preserved"))?;
        if discard {
            return Ok(());
        }
        if keep_snapshot {
            let copy = Snapshot {
                data: snapshot.data.clone(),
                changed: snapshot.changed,
            };
            self.set_preserved(Some(copy));
        }
        self.apply(snapshot);
        Ok(())
    }

    fn set_preserved(&mut self, snapshot: Option<Snapshot>) {
        if let Some(slot) = self.preserved.last_mut() {
            *slot = snapshot;
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            data: self.data.clone(),
            changed: self.changed,
        }
    }

    fn apply(&mut self, snapshot: Snapshot) {
        self.data = snapshot.data;
        self.changed = snapshot.changed;
    }

    pub fn print(&mut self, line: &str) {
        self.output.push_str(line);
        self.output.push('\n');
    }
}
