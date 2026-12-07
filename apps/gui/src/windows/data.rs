mod commands;

use std::collections::HashSet;

use eframe::egui::{self, RichText};
use egui_phosphor::regular as icons;
use opendo_data::Dataset;
use opendo_lang::StataError;

use crate::{browser, panels, shell::Shell, theme};

pub struct DataWindow {
    editing: bool,
    show_labels: bool,
    selected: Option<(usize, usize)>,
    variable: Option<usize>,
    hidden: HashSet<usize>,
    search: String,
    filter_input: String,
    filter: String,
    filtered_rows: Option<Vec<usize>>,
    filter_error: Option<String>,
    formula: String,
    name: String,
    label: String,
    new_column: String,
    new_column_is_string: bool,
    history_len: usize,
    error: Option<String>,
}

impl Default for DataWindow {
    fn default() -> Self {
        Self {
            editing: false,
            show_labels: true,
            selected: None,
            variable: None,
            hidden: HashSet::new(),
            search: String::new(),
            filter_input: String::new(),
            filter: String::new(),
            filtered_rows: None,
            filter_error: None,
            formula: String::new(),
            name: String::new(),
            label: String::new(),
            new_column: String::new(),
            new_column_is_string: false,
            history_len: 0,
            error: None,
        }
    }
}

impl DataWindow {
    pub fn title(&self, shell: &Shell) -> String {
        format!(
            "Data Editor [{}] - OpenStata [{}] - {}",
            self.mode(),
            env!("CARGO_PKG_VERSION"),
            dataset_name(shell)
        )
    }

    fn mode(&self) -> &'static str {
        if self.editing {
            "Edit"
        } else {
            "Browse"
        }
    }

    fn set_mode(&mut self, ui: &egui::Ui, editing: bool, data: &Dataset) {
        if self.editing != editing {
            self.editing = editing;
            self.load_fields(data);
            self.error = None;
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if self.history_len != shell.history.len() {
            self.history_len = shell.history.len();
            self.selected = None;
            self.variable = None;
            self.hidden.clear();
            self.error = None;
            self.refresh(shell.data());
        }

        theme::bar_frame().show(ui, |ui| self.menu_bar(ui, shell));
        theme::toolbar_frame().show(ui, |ui| self.toolbar(ui, shell));
        egui::TopBottomPanel::bottom("data_status")
            .frame(theme::bar_frame())
            .show_inside(ui, |ui| self.status(ui, shell));

        egui::SidePanel::right("data_variables")
            .default_width(theme::VARIABLES_WIDTH)
            .width_range(theme::SIDE_PANEL_WIDTHS)
            .show_separator_line(false)
            .frame(theme::panel_frame())
            .show_inside(ui, |ui| self.sidebar(ui, shell));

        theme::panel_frame().show(ui, |ui| {
            theme::panel_title(ui, &format!("{}  {}", icons::TABLE, dataset_name(shell)));
            let data = shell.data();
            let columns: Vec<_> = (0..data.n_vars())
                .filter(|col| !self.hidden.contains(col))
                .collect();
            if columns.is_empty() {
                theme::inset_frame().show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.label(
                        RichText::new(if data.n_vars() == 0 {
                            "No variables in the current dataset"
                        } else {
                            "No variables are visible"
                        })
                        .color(theme::TEXT_DIM),
                    );
                });
            } else {
                ui.spacing_mut().item_spacing.y = 0.0;
                let grid = browser::Grid {
                    columns: &columns,
                    rows: self.filtered_rows.as_deref(),
                    selected: self.selected,
                    show_labels: self.show_labels,
                };
                let clicked = browser::show(ui, data, grid);
                if let Some((row, column)) = clicked.filter(|cell| Some(*cell) != self.selected) {
                    self.selected = Some((row, column));
                    self.variable = Some(column);
                    self.load_fields(data);
                    ui.ctx().request_repaint();
                }
            }
        });
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("File", |ui| self.file_menu(ui, shell));
            ui.menu_button("Edit", |ui| {
                let can_edit = self.editing && self.selected.is_some();
                if ui
                    .add_enabled(can_edit, egui::Button::new("Apply cell edit"))
                    .clicked()
                {
                    self.commit_cell(shell);
                    ui.close_menu();
                }
                if ui
                    .add_enabled(can_edit, egui::Button::new("Clear cell"))
                    .clicked()
                {
                    self.formula.clear();
                    self.commit_cell(shell);
                    ui.close_menu();
                }
            });
            ui.menu_button("View", |ui| {
                self.mode_buttons(ui, shell.data());
                ui.checkbox(&mut self.show_labels, "Value labels");
            });
            ui.menu_button("Data", |ui| {
                self.add_column_menu(ui, shell);
                self.add_row_button(ui, shell);
            });
            ui.menu_button("Variables", |ui| self.visibility_menu(ui, shell.data()));
            ui.menu_button("Sort", |ui| self.sort_menu(ui, shell));
            ui.menu_button("Tools", |ui| {
                if ui.button("Clear filter").clicked() {
                    self.filter_input.clear();
                    self.apply_filter(shell.data());
                    ui.close_menu();
                }
            });
            ui.menu_button("Help", |ui| {
                ui.label("Select a cell, switch to Edit Mode, and press Enter in the formula bar to apply a value.");
                ui.label("Enter an if expression and press Enter to filter observations.");
            });
        });
    }

    fn file_menu(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let open = ui.button("Open dataset…").clicked();
        let save = ui.button("Save dataset as…").clicked();
        if !open && !save {
            return;
        }
        ui.close_menu();
        let mut dialog = rfd::FileDialog::new().add_filter("Stata datasets", &["dta"]);
        if let Ok(directory) = shell.working_directory() {
            dialog = dialog.set_directory(directory);
        }
        let path = if open {
            dialog.pick_file()
        } else {
            dialog.save_file()
        };
        if let Some(path) = path {
            let verb = if open { "use" } else { "save" };
            let command =
                commands::quote(&path.to_string_lossy()).map(|path| format!("{verb} {path}"));
            if self.run(shell, command) && open {
                self.selected = None;
                self.variable = None;
                self.hidden.clear();
                self.load_fields(shell.data());
            }
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.horizontal_wrapped(|ui| {
            self.mode_buttons(ui, shell.data());
            ui.separator();
            ui.label(format!("{} Filter", icons::FUNNEL));
            let filter = ui.add(
                egui::TextEdit::singleline(&mut self.filter_input)
                    .hint_text("if price > 5000")
                    .desired_width(150.0),
            );
            if enter_pressed(&filter) || ui.button("Apply").clicked() {
                self.apply_filter(shell.data());
            }
            ui.separator();
            self.add_column_menu(ui, shell);
            self.add_row_button(ui, shell);
            ui.menu_button("Sort", |ui| self.sort_menu(ui, shell));
            ui.menu_button("Variables Visible", |ui| {
                self.visibility_menu(ui, shell.data())
            });
            ui.separator();
            self.formula_bar(ui, shell);
        });
        if let Some(error) = &self.filter_error {
            ui.colored_label(theme::ERROR, format!("Filter: {error}"));
        }
        if let Some(error) = &self.error {
            ui.colored_label(theme::ERROR, error);
        }
    }

    fn mode_buttons(&mut self, ui: &mut egui::Ui, data: &Dataset) {
        ui.horizontal(|ui| {
            if ui
                .selectable_label(!self.editing, "Browse (Read-only)")
                .clicked()
            {
                self.set_mode(ui, false, data);
            }
            if ui.selectable_label(self.editing, "Edit Mode").clicked() {
                self.set_mode(ui, true, data);
            }
        });
    }

    fn formula_bar(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("ƒx").color(theme::TEXT_DIM));
            let Some((row, column)) = self.selected else {
                ui.label(RichText::new("Select a cell").color(theme::TEXT_DIM));
                return;
            };
            let variable = &shell.data().variables()[column];
            ui.label(RichText::new(format!("{} [{}] =", variable.name(), row + 1)).monospace());
            let value = ui.add(
                egui::TextEdit::singleline(&mut self.formula)
                    .font(egui::TextStyle::Monospace)
                    .desired_width(110.0)
                    .interactive(self.editing),
            );
            if self.editing && (enter_pressed(&value) || ui.button("Apply").clicked()) {
                self.commit_cell(shell);
            }
        });
    }

    fn commit_cell(&mut self, shell: &mut Shell) {
        if let Some((row, column)) = self.selected {
            let variable = &shell.data().variables()[column];
            let command =
                commands::replace(variable.name(), row, &self.formula, variable.is_string());
            self.run(shell, command);
        }
    }

    fn add_row_button(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if ui
            .add_enabled(self.editing, egui::Button::new("Add Row"))
            .clicked()
        {
            self.run(shell, Ok(commands::add_row(shell.data().n_obs())));
            ui.close_menu();
        }
    }

    fn add_column_menu(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        ui.add_enabled_ui(self.editing, |ui| {
            ui.menu_button("Add Column", |ui| {
                let name = ui.add(
                    egui::TextEdit::singleline(&mut self.new_column).hint_text("Variable name"),
                );
                ui.checkbox(&mut self.new_column_is_string, "String");
                if enter_pressed(&name) || ui.button("Add").clicked() {
                    let command = commands::add_column(&self.new_column, self.new_column_is_string);
                    if self.run(shell, command) {
                        self.new_column.clear();
                        self.variable = shell.data().n_vars().checked_sub(1);
                        self.selected = None;
                        self.load_fields(shell.data());
                        ui.close_menu();
                    }
                }
            });
        });
    }

    fn sort_menu(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        if !self.editing {
            ui.label("Switch to Edit Mode to sort.");
            return;
        }
        let command = egui::ScrollArea::vertical()
            .max_height(240.0)
            .show(ui, |ui| {
                shell
                    .data()
                    .variable_names()
                    .find_map(|name| ui.button(name).clicked().then(|| commands::sort(name)))
            })
            .inner;
        if let Some(command) = command {
            self.run(shell, Ok(command));
            ui.close_menu();
        } else if shell.data().n_vars() == 0 {
            ui.label("No variables to sort by");
        }
    }

    fn visibility_menu(&mut self, ui: &mut egui::Ui, data: &Dataset) {
        if ui.button("Show all").clicked() {
            self.hidden.clear();
        }
        egui::ScrollArea::vertical()
            .max_height(240.0)
            .show(ui, |ui| {
                for (column, name) in data.variable_names().enumerate() {
                    let mut visible = !self.hidden.contains(&column);
                    if ui.checkbox(&mut visible, name).changed() {
                        if visible {
                            self.hidden.remove(&column);
                        } else {
                            self.hidden.insert(column);
                        }
                    }
                }
            });
        self.reconcile_selection(data);
    }

    fn sidebar(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let data = shell.data();
        theme::panel_title(ui, &format!("Variables ({})", data.n_vars()));
        ui.add(
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("Quick search")
                .desired_width(f32::INFINITY),
        );
        let search = self.search.trim().to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("data_variable_list")
            .max_height(ui.available_height() * theme::VARIABLES_HEIGHT_FRACTION)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (column, variable) in data.variables().iter().enumerate() {
                    if variable.name().to_lowercase().contains(&search) {
                        let label = format!("{} ({})", variable.name(), variable.storage_type());
                        if ui
                            .selectable_label(self.variable == Some(column), label)
                            .clicked()
                            && self.variable != Some(column)
                        {
                            self.variable = Some(column);
                            self.selected = None;
                            self.load_fields(data);
                        }
                    }
                }
            });
        ui.add_space(theme::PANEL_GAP);
        theme::panel_title(ui, "Properties");
        let variable = self
            .variable
            .and_then(|column| data.variables().get(column));
        let editing = self.editing && variable.is_some();
        let command = egui::Grid::new("data_properties")
            .num_columns(2)
            .show(ui, |ui| {
                let name = panels::property_field(ui, "Name", &mut self.name, editing);
                let label = panels::property_field(ui, "Label", &mut self.label, editing);
                let mut storage = variable
                    .map(|v| v.storage_type().to_string())
                    .unwrap_or_default();
                let mut format = variable.map(|v| v.format().to_owned()).unwrap_or_default();
                panels::property_field(ui, "Type", &mut storage, false);
                panels::property_field(ui, "Format", &mut format, false);
                let variable = variable?;
                if editing && enter_pressed(&name) && self.name.trim() != variable.name() {
                    Some(commands::rename(variable.name(), &self.name))
                } else if editing && enter_pressed(&label) && self.label != variable.label() {
                    Some(commands::label(variable.name(), &self.label))
                } else {
                    None
                }
            })
            .inner;
        if let Some(command) = command {
            self.run(shell, command);
        }
    }

    fn status(&self, ui: &mut egui::Ui, shell: &Shell) {
        let data = shell.data();
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("Data Editor ({})", self.mode()));
            ui.separator();
            ui.label(format!("{} obs, {} variables", data.n_obs(), data.n_vars()));
            if let Some((row, column)) = self.selected {
                ui.separator();
                ui.label(commands::selection_status(
                    row,
                    column,
                    data.variables()[column].name(),
                ));
            }
        });
    }

    fn run(&mut self, shell: &mut Shell, command: Result<String, StataError>) -> bool {
        match command {
            Ok(command) => {
                shell.run(&command);
                self.history_len = shell.history.len();
                self.error.clone_from(&shell.last_error);
                if self.error.is_none() {
                    self.refresh(shell.data());
                    return true;
                }
            }
            Err(error) => self.error = Some(format!("{error} r({})", error.rc)),
        }
        false
    }

    fn apply_filter(&mut self, data: &Dataset) {
        self.filter.clone_from(&self.filter_input);
        self.refresh_filter(data);
        self.reconcile_selection(data);
    }

    fn refresh(&mut self, data: &Dataset) {
        self.refresh_filter(data);
        self.reconcile_selection(data);
        self.load_fields(data);
    }

    fn refresh_filter(&mut self, data: &Dataset) {
        match commands::filter_rows(data, &self.filter) {
            Ok(rows) => {
                self.filtered_rows = rows;
                self.filter_error = None;
            }
            Err(error) => {
                self.filtered_rows = None;
                self.filter_error = Some(error.to_string());
            }
        }
    }

    fn reconcile_selection(&mut self, data: &Dataset) {
        if let Some((row, column)) = self.selected {
            let filtered_out = self
                .filtered_rows
                .as_ref()
                .is_some_and(|rows| rows.binary_search(&row).is_err());
            if row >= data.n_obs() || self.hidden.contains(&column) || filtered_out {
                self.selected = None;
                self.formula.clear();
            }
        }
    }

    fn load_fields(&mut self, data: &Dataset) {
        self.formula = self
            .selected
            .and_then(|(row, column)| browser::edit_value(data, column, row))
            .unwrap_or_default();
        let variable = self
            .variable
            .and_then(|column| data.variables().get(column));
        self.name = variable.map_or("", |v| v.name()).to_owned();
        self.label = variable.map_or("", |v| v.label()).to_owned();
    }
}

fn dataset_name(shell: &Shell) -> &str {
    shell.dataset_name().unwrap_or("untitled")
}

fn enter_pressed(response: &egui::Response) -> bool {
    response.lost_focus()
        && response
            .ctx
            .input(|input| input.key_pressed(egui::Key::Enter))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_commands_update_shared_data_and_history() {
        let mut shell = Shell::default();
        let mut window = DataWindow {
            editing: true,
            ..Default::default()
        };
        assert!(window.run(&mut shell, Ok(commands::add_row(0))));
        assert!(window.run(&mut shell, Ok(commands::add_row(1))));
        assert!(window.run(&mut shell, commands::add_column("price", false)));
        assert!(window.run(&mut shell, commands::add_column("make", true)));

        window.filter_input = "if _n == 2".to_owned();
        window.apply_filter(shell.data());
        assert_eq!(window.filtered_rows.as_deref(), Some([1].as_slice()));
        window.selected = Some((1, 0));
        window.formula = "42.5".to_owned();
        window.commit_cell(&mut shell);
        assert_eq!(shell.history[4].command, "replace price = 42.5 in 2");
        assert_eq!(
            browser::edit_value(shell.data(), 0, 1).as_deref(),
            Some("42.5")
        );
        assert_eq!(
            browser::edit_value(shell.data(), 0, 0).as_deref(),
            Some(".")
        );

        window.selected = Some((1, 1));
        window.formula = "  AMC \"Spirit\"  ".to_owned();
        window.commit_cell(&mut shell);
        assert_eq!(
            browser::edit_value(shell.data(), 1, 1).as_deref(),
            Some("  AMC \"Spirit\"  ")
        );
        assert!(window.run(&mut shell, commands::label("price", "Selling price")));
        assert!(window.run(&mut shell, commands::rename("price", "cost")));
        assert!(window.run(&mut shell, Ok(commands::sort("cost"))));
        assert_eq!(
            shell.data().variable("cost").map(|v| v.label()).ok(),
            Some("Selling price")
        );
        assert_eq!(
            browser::edit_value(shell.data(), 0, 0).as_deref(),
            Some("42.5")
        );
        assert!(shell.history.iter().all(|entry| entry.rc == 0));
        assert!(shell.results.contains(". sort cost\n"));
    }
}
