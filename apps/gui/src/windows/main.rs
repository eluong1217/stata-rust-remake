use eframe::egui;
use egui_phosphor::regular as icons;

use crate::{
    panels, portable,
    shell::{window_title, Shell},
    theme,
};

use super::Editors;

struct Visible {
    history: bool,
    variables: bool,
    command: bool,
}

pub struct MainWindow {
    pub(super) input: String,
    search: String,
    visible: Visible,
    selected_history: Option<usize>,
    selected_variable: Option<String>,
    show_about: bool,
    show_settings: bool,
    title: String,
}

impl Default for MainWindow {
    fn default() -> Self {
        Self {
            input: String::new(),
            search: String::new(),
            visible: Visible {
                history: true,
                variables: true,
                command: true,
            },
            selected_history: None,
            selected_variable: None,
            show_about: false,
            show_settings: false,
            title: String::new(),
        }
    }
}

const DATA_TEMPLATES: [&str; 4] = ["describe", "summarize", "list in 1/10", "count"];
const STATISTICS_TEMPLATES: [&str; 4] = ["regress ", "logit ", "tabulate ", "summarize "];

impl MainWindow {
    pub fn run_input(&mut self, shell: &mut Shell) {
        let line = std::mem::take(&mut self.input);
        shell.run(&line);
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui, shell: &mut Shell, editors: &mut Editors) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New do-file").clicked() {
                    editors.dofile.new_file();
                    editors.dofile_view.open(ui.ctx());
                    ui.close_menu();
                }
                if ui.button("Open do-file...").clicked() {
                    editors.dofile.pick(shell);
                    editors.dofile_view.open(ui.ctx());
                    ui.close_menu();
                }
                if ui.button("Save").clicked() {
                    editors.dofile.save(shell);
                    editors.dofile_view.open(ui.ctx());
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Quit").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui.button("Clear command").clicked() {
                    self.input.clear();
                    ui.close_menu();
                }
                if ui.button("Clear results").clicked() {
                    shell.results.clear();
                    ui.close_menu();
                }
            });
            ui.menu_button("Data", |ui| self.template_items(ui, &DATA_TEMPLATES));
            ui.menu_button("Graphics", |ui| {
                ui.add_enabled(false, egui::Button::new("No graphics engine"));
            });
            ui.menu_button("Statistics", |ui| {
                self.template_items(ui, &STATISTICS_TEMPLATES)
            });
            ui.menu_button("Window", |ui| {
                ui.checkbox(&mut self.visible.history, "History");
                ui.checkbox(&mut self.visible.variables, "Variables");
                ui.checkbox(&mut self.visible.command, "Command");
                ui.separator();
                if ui.button("Do-file Editor").clicked() {
                    editors.dofile_view.open(ui.ctx());
                    ui.close_menu();
                }
                if ui.button("Data Editor").clicked() {
                    editors.data_view.open(ui.ctx());
                    ui.close_menu();
                }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("About").clicked() {
                    self.show_about = true;
                    ui.close_menu();
                }
            });
        });
    }

    fn template_items(&mut self, ui: &mut egui::Ui, templates: &[&str]) {
        for template in templates {
            if ui.button(template.trim_end()).clicked() {
                self.input = template.to_string();
                ui.close_menu();
            }
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, shell: &mut Shell, editors: &mut Editors) {
        ui.horizontal(|ui| {
            if tool_button(ui, icons::FILE, "New").clicked() {
                editors.dofile.new_file();
                editors.dofile_view.open(ui.ctx());
            }
            if tool_button(ui, icons::FOLDER_OPEN, "Open").clicked() {
                editors.dofile.pick(shell);
                editors.dofile_view.open(ui.ctx());
            }
            ui.separator();
            if tool_button(ui, icons::TABLE, "Data Editor").clicked() {
                editors.data_view.open(ui.ctx());
            }
            if tool_button(ui, icons::BROWSER, "Viewer").clicked() {
                editors.data_view.open(ui.ctx());
            }
            if tool_button(ui, icons::FILE_TEXT, "Do-file Editor").clicked() {
                editors.dofile_view.open(ui.ctx());
            }
            if tool_button(ui, icons::PLAY, "Run").clicked() {
                self.run_input(shell);
            }
            if tool_button(ui, icons::GEAR, "Settings").clicked() {
                self.show_settings = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .desired_width(theme::SEARCH_WIDTH)
                        .hint_text(format!("{}  Search/command", icons::MAGNIFYING_GLASS)),
                );
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let line = std::mem::take(&mut self.search);
                    shell.run(&line);
                }
            });
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        egui::Window::new("About OpenStata")
            .open(&mut self.show_about)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label("OpenStata, an open implementation of a Stata-style environment.");
            });
        let settings_dir = portable::current_settings_dir();
        egui::Window::new("Settings")
            .open(&mut self.show_settings)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(format!("Settings folder: {}", settings_dir.display()));
            });
    }

    fn side_panels(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if self.visible.history {
            egui::SidePanel::left("history")
                .default_width(theme::HISTORY_WIDTH)
                .width_range(theme::SIDE_PANEL_WIDTHS)
                .show_separator_line(false)
                .frame(theme::panel_frame())
                .show(ctx, |ui| {
                    let rerun = panels::history(
                        ui,
                        &shell.history,
                        &mut self.selected_history,
                        &mut self.input,
                    );
                    if let Some(line) = rerun {
                        shell.run(&line);
                    }
                });
        }
        if self.visible.variables {
            egui::SidePanel::right("variables")
                .default_width(theme::VARIABLES_WIDTH)
                .width_range(theme::SIDE_PANEL_WIDTHS)
                .show_separator_line(false)
                .frame(theme::panel_frame())
                .show(ctx, |ui| {
                    let rows = shell.variables();
                    panels::variables(ui, &rows, &mut self.selected_variable);
                    ui.add_space(theme::PANEL_GAP);
                    panels::properties(ui, &rows, &self.selected_variable);
                });
        }
    }

    fn bottom_panels(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if self.visible.command {
            egui::TopBottomPanel::bottom("command")
                .frame(theme::panel_frame())
                .show(ctx, |ui| {
                    if panels::command(ui, &mut self.input) {
                        self.run_input(shell);
                    }
                });
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shell: &mut Shell, editors: &mut Editors) {
        self.update_title(ctx, shell);
        egui::TopBottomPanel::bottom("status")
            .frame(theme::bar_frame())
            .show(ctx, |ui| {
                panels::status_bar(ui, shell.last_error.as_deref())
            });
        egui::TopBottomPanel::top("menu")
            .frame(theme::bar_frame())
            .show(ctx, |ui| self.menu_bar(ui, shell, editors));
        egui::TopBottomPanel::top("toolbar")
            .frame(theme::toolbar_frame())
            .show(ctx, |ui| self.toolbar(ui, shell, editors));
        self.side_panels(ctx, shell);
        self.bottom_panels(ctx, shell);
        egui::CentralPanel::default()
            .frame(theme::panel_frame())
            .show(ctx, |ui| panels::results_view(ui, &shell.results));
        self.dialogs(ctx);
    }

    fn update_title(&mut self, ctx: &egui::Context, shell: &Shell) {
        let title = window_title(shell.dataset_name());
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }
}

fn tool_button(ui: &mut egui::Ui, icon: &str, label: &str) -> egui::Response {
    let mut job = egui::text::LayoutJob {
        halign: egui::Align::Center,
        ..Default::default()
    };
    let color = if icon == icons::PLAY {
        theme::COMMAND
    } else {
        theme::TEXT
    };
    job.append(
        icon,
        0.0,
        egui::TextFormat::simple(egui::FontId::proportional(20.0), color),
    );
    job.append(
        &format!("\n{label}"),
        0.0,
        egui::TextFormat::simple(egui::FontId::proportional(13.0), theme::TEXT),
    );
    ui.add(egui::Button::new(job).frame(false))
}
