use arrow_array::{Array, LargeStringArray, StringArray};
use eframe::egui;
use opendo_data::{Dataset, NumericColumn};
use opendo_output::{default_number, format_number};

const ROW_HEIGHT: f32 = 18.0;
const COLUMN_WIDTH: f32 = 110.0;

pub fn cell_text(data: &Dataset, column: usize, row: usize, show_labels: bool) -> String {
    let Some(variable) = data.variables().get(column) else {
        return String::new();
    };
    let Ok(array) = data.column(variable.name()) else {
        return String::new();
    };
    if let Some(numbers) = NumericColumn::new(array.as_ref()) {
        if row >= numbers.len() {
            return String::new();
        }
        let value = numbers.value(row);
        if show_labels {
            if let Some(label) = value_label(data, variable.value_label(), value.as_number()) {
                return label;
            }
        }
        return format_number(variable.format(), value).unwrap_or_else(|_| default_number(value));
    }
    string_cell(array.as_ref(), row)
}

fn string_cell(array: &dyn Array, row: usize) -> String {
    if row >= array.len() || array.is_null(row) {
        return String::new();
    }
    let any = array.as_any();
    if let Some(strings) = any.downcast_ref::<StringArray>() {
        return strings.value(row).to_string();
    }
    if let Some(strings) = any.downcast_ref::<LargeStringArray>() {
        return strings.value(row).to_string();
    }
    String::new()
}

fn value_label(data: &Dataset, table: Option<&str>, number: Option<f64>) -> Option<String> {
    let number = number?;
    if number.fract() != 0.0 || number.abs() > f64::from(i32::MAX) {
        return None;
    }
    data.value_labels()
        .get(table?)?
        .get(&(number as i32))
        .cloned()
}

pub fn show(ui: &mut egui::Ui, data: &Dataset, show_labels: bool) {
    let columns = data.n_vars();
    egui::ScrollArea::both().auto_shrink(false).show_rows(
        ui,
        ROW_HEIGHT,
        data.n_obs(),
        |ui, rows| {
            for row in rows {
                ui.horizontal(|ui| {
                    for column in 0..columns {
                        let text = cell_text(data, column, row, show_labels);
                        ui.add_sized(
                            [COLUMN_WIDTH, ROW_HEIGHT],
                            egui::Label::new(egui::RichText::new(text).monospace()).truncate(),
                        );
                    }
                });
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Instant;

    use arrow_array::{ArrayRef, Float64Array, Int32Array, StringArray};
    use opendo_data::StorageType;

    use super::*;

    fn dataset() -> Dataset {
        let mut data = Dataset::new();
        let codes: ArrayRef = Arc::new(Int32Array::from(vec![Some(1), Some(2), None]));
        data.add_variable("g", StorageType::Long, codes).unwrap();
        let reals: ArrayRef = Arc::new(Float64Array::from(vec![1.5, 2.0, f64::NAN]));
        data.add_variable("x", StorageType::Double, reals).unwrap();
        let names: ArrayRef = Arc::new(StringArray::from(vec!["a", "", "c"]));
        data.add_variable("s", StorageType::Str(5), names).unwrap();
        data.set_value_label_table("sex", [(1, "male".to_string())].into_iter().collect());
        data.variable_mut("g")
            .unwrap()
            .set_value_label(Some("sex".to_string()));
        data
    }

    #[test]
    fn labels_missing_and_strings() {
        let data = dataset();
        assert_eq!(cell_text(&data, 0, 0, true), "male");
        assert_eq!(cell_text(&data, 0, 0, false).trim(), "1");
        assert_eq!(cell_text(&data, 0, 1, true).trim(), "2");
        assert_eq!(cell_text(&data, 0, 2, true).trim(), ".");
        assert_eq!(cell_text(&data, 1, 0, true).trim(), "1.5");
        assert_eq!(cell_text(&data, 2, 0, true), "a");
        assert_eq!(cell_text(&data, 2, 1, true), "");
        assert_eq!(cell_text(&data, 9, 0, true), "");
    }

    #[test]
    fn five_million_rows_window_is_fast() {
        let rows = 5_000_000;
        let column: ArrayRef =
            Arc::new(Float64Array::from_iter_values((0..rows).map(|i| i as f64)));
        let mut data = Dataset::new();
        data.add_variable("x", StorageType::Double, column).unwrap();
        let start = Instant::now();
        for row in 4_999_900..rows {
            cell_text(&data, 0, row, true);
        }
        assert!(start.elapsed().as_millis() < 500);
        assert_eq!(cell_text(&data, 0, rows - 1, true).trim(), "4999999");
    }
}
