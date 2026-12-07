use std::path::Path;

use eframe::egui::{self, RichText};
use egui_phosphor::regular as icons;

use crate::{
    editor::{file_name, workspace_files, Editor},
    shell::Shell,
    theme,
};

use super::DoFileWindow;

pub(super) fn show(
    ui: &mut egui::Ui,
    editor: &mut Editor,
    shell: &mut Shell,
    window: &mut DoFileWindow,
) {
    let width = ui.available_width();
    if window.files_open {
        side_panel(egui::panel::Side::Left, "dofile_files", width).show_inside(ui, |ui| {
            files(ui, editor, shell);
        });
    }
    if window.outline_open {
        side_panel(egui::panel::Side::Right, "dofile_outline", width).show_inside(ui, |ui| {
            outline(ui, editor);
        });
    }
    egui::CentralPanel::default()
        .frame(card().fill(theme::INSET))
        .show_inside(ui, |ui| {
            tabs(ui, editor, window);
            window.search.show(ui, editor);
            editor.show_code(ui, shell);
        });
}

fn side_panel(side: egui::panel::Side, id: &'static str, width: f32) -> egui::SidePanel {
    let max_width = (width / 3.0).max(120.0);
    egui::SidePanel::new(side, id)
        .default_width(
            (width * 0.22)
                .clamp(120.0, theme::HISTORY_WIDTH)
                .min(max_width),
        )
        .width_range(120.0..=max_width)
        .show_separator_line(false)
        .frame(card())
}

fn card() -> egui::Frame {
    theme::panel_frame().inner_margin(egui::Margin::ZERO)
}

fn files(ui: &mut egui::Ui, editor: &mut Editor, shell: &mut Shell) {
    theme::panel_title(ui, "Files");
    let directory = match shell.working_directory() {
        Ok(directory) => directory,
        Err(error) => {
            ui.colored_label(theme::ERROR, error.to_string());
            return;
        }
    };
    egui::ScrollArea::vertical().show(ui, |ui| {
        egui::CollapsingHeader::new("Workspace")
            .default_open(true)
            .show(ui, |ui| folder(ui, &directory, editor, shell));
    });
}

fn folder(ui: &mut egui::Ui, directory: &Path, editor: &mut Editor, shell: &mut Shell) {
    let id = ui.make_persistent_id(directory);
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true)
        .show_header(ui, |ui| {
            let label = format!("{}  {}", icons::FOLDER_OPEN, directory.display());
            ui.add(egui::Label::new(&label).truncate())
                .on_hover_text(label);
        })
        .body(|ui| match workspace_files(directory) {
            Ok(paths) if paths.is_empty() => {
                ui.label(RichText::new("No .do files").color(theme::TEXT_DIM));
            }
            Ok(paths) => {
                for path in paths {
                    let active = editor.active_path() == Some(path.as_path());
                    if file_row(ui, &path, active).clicked() {
                        editor.open(&path, shell);
                    }
                }
            }
            Err(error) => {
                ui.colored_label(theme::ERROR, error.to_string());
            }
        });
}

fn file_row(ui: &mut egui::Ui, path: &Path, selected: bool) -> egui::Response {
    let name = format!("{}  {}", icons::FILE, file_name(path));
    let response = row(ui, &name, selected).on_hover_text(path.display().to_string());
    if selected {
        let accent =
            egui::Rect::from_min_size(response.rect.min, egui::vec2(3.0, response.rect.height()));
        ui.painter().rect_filled(accent, 0.0, theme::ACCENT);
    }
    response
}

fn outline(ui: &mut egui::Ui, editor: &mut Editor) {
    theme::panel_title(ui, "Outline");
    let target = egui::ScrollArea::vertical()
        .show(ui, |ui| {
            let mut target = None;
            for (label, character) in editor.active().outline() {
                if row(ui, &format!("{}  {label}", icons::CARET_RIGHT), false)
                    .on_hover_text(label)
                    .clicked()
                {
                    target = Some(character);
                }
            }
            target
        })
        .inner;
    if let Some(character) = target {
        editor.active_mut().jump_to(character);
    }
}

fn row(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let size = egui::vec2(ui.available_width(), 24.0);
    let layout = egui::Layout::left_to_right(egui::Align::Center).with_main_align(egui::Align::Min);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.add(
            egui::Button::new(label)
                .min_size(size)
                .truncate()
                .frame(selected)
                .selected(selected),
        )
    })
    .inner
}

fn tabs(ui: &mut egui::Ui, editor: &mut Editor, window: &mut DoFileWindow) {
    let (selected, close) = egui::Frame::new()
        .fill(theme::BACKGROUND)
        .inner_margin(egui::Margin::symmetric(4, 3))
        .show(ui, |ui| {
            egui::ScrollArea::horizontal()
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let mut clicked = None;
                        let mut close = None;
                        for (index, tab) in editor.tabs().iter().enumerate() {
                            let dirty = if tab.is_dirty() { "  ●" } else { "" };
                            let label = format!("{}  {}{dirty}", icons::FILE, tab.file_name());
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                let tab = ui.add(
                                    egui::Button::new(label)
                                        .selected(index == editor.active_index()),
                                );
                                let button = ui.small_button(icons::X).on_hover_text("Close tab");
                                if tab.clicked() {
                                    clicked = Some(index);
                                }
                                if button.clicked()
                                    || tab.middle_clicked()
                                    || button.middle_clicked()
                                {
                                    close = Some(index);
                                }
                            });
                        }
                        (clicked, close)
                    })
                    .inner
                })
                .inner
        })
        .inner;
    if let Some(index) = close {
        window.request_close(editor, index);
    } else if let Some(index) = selected {
        editor.switch_to(index);
    }
}
