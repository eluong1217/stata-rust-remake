use eframe::egui::{self, text::LayoutJob, Align, FontId, Layout, RichText, TextFormat};

use crate::results;
use crate::shell::{HistoryEntry, VariableRow};
use crate::theme;

const RUN_BUTTON_WIDTH: f32 = 70.0;
const CHECK: &str = "OK";
const CROSS: &str = "Error";

pub fn history_job(entry: &HistoryEntry) -> LayoutJob {
    let mut job = LayoutJob::default();
    let (glyph, color) = if entry.rc == 0 {
        (CHECK, theme::OK)
    } else {
        (CROSS, theme::ERROR)
    };
    job.append(
        &format!("{glyph} "),
        0.0,
        TextFormat::simple(FontId::proportional(13.0), color),
    );
    job.append(
        &format!("{}\n", entry.time),
        0.0,
        TextFormat::simple(FontId::proportional(12.0), theme::TEXT_DIM),
    );
    job.append(
        &entry.command,
        0.0,
        TextFormat::simple(FontId::monospace(13.0), theme::TEXT),
    );
    job
}

pub fn history(
    ui: &mut egui::Ui,
    entries: &[HistoryEntry],
    selected: &mut Option<usize>,
    input: &mut String,
) -> Option<String> {
    theme::panel_title(ui, "History");
    let mut rerun = None;
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                for (index, entry) in entries.iter().enumerate() {
                    let response =
                        ui.selectable_label(*selected == Some(index), history_job(entry));
                    let response = if entry.rc == 0 {
                        response
                    } else {
                        response.on_hover_text(format!("{} r({})", entry.message, entry.rc))
                    };
                    if response.clicked() {
                        *selected = Some(index);
                        *input = entry.command.clone();
                    }
                    if response.double_clicked() {
                        rerun = Some(entry.command.clone());
                    }
                }
            });
        });
    rerun
}

pub fn status_bar(ui: &mut egui::Ui, last_error: Option<&str>) {
    match last_error {
        Some(error) => ui.label(RichText::new(error).color(theme::ERROR)),
        None => ui.label("Ready"),
    };
}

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

pub fn results_view(ui: &mut egui::Ui, text: &str) {
    theme::panel_title(ui, "Results");
    theme::inset_frame().show(ui, |ui| {
        egui::ScrollArea::both()
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(results::layout(text)).wrap_mode(egui::TextWrapMode::Extend),
                );
            });
    });
}

pub fn command(ui: &mut egui::Ui, input: &mut String) -> bool {
    theme::panel_title(ui, "Command");
    let mut submit = false;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(".")
                .monospace()
                .size(theme::RESULTS_FONT_SIZE)
                .color(theme::PROMPT),
        );
        let width = (ui.available_width() - RUN_BUTTON_WIDTH).max(50.0);
        let response = ui.add(
            egui::TextEdit::singleline(input)
                .desired_width(width)
                .font(egui::TextStyle::Monospace)
                .hint_text("Command"),
        );
        if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            submit = true;
            response.request_focus();
        }
        if ui
            .add_sized(
                [RUN_BUTTON_WIDTH - theme::PANEL_GAP, 0.0],
                egui::Button::new("Run"),
            )
            .clicked()
        {
            submit = true;
        }
    });
    submit
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(rc: i32) -> HistoryEntry {
        HistoryEntry {
            message: String::new(),
            command: "count".to_string(),
            time: "10:00:00".to_string(),
            rc,
        }
    }

    #[test]
    fn history_job_shows_status_time_and_command() {
        let ok = history_job(&entry(0));
        assert_eq!(ok.text, "OK 10:00:00\ncount");
        let failed = history_job(&entry(111));
        assert!(failed.text.starts_with(CROSS));
        assert_eq!(failed.sections[0].format.color, theme::ERROR);
        assert_eq!(ok.sections[0].format.color, theme::OK);
    }
}
