use std::any::Any;
use std::collections::BTreeMap;
use std::path::PathBuf;

use opendo_data::{Dataset, FrameError, Frames};
use opendo_graphics::GraphStore;
use opendo_lang::StataError;

use crate::results::Results;

fn frame_error(error: FrameError) -> StataError {
    StataError::new(i32::from(error.return_code()), error.to_string())
}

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
    frames: Frames,
    frame_changed: BTreeMap<String, bool>,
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

    pub fn current_frame(&self) -> &str {
        self.frames.current_name()
    }

    fn sync_current_frame(&mut self) {
        if let Ok(slot) = self.frames.current_mut() {
            *slot = self.data.clone();
        }
    }

    pub fn frame_create(&mut self, name: &str) -> Result<(), StataError> {
        self.frames.create(name).map_err(frame_error)
    }

    pub fn frame_change(&mut self, name: &str) -> Result<(), StataError> {
        let outgoing = self.frames.current_name().to_string();
        if outgoing == name {
            return Ok(());
        }
        self.frames.change(name).map_err(frame_error)?;
        let incoming = std::mem::take(self.frames.get_mut(name).map_err(frame_error)?);
        let leaving = std::mem::replace(&mut self.data, incoming);
        *self.frames.get_mut(&outgoing).map_err(frame_error)? = leaving;
        let arriving = self.frame_changed.remove(name).unwrap_or(false);
        let left = std::mem::replace(&mut self.changed, arriving);
        self.frame_changed.insert(outgoing, left);
        Ok(())
    }

    pub fn frame_drop(&mut self, name: &str) -> Result<(), StataError> {
        self.frames.drop_frame(name).map_err(frame_error)?;
        self.frame_changed.remove(name);
        Ok(())
    }

    pub fn frame_rename(&mut self, old: &str, new: &str) -> Result<(), StataError> {
        self.frames.rename(old, new).map_err(frame_error)?;
        if let Some(flag) = self.frame_changed.remove(old) {
            self.frame_changed.insert(new.to_string(), flag);
        }
        Ok(())
    }

    pub fn frame_copy(
        &mut self,
        source: &str,
        target: &str,
        replace: bool,
    ) -> Result<(), StataError> {
        self.sync_current_frame();
        if replace && target != self.frames.current_name() && self.frames.contains(target) {
            self.frame_drop(target)?;
        }
        self.frames.copy(source, target).map_err(frame_error)?;
        let flag = if source == self.frames.current_name() {
            self.changed
        } else {
            self.frame_changed.get(source).copied().unwrap_or(false)
        };
        self.frame_changed.insert(target.to_string(), flag);
        Ok(())
    }

    pub fn frame_install(
        &mut self,
        name: &str,
        data: Dataset,
        replace: bool,
    ) -> Result<(), StataError> {
        if replace && name != self.frames.current_name() && self.frames.contains(name) {
            self.frame_drop(name)?;
        }
        self.frames.create(name).map_err(frame_error)?;
        *self.frames.get_mut(name).map_err(frame_error)? = data;
        self.frame_changed.insert(name.to_string(), true);
        Ok(())
    }

    pub fn frames_reset(&mut self) {
        self.frames = Frames::new();
        self.frame_changed.clear();
        self.data = Dataset::new();
        self.changed = false;
    }

    pub fn frame_listing(&mut self) -> Vec<String> {
        self.sync_current_frame();
        let current = self.frames.current_name().to_string();
        let names: Vec<String> = self.frames.names().map(str::to_string).collect();
        let width = names.iter().map(String::len).max().unwrap_or(0);
        names
            .iter()
            .filter_map(|name| {
                let data = self.frames.get(name).ok()?;
                let changed = if *name == current {
                    self.changed
                } else {
                    self.frame_changed.get(name).copied().unwrap_or(false)
                };
                let marker = if changed { "*" } else { " " };
                let label = data.label();
                let suffix = if label.is_empty() {
                    String::new()
                } else {
                    format!("; {label}")
                };
                Some(format!(
                    "{marker} {name:<width$}  {} x {}{suffix}",
                    data.n_obs(),
                    data.n_vars()
                ))
            })
            .collect()
    }

    pub fn print(&mut self, line: &str) {
        self.output.push_str(line);
        self.output.push('\n');
    }
}
