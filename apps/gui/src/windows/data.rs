use eframe::egui::{self, RichText};
use egui_phosphor::regular as icons;

use crate::{browser, panels, shell::Shell, theme};

pub struct DataWindow {
    show_labels: bool,
    selected_variable: Option<String>,
}

impl Default for DataWindow {
    fn default() -> Self {
        Self {
            show_labels: true,
            selected_variable: None,
        }
    }
}

pub fn title(shell: &Shell) -> String {
    format!(
        "Data Editor [Browse] - OpenStata - [{}]",
        dataset_name(shell)
    )
}

fn dataset_name(shell: &Shell) -> &str {
    shell.dataset_name().unwrap_or("untitled")
}

impl DataWindow {
    pub fn show(&mut self, ui: &mut egui::Ui, shell: &Shell) {
        theme::bar_frame().show(ui, |ui| {
            egui::menu::bar(ui, |ui| {
                ui.menu_button("View", |ui| {
                    ui.checkbox(&mut self.show_labels, "Value labels");
                });
            });
        });
        theme::toolbar_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                egui::Frame::new()
                    .fill(theme::INSET)
                    .corner_radius(theme::WIDGET_RADIUS)
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| ui.label("Browse (Read-only)"));
                ui.separator();
                ui.checkbox(&mut self.show_labels, "Value labels");
            });
        });

        let data = shell.data();
        egui::TopBottomPanel::bottom("data_status")
            .frame(theme::bar_frame())
            .show_inside(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Data Editor (Browse)");
                    ui.separator();
                    ui.label(format!("{} obs, {} variables", data.n_obs(), data.n_vars()));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new("Connected to OpenStata").color(theme::TEXT_DIM));
                    });
                });
            });

        egui::SidePanel::right("data_variables")
            .default_width(theme::VARIABLES_WIDTH)
            .width_range(theme::SIDE_PANEL_WIDTHS)
            .show_separator_line(false)
            .frame(theme::panel_frame())
            .show_inside(ui, |ui| {
                let rows = shell.variables();
                panels::variables(ui, &rows, &mut self.selected_variable);
                ui.add_space(theme::PANEL_GAP);
                panels::properties(ui, &rows, &self.selected_variable);
            });

        theme::panel_frame().show(ui, |ui| {
            theme::panel_title(ui, &format!("{}  {}", icons::TABLE, dataset_name(shell)));
            if data.n_vars() == 0 {
                theme::inset_frame().show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.label(
                        RichText::new("No variables in the current dataset").color(theme::TEXT_DIM),
                    );
                });
            } else {
                ui.spacing_mut().item_spacing.y = 0.0;
                browser::show(ui, data, self.show_labels);
            }
        });
    }
}
