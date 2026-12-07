use arrow_array::{Array, LargeStringArray, StringArray};
use eframe::egui::{self, Align2, Color32, CornerRadius, FontId, Rect, Sense, Stroke};
use opendo_data::{Dataset, NumericColumn};
use opendo_output::{default_number, format_number};

use crate::theme;

const ROW_HEIGHT: f32 = 25.0;
const GUTTER_WIDTH: f32 = 48.0;
const COLUMN_WIDTH: f32 = 108.0;

#[derive(Default)]
enum CellKind {
    #[default]
    String,
    Label,
    Number,
    Missing,
}

#[derive(Default)]
struct Cell {
    text: String,
    kind: CellKind,
}

fn cell(data: &Dataset, column: usize, row: usize, show_labels: bool) -> Cell {
    let Some(variable) = data.variables().get(column) else {
        return Cell::default();
    };
    let Ok(array) = data.column(variable.name()) else {
        return Cell::default();
    };
    let Some(numbers) = NumericColumn::new(array.as_ref()) else {
        return Cell {
            text: string_cell(array.as_ref(), row),
            kind: CellKind::String,
        };
    };
    if row >= numbers.len() {
        return Cell::default();
    }
    let value = numbers.value(row);
    if show_labels {
        if let Some(text) = value_label(data, variable.value_label(), value.as_number()) {
            return Cell {
                text,
                kind: CellKind::Label,
            };
        }
    }
    let kind = if value.as_number().is_some() {
        CellKind::Number
    } else {
        CellKind::Missing
    };
    let text = format_number(variable.format(), value).unwrap_or_else(|_| default_number(value));
    Cell { text, kind }
}

#[cfg(test)]
pub fn cell_text(data: &Dataset, column: usize, row: usize, show_labels: bool) -> String {
    cell(data, column, row, show_labels).text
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
    egui::ScrollArea::both().auto_shrink(false).show_rows(
        ui,
        ROW_HEIGHT,
        data.n_obs().saturating_add(1),
        |ui, rows| {
            for row in rows {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if row == 0 {
                        header(ui, data);
                    } else {
                        observation(ui, data, row, show_labels);
                    }
                });
            }
        },
    );
}

fn header(ui: &mut egui::Ui, data: &Dataset) {
    gutter(ui, "");
    for variable in data.variables() {
        let rect = grid_cell(ui, COLUMN_WIDTH, theme::PANEL_HEADER);
        draw_text(
            ui,
            rect,
            variable.name(),
            FontId::proportional(13.0),
            theme::TEXT,
            Align2::LEFT_CENTER,
        );
    }
}

fn observation(ui: &mut egui::Ui, data: &Dataset, row: usize, show_labels: bool) {
    gutter(ui, &row.to_string());
    for column in 0..data.n_vars() {
        let rect = grid_cell(ui, COLUMN_WIDTH, theme::INSET);
        if ui.is_rect_visible(rect) {
            let cell = cell(data, column, row - 1, show_labels);
            let (text, color, align) = match cell.kind {
                CellKind::String => (cell.text.as_str(), theme::STRING, Align2::LEFT_CENTER),
                CellKind::Label => (cell.text.as_str(), theme::TABLE_HEADER, Align2::LEFT_CENTER),
                CellKind::Number => (cell.text.trim(), theme::TABLE_NUMBER, Align2::RIGHT_CENTER),
                CellKind::Missing => (cell.text.trim(), theme::ERROR, Align2::RIGHT_CENTER),
            };
            draw_text(ui, rect, text, FontId::monospace(13.0), color, align);
        }
    }
}

fn gutter(ui: &mut egui::Ui, text: &str) {
    let rect = grid_cell(ui, GUTTER_WIDTH, theme::PANEL_HEADER);
    draw_text(
        ui,
        rect,
        text,
        FontId::monospace(13.0),
        theme::TEXT_DIM,
        Align2::CENTER_CENTER,
    );
}

fn grid_cell(ui: &mut egui::Ui, width: f32, fill: Color32) -> Rect {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, ROW_HEIGHT), Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect_filled(rect, CornerRadius::ZERO, fill);
        let border = Stroke::new(1.0_f32, theme::BORDER);
        ui.painter()
            .line_segment([rect.right_top(), rect.right_bottom()], border);
        ui.painter()
            .line_segment([rect.left_bottom(), rect.right_bottom()], border);
    }
    rect
}

fn draw_text(ui: &egui::Ui, rect: Rect, text: &str, font: FontId, color: Color32, align: Align2) {
    if ui.is_rect_visible(rect) {
        let bounds = rect.shrink2(egui::vec2(7.0, 0.0));
        let wrap = egui::text::TextWrapping {
            max_width: bounds.width(),
            max_rows: 1,
            break_anywhere: true,
            ..Default::default()
        };
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
        job.wrap = wrap;
        let galley = ui.fonts(|fonts| fonts.layout_job(job));
        let pos = align
            .anchor_size(align.pos_in_rect(&bounds), galley.size())
            .min;
        ui.painter_at(bounds).galley(pos, galley, color);
    }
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
