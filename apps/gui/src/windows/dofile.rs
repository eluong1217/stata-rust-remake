use eframe::egui::{self, RichText};
use egui_phosphor::regular as icons;

use crate::{editor::Editor, shell::Shell, theme};

pub fn title(editor: &Editor) -> String {
    format!("Do-file Editor - OpenStata - {}", editor.file_name())
}

pub fn show(ui: &mut egui::Ui, editor: &mut Editor, shell: &mut Shell) {
    theme::bar_frame().show(ui, |ui| menu(ui, editor, shell));
    theme::toolbar_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        toolbar(ui, editor, shell);
    });

    egui::TopBottomPanel::bottom("dofile_status")
        .frame(theme::bar_frame())
        .show_inside(ui, |ui| {
            ui.horizontal(|ui| {
                if !editor.status.is_empty() {
                    ui.label(&editor.status);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label("UTF-8  ·  Stata (do-file)");
                });
            });
        });

    theme::panel_frame().show(ui, |ui| {
        theme::panel_title(ui, &format!("{}  {}", icons::FILE_TEXT, editor.file_name()));
        theme::inset_frame().show(ui, |ui| {
            egui::ScrollArea::both()
                .auto_shrink(false)
                .show(ui, |ui| editor.show_code(ui, shell));
        });
    });
}

fn menu(ui: &mut egui::Ui, editor: &mut Editor, shell: &mut Shell) {
    egui::menu::bar(ui, |ui| {
        ui.menu_button("File", |ui| {
            if ui.button("New").clicked() {
                editor.new_file();
                ui.close_menu();
            }
            if ui.button("Open…").clicked() {
                editor.pick(shell);
                ui.close_menu();
            }
            if ui.button("Save").clicked() {
                editor.save(shell);
                ui.close_menu();
            }
            if ui.button("Save As…").clicked() {
                editor.save_as(shell);
                ui.close_menu();
            }
        });
        ui.menu_button("Run", |ui| {
            if ui.button("Run All").clicked() {
                editor.run_file(shell);
                ui.close_menu();
            }
            if ui.button("Run Selection").clicked() {
                editor.run_selection(shell);
                ui.close_menu();
            }
        });
    });
}

fn toolbar(ui: &mut egui::Ui, editor: &mut Editor, shell: &mut Shell) {
    ui.horizontal_wrapped(|ui| {
        if ui
            .add(egui::Button::new(format!("{}  Run All", icons::PLAY)).fill(theme::ACCENT_SOFT))
            .clicked()
        {
            editor.run_file(shell);
        }
        if ui
            .button(format!("{}  Run Selection", icons::PLAY))
            .clicked()
        {
            editor.run_selection(shell);
        }
        ui.separator();
        if ui.button(format!("{}  Save", icons::FLOPPY_DISK)).clicked() {
            editor.save(shell);
        }
        if ui.button(format!("{}  Open", icons::FOLDER_OPEN)).clicked() {
            editor.pick(shell);
        }
        if ui.button(format!("{}  New", icons::FILE)).clicked() {
            editor.new_file();
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(
                egui::Label::new(RichText::new(connection(shell)).color(theme::TEXT_DIM))
                    .truncate(),
            );
        });
    });
}

fn connection(shell: &Shell) -> String {
    format!(
        "Connected to OpenStata [{}]",
        shell.dataset_name().unwrap_or("untitled")
    )
}
