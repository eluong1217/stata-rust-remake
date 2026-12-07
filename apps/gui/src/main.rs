mod browser;
mod editor;
mod highlight;
mod panels;
mod portable;
mod results;
mod shell;
mod theme;

use editor::Editor;
use eframe::egui;
use shell::{window_title, Shell};

struct Visible {
    history: bool,
    variables: bool,
    command: bool,
    editor: bool,
    browser: bool,
}

struct App {
    shell: Shell,
    input: String,
    search: String,
    show_labels: bool,
    editor: Editor,
    visible: Visible,
    selected_history: Option<usize>,
    selected_variable: Option<String>,
    show_about: bool,
    show_settings: bool,
    title: String,
}

impl Default for App {
    fn default() -> Self {
        App {
            shell: Shell::default(),
            input: String::new(),
            search: String::new(),
            show_labels: true,
            editor: Editor::default(),
            visible: Visible {
                history: true,
                variables: true,
                command: true,
                editor: false,
                browser: true,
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

impl App {
    fn run_input(&mut self) {
        let line = std::mem::take(&mut self.input);
        self.shell.run(&line);
    }

    fn run_current(&mut self) {
        if self.visible.editor {
            self.editor.run_file(&mut self.shell);
        } else {
            self.run_input();
        }
    }

    fn new_file(&mut self) {
        self.editor.text.clear();
        self.editor.path.clear();
        self.visible.editor = true;
    }

    fn open_file(&mut self) {
        self.editor.pick(&mut self.shell);
        self.visible.editor = true;
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.button("New do-file").clicked() {
                    self.new_file();
                    ui.close_menu();
                }
                if ui.button("Open do-file...").clicked() {
                    self.open_file();
                    ui.close_menu();
                }
                if ui.button("Save").clicked() {
                    self.editor.save(&mut self.shell);
                    self.visible.editor = true;
                    ui.close_menu();
                }
                ui.separator();
                if ui.button("Quit").clicked() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.menu_button("Edit", |ui| {
                if ui.button("Clear command").clicked() {
                    self.input.clear();
                    ui.close_menu();
                }
                if ui.button("Clear results").clicked() {
                    self.shell.results.clear();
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
                ui.checkbox(&mut self.visible.editor, "Do-file editor");
                ui.checkbox(&mut self.visible.browser, "Data browser");
                ui.checkbox(&mut self.show_labels, "Value labels");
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

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if tool_button(ui, "New").clicked() {
                self.new_file();
            }
            if tool_button(ui, "Open").clicked() {
                self.open_file();
            }
            ui.separator();
            if tool_button(ui, "Data Editor").clicked() {
                self.visible.browser = !self.visible.browser;
            }
            if tool_button(ui, "Viewer").clicked() {
                self.visible.browser = !self.visible.browser;
            }
            if tool_button(ui, "Do-File Editor").clicked() {
                self.visible.editor = !self.visible.editor;
            }
            if tool_button(ui, "Run").clicked() {
                self.run_current();
            }
            if tool_button(ui, "Settings").clicked() {
                self.show_settings = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .desired_width(theme::SEARCH_WIDTH)
                        .hint_text("Search/command"),
                );
                if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    let line = std::mem::take(&mut self.search);
                    self.shell.run(&line);
                }
            });
        });
    }

    fn windows(&mut self, ctx: &egui::Context) {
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

    fn side_panels(&mut self, ctx: &egui::Context) {
        if self.visible.history {
            egui::SidePanel::left("history")
                .default_width(theme::HISTORY_WIDTH)
                .width_range(theme::SIDE_PANEL_WIDTHS)
                .frame(theme::panel_frame())
                .show(ctx, |ui| {
                    let rerun = panels::history(
                        ui,
                        &self.shell.history,
                        &mut self.selected_history,
                        &mut self.input,
                    );
                    if let Some(line) = rerun {
                        self.shell.run(&line);
                    }
                });
        }
        if self.visible.variables {
            egui::SidePanel::right("variables")
                .default_width(theme::VARIABLES_WIDTH)
                .width_range(theme::SIDE_PANEL_WIDTHS)
                .frame(theme::panel_frame())
                .show(ctx, |ui| {
                    let rows = self.shell.variables();
                    panels::variables(ui, &rows, &mut self.selected_variable);
                    ui.add_space(theme::PANEL_GAP);
                    panels::properties(ui, &rows, &self.selected_variable);
                });
        }
    }

    fn bottom_panels(&mut self, ctx: &egui::Context) {
        if self.visible.command {
            egui::TopBottomPanel::bottom("command")
                .frame(theme::panel_frame())
                .show(ctx, |ui| {
                    if panels::command(ui, &mut self.input) {
                        self.run_input();
                    }
                });
        }
        if self.visible.browser {
            egui::TopBottomPanel::bottom("browser")
                .resizable(true)
                .default_height(theme::BROWSER_HEIGHT)
                .height_range(theme::MIN_PANEL_HEIGHT..=f32::INFINITY)
                .frame(theme::panel_frame())
                .show(ctx, |ui| {
                    theme::panel_title(ui, "Data browser");
                    browser::show(ui, self.shell.data(), self.show_labels);
                });
        }
    }
}

fn tool_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.add(egui::Button::new(label).frame(false))
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let title = window_title(self.shell.dataset_name.as_deref());
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        egui::TopBottomPanel::bottom("status")
            .frame(theme::bar_frame())
            .show(ctx, |ui| {
                panels::status_bar(ui, self.shell.last_error.as_deref())
            });
        egui::TopBottomPanel::top("menu")
            .frame(theme::bar_frame())
            .show(ctx, |ui| self.menu_bar(ui, ctx));
        egui::TopBottomPanel::top("toolbar")
            .frame(theme::bar_frame())
            .show(ctx, |ui| self.toolbar(ui));
        self.side_panels(ctx);
        self.bottom_panels(ctx);
        if self.visible.editor {
            egui::TopBottomPanel::top("editor")
                .resizable(true)
                .default_height(theme::EDITOR_HEIGHT)
                .height_range(theme::MIN_PANEL_HEIGHT..=f32::INFINITY)
                .frame(theme::panel_frame())
                .show(ctx, |ui| self.editor.show(ui, &mut self.shell));
        }
        egui::CentralPanel::default()
            .frame(theme::panel_frame())
            .show(ctx, |ui| panels::results_view(ui, &self.shell.results));
        self.windows(ctx);
    }
}

fn main() -> eframe::Result {
    let _ = std::fs::create_dir_all(portable::current_settings_dir());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(theme::WINDOW_SIZE)
            .with_title(window_title(None)),
        ..Default::default()
    };
    eframe::run_native(
        &window_title(None),
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::<App>::default())
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_runs_command_with_editor_visible() {
        let mut app = App::default();
        app.visible.editor = true;
        app.editor.text = "frobnicate".into();
        app.input = "clear".into();
        app.run_input();
        assert_eq!(app.shell.history.len(), 1);
        assert_eq!(app.shell.history[0].command, "clear");
        assert_eq!(app.shell.history[0].rc, 0);
    }
}
