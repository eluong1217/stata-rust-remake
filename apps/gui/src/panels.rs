use eframe::egui;

use crate::shell::VariableRow;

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
                let mut text = value.unwrap_or("").to_string();
                property_field(ui, title, &mut text, false);
            }
        });
}

pub fn property_field(
    ui: &mut egui::Ui,
    title: &str,
    text: &mut String,
    editable: bool,
) -> egui::Response {
    ui.label(title);
    let response = ui.add(
        egui::TextEdit::singleline(text)
            .desired_width(f32::INFINITY)
            .interactive(editable),
    );
    ui.end_row();
    response
}
