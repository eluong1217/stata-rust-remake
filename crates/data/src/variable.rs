use std::collections::BTreeMap;

use crate::storage::StorageType;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    name: String,
    storage_type: StorageType,
    format: String,
    label: String,
    value_label: Option<String>,
    notes: Vec<String>,
    chars: BTreeMap<String, String>,
}

impl Variable {
    pub(crate) fn new(name: String, storage_type: StorageType) -> Self {
        Self {
            name,
            format: storage_type.default_format(),
            storage_type,
            label: String::new(),
            value_label: None,
            notes: Vec::new(),
            chars: BTreeMap::new(),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn storage_type(&self) -> StorageType {
        self.storage_type
    }

    pub fn format(&self) -> &str {
        &self.format
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn value_label(&self) -> Option<&str> {
        self.value_label.as_deref()
    }

    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    pub fn chars(&self) -> &BTreeMap<String, String> {
        &self.chars
    }

    pub fn is_numeric(&self) -> bool {
        self.storage_type.is_numeric()
    }

    pub fn is_string(&self) -> bool {
        self.storage_type.is_string()
    }

    pub(crate) fn set_storage_type(&mut self, storage_type: StorageType) {
        if self.format == self.storage_type.default_format() {
            self.format = storage_type.default_format();
        }
        self.storage_type = storage_type;
    }

    pub(crate) fn set_name(&mut self, name: String) {
        self.name = name;
    }

    pub fn set_format(&mut self, format: impl Into<String>) {
        self.format = format.into();
    }

    pub fn set_label(&mut self, label: impl Into<String>) {
        self.label = label.into();
    }

    pub fn set_value_label(&mut self, value_label: Option<String>) {
        self.value_label = value_label;
    }

    pub fn add_note(&mut self, note: impl Into<String>) {
        self.notes.push(note.into());
    }

    pub fn clear_notes(&mut self) {
        self.notes.clear();
    }

    pub fn set_char(&mut self, key: impl Into<String>, value: impl Into<String>) {
        let value = value.into();
        let key = key.into();
        if value.is_empty() {
            self.chars.remove(&key);
        } else {
            self.chars.insert(key, value);
        }
    }
}
