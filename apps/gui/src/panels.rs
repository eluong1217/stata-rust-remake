use eframe::egui::{self, RichText};

use crate::{shell::VariableRow, theme};

pub fn variables(ui: &mut egui::Ui, rows: &[VariableRow], selected: &mut Option<String>) {
    theme::panel_title(ui, "Variables");
    egui::ScrollArea::both()
        .id_salt("variables")
        .max_height(ui.available_height() * theme::VARIABLES_HEIGHT_FRACTION)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            egui::Grid::new("variables_grid")
                .striped(true)
                .num_columns(4)
                .show(ui, |ui| {
                    for title in ["Name", "Label", "Type", "Format"] {
                        ui.label(RichText::new(title).color(theme::TEXT_DIM));
                    }
                    ui.end_row();
                    for row in rows {
                        let is_selected = selected.as_deref() == Some(row.name.as_str());
                        let mut clicked = false;
                        for text in [&row.name, &row.label, &row.storage_type, &row.format] {
                            clicked |= ui.selectable_label(is_selected, text).clicked();
                        }
                        ui.end_row();
                        if clicked {
                            *selected = Some(row.name.clone());
                        }
                    }
                });
        });
}

pub fn properties(ui: &mut egui::Ui, rows: &[VariableRow], selected: &Option<String>) {
    theme::panel_title(ui, "Properties");
    let row = selected
        .as_deref()
        .and_then(|name| rows.iter().find(|r| r.name == name));
    property_fields(ui, row);
}

pub fn property_fields(ui: &mut egui::Ui, row: Option<&VariableRow>) {
    egui::Grid::new("properties_grid")
        .num_columns(2)
        .show(ui, |ui| {
            let fields = [
                ("Name", row.map(|r| r.name.as_str())),
                ("Label", row.map(|r| r.label.as_str())),
                ("Type", row.map(|r| r.storage_type.as_str())),
                ("Format", row.map(|r| r.format.as_str())),
            ];
            for (title, value) in fields {
                ui.label(title);
                let mut text = value.unwrap_or("").to_string();
                ui.add(
                    egui::TextEdit::singleline(&mut text)
                        .desired_width(f32::INFINITY)
                        .interactive(false),
                );
                ui.end_row();
            }
        });
}
