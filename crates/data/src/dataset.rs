use std::collections::BTreeMap;
use std::sync::Arc;

use arrow_array::{new_null_array, Array, ArrayRef, LargeStringArray, StringArray, UInt64Array};
use arrow_select::concat::concat;
use arrow_select::take::take;

use crate::error::DataError;
use crate::name::validate_name;
use crate::storage::StorageType;
use crate::variable::Variable;

#[derive(Debug, Clone, Default)]
pub struct Dataset {
    variables: Vec<Variable>,
    columns: Vec<ArrayRef>,
    n_obs: usize,
    label: String,
    notes: Vec<String>,
    chars: BTreeMap<String, String>,
    value_labels: BTreeMap<String, BTreeMap<i32, String>>,
    sorted_by: Vec<String>,
    estimation_sample: Option<Vec<bool>>,
}

impl Dataset {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_observations(n_obs: usize) -> Self {
        Self {
            n_obs,
            ..Self::default()
        }
    }

    pub fn n_obs(&self) -> usize {
        self.n_obs
    }

    pub fn n_vars(&self) -> usize {
        self.variables.len()
    }

    pub fn variables(&self) -> &[Variable] {
        &self.variables
    }

    pub fn variable_names(&self) -> impl Iterator<Item = &str> {
        self.variables.iter().map(Variable::name)
    }

    pub fn position(&self, name: &str) -> Option<usize> {
        self.variables.iter().position(|v| v.name() == name)
    }

    pub fn has_variable(&self, name: &str) -> bool {
        self.position(name).is_some()
    }

    pub fn variable(&self, name: &str) -> Result<&Variable, DataError> {
        let index = self.require_position(name)?;
        Ok(&self.variables[index])
    }

    pub fn variable_mut(&mut self, name: &str) -> Result<&mut Variable, DataError> {
        let index = self.require_position(name)?;
        Ok(&mut self.variables[index])
    }

    pub fn column(&self, name: &str) -> Result<&ArrayRef, DataError> {
        let index = self.require_position(name)?;
        Ok(&self.columns[index])
    }

    pub fn storage_type(&self, name: &str) -> Result<StorageType, DataError> {
        self.variable(name).map(Variable::storage_type)
    }

    pub fn is_numeric(&self, name: &str) -> Result<bool, DataError> {
        self.variable(name).map(Variable::is_numeric)
    }

    pub fn is_string(&self, name: &str) -> Result<bool, DataError> {
        self.variable(name).map(Variable::is_string)
    }

    pub fn numeric_variables(&self) -> Vec<&str> {
        self.names_where(|v| v.is_numeric())
    }

    pub fn string_variables(&self) -> Vec<&str> {
        self.names_where(|v| v.is_string())
    }

    pub fn add_variable(
        &mut self,
        name: &str,
        storage_type: StorageType,
        data: ArrayRef,
    ) -> Result<(), DataError> {
        self.check_new_name(name)?;
        self.check_length(name, data.len())?;
        check_column_type(name, storage_type, &data)?;
        if self.variables.is_empty() {
            self.n_obs = data.len();
        }
        self.variables
            .push(Variable::new(name.to_string(), storage_type));
        self.columns.push(data);
        Ok(())
    }

    pub fn add_missing_variable(
        &mut self,
        name: &str,
        storage_type: StorageType,
    ) -> Result<(), DataError> {
        let data = missing_column(storage_type, self.n_obs);
        self.add_variable(name, storage_type, data)
    }

    pub fn extend_observations(&mut self, n_obs: usize) -> Result<(), DataError> {
        if n_obs < self.n_obs {
            return Err(DataError::Internal(format!(
                "cannot reduce observations from {} to {n_obs}",
                self.n_obs
            )));
        }
        let extra = n_obs - self.n_obs;
        let columns = self
            .variables
            .iter()
            .zip(&self.columns)
            .map(|(variable, column)| {
                let tail = missing_column(variable.storage_type(), extra);
                concat(&[column.as_ref(), tail.as_ref()])
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| DataError::Internal(error.to_string()))?;
        self.columns = columns;
        self.n_obs = n_obs;
        self.sorted_by.clear();
        if let Some(mask) = &mut self.estimation_sample {
            mask.resize(n_obs, false);
        }
        Ok(())
    }

    pub fn drop_variable(&mut self, name: &str) -> Result<Variable, DataError> {
        let index = self.require_position(name)?;
        self.columns.remove(index);
        self.truncate_sort_at(name);
        Ok(self.variables.remove(index))
    }

    pub fn rename_variable(&mut self, old: &str, new: &str) -> Result<(), DataError> {
        let index = self.require_position(old)?;
        if old == new {
            return Ok(());
        }
        self.check_new_name(new)?;
        self.variables[index].set_name(new.to_string());
        for key in self.sorted_by.iter_mut().filter(|key| *key == old) {
            *key = new.to_string();
        }
        Ok(())
    }

    pub fn retain_rows(&mut self, keep: &[bool]) -> Result<(), DataError> {
        if keep.len() != self.n_obs {
            return Err(DataError::Internal(format!(
                "row mask has {} entries; dataset has {} observations",
                keep.len(),
                self.n_obs
            )));
        }
        let rows: UInt64Array = keep
            .iter()
            .enumerate()
            .filter(|(_, &kept)| kept)
            .map(|(row, _)| Some(row as u64))
            .collect();
        let columns = self
            .columns
            .iter()
            .map(|column| take(column.as_ref(), &rows, None))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| DataError::Internal(error.to_string()))?;
        self.columns = columns;
        self.n_obs = rows.len();
        if let Some(mask) = &mut self.estimation_sample {
            let mut flags = keep.iter();
            mask.retain(|_| flags.next().copied().unwrap_or(false));
        }
        Ok(())
    }

    pub fn permute_rows(&mut self, order: &[usize]) -> Result<(), DataError> {
        let mut seen = vec![false; self.n_obs];
        for &row in order {
            match seen.get_mut(row) {
                Some(slot) if !*slot => *slot = true,
                _ => return Err(DataError::Internal("row order is not a permutation".into())),
            }
        }
        if order.len() != self.n_obs {
            return Err(DataError::Internal("row order is not a permutation".into()));
        }
        let rows: UInt64Array = order.iter().map(|&row| Some(row as u64)).collect();
        self.columns = self
            .columns
            .iter()
            .map(|column| take(column.as_ref(), &rows, None))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| DataError::Internal(error.to_string()))?;
        self.sorted_by.clear();
        if let Some(mask) = &mut self.estimation_sample {
            *mask = order.iter().map(|&row| mask[row]).collect();
        }
        Ok(())
    }

    pub fn estimation_sample(&self) -> Option<&[bool]> {
        self.estimation_sample.as_deref()
    }

    pub fn set_estimation_sample(&mut self, mask: Option<Vec<bool>>) {
        self.estimation_sample = mask.filter(|mask| mask.len() == self.n_obs);
    }

    pub fn replace_column(
        &mut self,
        name: &str,
        storage_type: StorageType,
        data: ArrayRef,
    ) -> Result<(), DataError> {
        let index = self.require_position(name)?;
        if data.len() != self.n_obs {
            return Err(DataError::LengthMismatch {
                name: name.to_string(),
                expected: self.n_obs,
                actual: data.len(),
            });
        }
        check_column_type(name, storage_type, &data)?;
        self.variables[index].set_storage_type(storage_type);
        self.columns[index] = data;
        self.truncate_sort_at(name);
        Ok(())
    }

    pub fn reorder_variables(&mut self, order: &[&str]) -> Result<(), DataError> {
        let mut positions = Vec::with_capacity(order.len());
        for name in order {
            positions.push(self.require_position(name)?);
        }
        let mut seen = positions.clone();
        seen.sort_unstable();
        seen.dedup();
        if seen.len() != self.variables.len() || positions.len() != seen.len() {
            return Err(DataError::Internal(
                "variable order must list every variable once".to_string(),
            ));
        }
        self.variables = positions
            .iter()
            .map(|&i| self.variables[i].clone())
            .collect();
        self.columns = positions.iter().map(|&i| self.columns[i].clone()).collect();
        Ok(())
    }

    pub fn sorted_by(&self) -> &[String] {
        &self.sorted_by
    }

    pub fn set_sorted_by(&mut self, keys: &[&str]) -> Result<(), DataError> {
        for key in keys {
            self.require_position(key)?;
        }
        self.sorted_by = keys.iter().map(|key| key.to_string()).collect();
        Ok(())
    }

    pub fn clear_sort(&mut self) {
        self.sorted_by.clear();
    }

    pub fn label(&self) -> &str {
        &self.label
    }

    pub fn set_label(&mut self, label: impl Into<String>) {
        self.label = label.into();
    }

    pub fn notes(&self) -> &[String] {
        &self.notes
    }

    pub fn add_note(&mut self, note: impl Into<String>) {
        self.notes.push(note.into());
    }

    pub fn clear_notes(&mut self) {
        self.notes.clear();
    }

    pub fn chars(&self) -> &BTreeMap<String, String> {
        &self.chars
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

    pub fn value_labels(&self) -> &BTreeMap<String, BTreeMap<i32, String>> {
        &self.value_labels
    }

    pub fn set_value_label_table(
        &mut self,
        name: impl Into<String>,
        entries: BTreeMap<i32, String>,
    ) {
        self.value_labels.insert(name.into(), entries);
    }

    pub fn remove_value_label_table(&mut self, name: &str) -> bool {
        self.value_labels.remove(name).is_some()
    }

    fn require_position(&self, name: &str) -> Result<usize, DataError> {
        self.position(name)
            .ok_or_else(|| DataError::VariableNotFound(name.to_string()))
    }

    fn check_new_name(&self, name: &str) -> Result<(), DataError> {
        validate_name(name)?;
        if self.has_variable(name) {
            return Err(DataError::DuplicateName(name.to_string()));
        }
        Ok(())
    }

    fn check_length(&self, name: &str, actual: usize) -> Result<(), DataError> {
        if self.variables.is_empty() || actual == self.n_obs {
            return Ok(());
        }
        Err(DataError::LengthMismatch {
            name: name.to_string(),
            expected: self.n_obs,
            actual,
        })
    }

    fn truncate_sort_at(&mut self, name: &str) {
        if let Some(cut) = self.sorted_by.iter().position(|key| key == name) {
            self.sorted_by.truncate(cut);
        }
    }

    fn names_where(&self, keep: impl Fn(&Variable) -> bool) -> Vec<&str> {
        self.variables
            .iter()
            .filter(|v| keep(v))
            .map(Variable::name)
            .collect()
    }
}

fn check_column_type(
    name: &str,
    storage_type: StorageType,
    data: &ArrayRef,
) -> Result<(), DataError> {
    let mismatch = || DataError::TypeMismatch {
        name: name.to_string(),
        storage_type,
    };
    if data.data_type() != &storage_type.arrow_type() {
        return Err(mismatch());
    }
    if let StorageType::Str(max_len) = storage_type {
        if !fits_fixed_width(data, usize::from(max_len)) {
            return Err(mismatch());
        }
    }
    Ok(())
}

fn fits_fixed_width(data: &ArrayRef, max_len: usize) -> bool {
    data.as_any()
        .downcast_ref::<StringArray>()
        .is_some_and(|strings| strings.iter().flatten().all(|s| s.len() <= max_len))
}

fn missing_column(storage_type: StorageType, n_obs: usize) -> ArrayRef {
    match storage_type {
        StorageType::Str(_) => Arc::new(StringArray::from(vec![""; n_obs])),
        StorageType::StrL => Arc::new(LargeStringArray::from(vec![""; n_obs])),
        numeric => new_null_array(&numeric.arrow_type(), n_obs),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arrow_array::{Float64Array, Int16Array, Int32Array, Int8Array};

    fn bytes(values: &[i8]) -> ArrayRef {
        Arc::new(Int8Array::from(values.to_vec()))
    }

    fn strings(values: &[&str]) -> ArrayRef {
        Arc::new(StringArray::from(values.to_vec()))
    }

    fn sample() -> Dataset {
        let mut ds = Dataset::new();
        ds.add_variable("id", StorageType::Byte, bytes(&[1, 2, 3]))
            .unwrap();
        ds.add_variable("name", StorageType::Str(5), strings(&["a", "bb", "ccc"]))
            .unwrap();
        ds.add_variable(
            "price",
            StorageType::Double,
            Arc::new(Float64Array::from(vec![1.5, 2.5, 3.5])),
        )
        .unwrap();
        ds
    }

    #[test]
    fn add_variable_sets_shape_and_defaults() {
        let ds = sample();
        assert_eq!(ds.n_obs(), 3);
        assert_eq!(ds.n_vars(), 3);
        assert_eq!(
            ds.variable_names().collect::<Vec<_>>(),
            ["id", "name", "price"]
        );
        let price = ds.variable("price").unwrap();
        assert_eq!(price.format(), "%10.0g");
        assert_eq!(price.label(), "");
        assert_eq!(price.value_label(), None);
        assert_eq!(ds.column("id").unwrap().len(), 3);
    }

    #[test]
    fn add_variable_rejects_duplicates_and_bad_names() {
        let mut ds = sample();
        let err = ds.add_variable("id", StorageType::Byte, bytes(&[1, 2, 3]));
        assert_eq!(err, Err(DataError::DuplicateName("id".into())));
        assert_eq!(err.unwrap_err().return_code(), 110);
        let err = ds.add_variable("1bad", StorageType::Byte, bytes(&[1, 2, 3]));
        assert_eq!(err, Err(DataError::InvalidName("1bad".into())));
        let err = ds.add_variable("_n", StorageType::Byte, bytes(&[1, 2, 3]));
        assert!(matches!(err, Err(DataError::InvalidName(_))));
    }

    #[test]
    fn add_variable_rejects_length_mismatch() {
        let mut ds = sample();
        let err = ds.add_variable("x", StorageType::Byte, bytes(&[1]));
        assert_eq!(
            err,
            Err(DataError::LengthMismatch {
                name: "x".into(),
                expected: 3,
                actual: 1
            })
        );
        assert_eq!(ds.n_vars(), 3);
    }

    #[test]
    fn add_variable_rejects_type_mismatch() {
        let mut ds = sample();
        let err = ds.add_variable("x", StorageType::Int, bytes(&[1, 2, 3]));
        assert!(matches!(err, Err(DataError::TypeMismatch { .. })));
        let err = ds.add_variable("s", StorageType::Str(2), strings(&["a", "abc", "b"]));
        assert!(matches!(err, Err(DataError::TypeMismatch { .. })));
        assert_eq!(ds.n_vars(), 3);
    }

    #[test]
    fn add_missing_variable_fills_missing() {
        let mut ds = sample();
        ds.add_missing_variable("m", StorageType::Int).unwrap();
        ds.add_missing_variable("s", StorageType::Str(3)).unwrap();
        ds.add_missing_variable("l", StorageType::StrL).unwrap();
        let m = ds.column("m").unwrap();
        assert_eq!(m.null_count(), 3);
        assert!(m.as_any().downcast_ref::<Int16Array>().is_some());
        let s = ds.column("s").unwrap();
        let s = s.as_any().downcast_ref::<StringArray>().unwrap();
        assert_eq!(s.iter().collect::<Vec<_>>(), [Some(""); 3]);
        assert_eq!(ds.storage_type("l").unwrap(), StorageType::StrL);
    }

    #[test]
    fn empty_dataset_with_observations() {
        let mut ds = Dataset::with_observations(4);
        assert_eq!(ds.n_obs(), 4);
        ds.add_missing_variable("x", StorageType::Float).unwrap();
        assert_eq!(ds.column("x").unwrap().len(), 4);
    }

    #[test]
    fn extend_observations_pads_with_missing() {
        let mut ds = sample();
        ds.extend_observations(5).unwrap();
        assert_eq!(ds.n_obs(), 5);
        let id = ds.column("id").unwrap();
        assert_eq!(id.len(), 5);
        assert_eq!(id.null_count(), 2);
        let name = ds.column("name").unwrap();
        let name = name.as_any().downcast_ref::<StringArray>().unwrap();
        assert_eq!(name.value(4), "");
        assert!(ds.extend_observations(2).is_err());
    }

    #[test]
    fn retain_rows_keeps_masked_rows() {
        let mut ds = sample();
        ds.retain_rows(&[true, false, true]).unwrap();
        assert_eq!(ds.n_obs(), 2);
        let name = ds.column("name").unwrap();
        let name = name.as_any().downcast_ref::<StringArray>().unwrap();
        assert_eq!(name.iter().collect::<Vec<_>>(), [Some("a"), Some("ccc")]);
        assert!(ds.retain_rows(&[true]).is_err());
    }

    #[test]
    fn permute_rows_reorders_every_column() {
        let mut ds = sample();
        ds.set_sorted_by(&["id"]).unwrap();
        ds.permute_rows(&[2, 0, 1]).unwrap();
        let name = ds.column("name").unwrap();
        let name = name.as_any().downcast_ref::<StringArray>().unwrap();
        assert_eq!(
            name.iter().collect::<Vec<_>>(),
            [Some("ccc"), Some("a"), Some("bb")]
        );
        assert!(ds.sorted_by().is_empty());
        assert!(ds.permute_rows(&[0, 0, 1]).is_err());
        assert!(ds.permute_rows(&[0, 1]).is_err());
        assert!(ds.permute_rows(&[0, 1, 3]).is_err());
    }

    #[test]
    fn replace_column_changes_type_and_keeps_format() {
        let mut ds = sample();
        ds.replace_column(
            "id",
            StorageType::Int,
            Arc::new(Int16Array::from(vec![1, 2, 300])),
        )
        .unwrap();
        assert_eq!(ds.storage_type("id").unwrap(), StorageType::Int);
        ds.variable_mut("id").unwrap().set_format("%5.0f");
        ds.replace_column(
            "id",
            StorageType::Long,
            Arc::new(Int32Array::from(vec![1, 2, 3])),
        )
        .unwrap();
        assert_eq!(ds.variable("id").unwrap().format(), "%5.0f");
        let wrong = ds.replace_column("id", StorageType::Int, bytes(&[1, 2, 3]));
        assert!(matches!(wrong, Err(DataError::TypeMismatch { .. })));
    }

    #[test]
    fn reorder_variables_permutes_columns() {
        let mut ds = sample();
        ds.reorder_variables(&["price", "id", "name"]).unwrap();
        assert_eq!(
            ds.variable_names().collect::<Vec<_>>(),
            ["price", "id", "name"]
        );
        assert_eq!(ds.storage_type("price").unwrap(), StorageType::Double);
        assert_eq!(ds.column("price").unwrap().len(), 3);
        assert!(ds.reorder_variables(&["id"]).is_err());
        assert!(ds.reorder_variables(&["id", "id", "name"]).is_err());
    }

    #[test]
    fn drop_variable_removes_data_and_metadata() {
        let mut ds = sample();
        let dropped = ds.drop_variable("name").unwrap();
        assert_eq!(dropped.name(), "name");
        assert_eq!(ds.variable_names().collect::<Vec<_>>(), ["id", "price"]);
        assert_eq!(ds.n_obs(), 3);
        assert!(ds.column("name").is_err());
        assert_eq!(
            ds.drop_variable("name"),
            Err(DataError::VariableNotFound("name".into()))
        );
    }

    #[test]
    fn drop_variable_truncates_sort_state() {
        let mut ds = sample();
        ds.set_sorted_by(&["id", "name", "price"]).unwrap();
        ds.drop_variable("name").unwrap();
        assert_eq!(ds.sorted_by(), ["id"]);
    }

    #[test]
    fn rename_variable_keeps_data_and_sort() {
        let mut ds = sample();
        ds.variable_mut("id").unwrap().set_label("identifier");
        ds.set_sorted_by(&["id"]).unwrap();
        ds.rename_variable("id", "key").unwrap();
        assert!(!ds.has_variable("id"));
        assert_eq!(ds.position("key"), Some(0));
        assert_eq!(ds.variable("key").unwrap().label(), "identifier");
        assert_eq!(ds.storage_type("key").unwrap(), StorageType::Byte);
        assert_eq!(ds.sorted_by(), ["key"]);
    }

    #[test]
    fn rename_variable_rejects_conflicts() {
        let mut ds = sample();
        assert_eq!(
            ds.rename_variable("id", "price"),
            Err(DataError::DuplicateName("price".into()))
        );
        assert_eq!(
            ds.rename_variable("nope", "x"),
            Err(DataError::VariableNotFound("nope".into()))
        );
        assert!(matches!(
            ds.rename_variable("id", "bad name"),
            Err(DataError::InvalidName(_))
        ));
        assert!(ds.rename_variable("id", "id").is_ok());
    }

    #[test]
    fn type_queries() {
        let ds = sample();
        assert_eq!(ds.storage_type("name").unwrap(), StorageType::Str(5));
        assert!(ds.is_numeric("id").unwrap());
        assert!(ds.is_string("name").unwrap());
        assert!(!ds.is_string("price").unwrap());
        assert_eq!(ds.numeric_variables(), ["id", "price"]);
        assert_eq!(ds.string_variables(), ["name"]);
        assert_eq!(
            ds.storage_type("missing"),
            Err(DataError::VariableNotFound("missing".into()))
        );
        assert_eq!(ds.storage_type("missing").unwrap_err().return_code(), 111);
    }

    #[test]
    fn sort_state_requires_existing_variables() {
        let mut ds = sample();
        assert!(ds.set_sorted_by(&["id", "nope"]).is_err());
        assert!(ds.sorted_by().is_empty());
        ds.set_sorted_by(&["price"]).unwrap();
        ds.clear_sort();
        assert!(ds.sorted_by().is_empty());
    }

    #[test]
    fn variable_metadata() {
        let mut ds = sample();
        let var = ds.variable_mut("price").unwrap();
        var.set_format("%9.2f");
        var.set_label("Price in USD");
        var.set_value_label(Some("pricelbl".into()));
        var.add_note("checked");
        var.set_char("source", "survey");
        let var = ds.variable("price").unwrap();
        assert_eq!(var.format(), "%9.2f");
        assert_eq!(var.label(), "Price in USD");
        assert_eq!(var.value_label(), Some("pricelbl"));
        assert_eq!(var.notes(), ["checked"]);
        assert_eq!(
            var.chars().get("source").map(String::as_str),
            Some("survey")
        );
        ds.variable_mut("price").unwrap().set_char("source", "");
        assert!(ds.variable("price").unwrap().chars().is_empty());
    }

    #[test]
    fn dataset_metadata() {
        let mut ds = sample();
        ds.set_label("Test data");
        ds.add_note("first");
        ds.set_char("origin", "unit test");
        assert_eq!(ds.label(), "Test data");
        assert_eq!(ds.notes(), ["first"]);
        assert_eq!(ds.chars().len(), 1);
        ds.clear_notes();
        assert!(ds.notes().is_empty());
    }
}
