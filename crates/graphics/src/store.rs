use std::collections::BTreeMap;

use crate::spec::GraphSpec;

pub const DEFAULT_NAME: &str = "Graph";

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum StoreError {
    #[error("graph {0} already exists")]
    NameExists(String),
}

#[derive(Debug, Default)]
pub struct GraphStore {
    current: Option<String>,
    graphs: BTreeMap<String, GraphSpec>,
}

impl GraphStore {
    pub fn new() -> GraphStore {
        GraphStore::default()
    }

    pub fn insert(
        &mut self,
        name: Option<&str>,
        replace: bool,
        spec: GraphSpec,
    ) -> Result<(), StoreError> {
        let key = match name {
            Some(name) => {
                if self.graphs.contains_key(name) && !replace {
                    return Err(StoreError::NameExists(name.to_string()));
                }
                name
            }
            None => DEFAULT_NAME,
        };
        self.graphs.insert(key.to_string(), spec);
        self.current = Some(key.to_string());
        Ok(())
    }

    pub fn current(&self) -> Option<&GraphSpec> {
        self.current.as_ref().and_then(|name| self.graphs.get(name))
    }

    pub fn current_name(&self) -> Option<&str> {
        self.current.as_deref()
    }

    pub fn get(&self, name: &str) -> Option<&GraphSpec> {
        self.graphs.get(name)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.graphs.keys().map(String::as_str)
    }

    pub fn remove(&mut self, name: &str) -> bool {
        if self.current.as_deref() == Some(name) {
            self.current = None;
        }
        self.graphs.remove(name).is_some()
    }

    pub fn clear(&mut self) {
        self.current = None;
        self.graphs.clear();
    }
}
