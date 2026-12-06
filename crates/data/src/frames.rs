use std::collections::BTreeMap;

use thiserror::Error;

use crate::dataset::Dataset;
use crate::error::DataError;
use crate::name::validate_name;

pub const DEFAULT_FRAME: &str = "default";

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum FrameError {
    #[error("frame {0} not found")]
    NotFound(String),
    #[error("frame {0} already defined")]
    AlreadyDefined(String),
    #[error("cannot drop the current frame {0}")]
    CannotDropCurrent(String),
    #[error("data already preserved")]
    AlreadyPreserved,
    #[error("data not preserved")]
    NotPreserved,
    #[error(transparent)]
    Name(#[from] DataError),
}

impl FrameError {
    pub fn return_code(&self) -> u16 {
        match self {
            FrameError::NotFound(_) => 111,
            FrameError::AlreadyDefined(_) => 110,
            FrameError::CannotDropCurrent(_) => 198,
            FrameError::AlreadyPreserved => 621,
            FrameError::NotPreserved => 622,
            FrameError::Name(error) => error.return_code(),
        }
    }
}

#[derive(Debug, Clone)]
struct Preserved {
    frame: String,
    dataset: Dataset,
}

#[derive(Debug, Clone)]
pub struct Frames {
    frames: BTreeMap<String, Dataset>,
    current: String,
    preserved: Option<Preserved>,
}

impl Default for Frames {
    fn default() -> Self {
        let mut frames = BTreeMap::new();
        frames.insert(DEFAULT_FRAME.to_string(), Dataset::new());
        Self {
            frames,
            current: DEFAULT_FRAME.to_string(),
            preserved: None,
        }
    }
}

impl Frames {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn current_name(&self) -> &str {
        &self.current
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.frames.keys().map(String::as_str)
    }

    pub fn contains(&self, name: &str) -> bool {
        self.frames.contains_key(name)
    }

    pub fn current(&self) -> Result<&Dataset, FrameError> {
        self.get(&self.current)
    }

    pub fn current_mut(&mut self) -> Result<&mut Dataset, FrameError> {
        let name = self.current.clone();
        self.get_mut(&name)
    }

    pub fn get(&self, name: &str) -> Result<&Dataset, FrameError> {
        self.frames
            .get(name)
            .ok_or_else(|| FrameError::NotFound(name.to_string()))
    }

    pub fn get_mut(&mut self, name: &str) -> Result<&mut Dataset, FrameError> {
        self.frames
            .get_mut(name)
            .ok_or_else(|| FrameError::NotFound(name.to_string()))
    }

    pub fn create(&mut self, name: &str) -> Result<(), FrameError> {
        validate_name(name)?;
        if self.contains(name) {
            return Err(FrameError::AlreadyDefined(name.to_string()));
        }
        self.frames.insert(name.to_string(), Dataset::new());
        Ok(())
    }

    pub fn change(&mut self, name: &str) -> Result<(), FrameError> {
        if !self.contains(name) {
            return Err(FrameError::NotFound(name.to_string()));
        }
        self.current = name.to_string();
        Ok(())
    }

    pub fn drop_frame(&mut self, name: &str) -> Result<Dataset, FrameError> {
        if name == self.current {
            return Err(FrameError::CannotDropCurrent(name.to_string()));
        }
        self.frames
            .remove(name)
            .ok_or_else(|| FrameError::NotFound(name.to_string()))
    }

    pub fn rename(&mut self, old: &str, new: &str) -> Result<(), FrameError> {
        if !self.contains(old) {
            return Err(FrameError::NotFound(old.to_string()));
        }
        if old == new {
            return Ok(());
        }
        validate_name(new)?;
        if self.contains(new) {
            return Err(FrameError::AlreadyDefined(new.to_string()));
        }
        if let Some(dataset) = self.frames.remove(old) {
            self.frames.insert(new.to_string(), dataset);
        }
        if self.current == old {
            self.current = new.to_string();
        }
        if let Some(preserved) = self.preserved.as_mut().filter(|p| p.frame == old) {
            preserved.frame = new.to_string();
        }
        Ok(())
    }

    pub fn copy(&mut self, source: &str, target: &str) -> Result<(), FrameError> {
        let dataset = self.get(source)?.clone();
        validate_name(target)?;
        if self.contains(target) {
            return Err(FrameError::AlreadyDefined(target.to_string()));
        }
        self.frames.insert(target.to_string(), dataset);
        Ok(())
    }

    pub fn is_preserved(&self) -> bool {
        self.preserved.is_some()
    }

    pub fn preserve(&mut self) -> Result<(), FrameError> {
        if self.preserved.is_some() {
            return Err(FrameError::AlreadyPreserved);
        }
        let dataset = self.current()?.clone();
        self.preserved = Some(Preserved {
            frame: self.current.clone(),
            dataset,
        });
        Ok(())
    }

    pub fn restore(&mut self) -> Result<(), FrameError> {
        let preserved = self.preserved.take().ok_or(FrameError::NotPreserved)?;
        self.frames.insert(preserved.frame, preserved.dataset);
        Ok(())
    }

    pub fn discard_preserved(&mut self) {
        self.preserved = None;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use arrow_array::{Array, ArrayRef, Int32Array};

    use super::*;
    use crate::storage::StorageType;

    fn column(values: Vec<i32>) -> ArrayRef {
        Arc::new(Int32Array::from(values))
    }

    fn with_x(frames: &mut Frames, values: Vec<i32>) {
        frames
            .current_mut()
            .unwrap()
            .add_variable("x", StorageType::Long, column(values))
            .unwrap();
    }

    #[test]
    fn starts_with_default_frame() {
        let frames = Frames::new();
        assert_eq!(frames.current_name(), DEFAULT_FRAME);
        assert_eq!(frames.names().collect::<Vec<_>>(), [DEFAULT_FRAME]);
    }

    #[test]
    fn create_change_rename_drop() {
        let mut frames = Frames::new();
        frames.create("other").unwrap();
        frames.change("other").unwrap();
        with_x(&mut frames, vec![1, 2]);
        assert_eq!(frames.current().unwrap().n_obs(), 2);
        assert_eq!(frames.get(DEFAULT_FRAME).unwrap().n_vars(), 0);
        frames.rename("other", "renamed").unwrap();
        assert_eq!(frames.current_name(), "renamed");
        assert_eq!(
            frames.drop_frame("renamed").unwrap_err(),
            FrameError::CannotDropCurrent("renamed".into())
        );
        frames.change(DEFAULT_FRAME).unwrap();
        assert_eq!(frames.drop_frame("renamed").unwrap().n_vars(), 1);
        assert!(!frames.contains("renamed"));
    }

    #[test]
    fn frame_errors_carry_return_codes() {
        let mut frames = Frames::new();
        assert_eq!(frames.change("nope").unwrap_err().return_code(), 111);
        assert_eq!(frames.create(DEFAULT_FRAME).unwrap_err().return_code(), 110);
        assert_eq!(frames.create("bad name").unwrap_err().return_code(), 198);
        assert_eq!(frames.restore().unwrap_err(), FrameError::NotPreserved);
    }

    #[test]
    fn copy_shares_buffers() {
        let mut frames = Frames::new();
        with_x(&mut frames, vec![1, 2, 3]);
        frames.copy(DEFAULT_FRAME, "dup").unwrap();
        let original = frames.get(DEFAULT_FRAME).unwrap().column("x").unwrap();
        let copy = frames.get("dup").unwrap().column("x").unwrap();
        assert!(Arc::ptr_eq(original, copy));
    }

    #[test]
    fn restore_is_exact() {
        let mut frames = Frames::new();
        with_x(&mut frames, vec![1, 2, 3]);
        {
            let ds = frames.current_mut().unwrap();
            ds.variable_mut("x").unwrap().set_label("kept");
            ds.set_label("dataset label");
            ds.set_sorted_by(&["x"]).unwrap();
        }
        let before = frames.current().unwrap().column("x").unwrap().clone();
        frames.preserve().unwrap();
        assert_eq!(frames.preserve(), Err(FrameError::AlreadyPreserved));
        {
            let ds = frames.current_mut().unwrap();
            ds.drop_variable("x").unwrap();
            ds.set_label("changed");
            ds.add_variable("y", StorageType::Long, column(vec![9, 9, 9]))
                .unwrap();
        }
        frames.restore().unwrap();
        let ds = frames.current().unwrap();
        assert!(!frames.is_preserved());
        assert_eq!(ds.n_vars(), 1);
        assert_eq!(ds.label(), "dataset label");
        assert_eq!(ds.variable("x").unwrap().label(), "kept");
        assert_eq!(ds.sorted_by(), ["x"]);
        assert!(Arc::ptr_eq(ds.column("x").unwrap(), &before));
        assert_eq!(frames.restore(), Err(FrameError::NotPreserved));
    }

    #[test]
    fn preserve_large_dataset_is_near_instant() {
        let rows: i32 = 10_000_000;
        let mut frames = Frames::new();
        with_x(&mut frames, (0..rows).collect());
        let start = Instant::now();
        frames.preserve().unwrap();
        let preserve_time = start.elapsed();
        frames.current_mut().unwrap().drop_variable("x").unwrap();
        let start = Instant::now();
        frames.restore().unwrap();
        let restore_time = start.elapsed();
        assert!(preserve_time < Duration::from_millis(50));
        assert!(restore_time < Duration::from_millis(50));
        let restored = frames.current().unwrap().column("x").unwrap();
        assert_eq!(restored.len(), rows as usize);
        let values = restored.as_any().downcast_ref::<Int32Array>().unwrap();
        assert_eq!(values.value(rows as usize - 1), rows - 1);
    }
}
