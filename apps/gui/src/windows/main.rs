mod workspace;

use eframe::egui;
use egui_phosphor::regular as icons;

use crate::{
    portable,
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
    properties_open: bool,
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
            properties_open: true,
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
        ui.horizontal_wrapped(|ui| {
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
            if ui.available_width() < 155.0 {
                ui.end_row();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let width = (ui.available_width() - 10.0).clamp(0.0, theme::SEARCH_WIDTH);
                let response = ui.add(
                    egui::TextEdit::singleline(&mut self.search)
                        .desired_width(width)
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

    fn side_widths(ctx: &egui::Context) -> std::ops::RangeInclusive<f32> {
        let minimum = *theme::SIDE_PANEL_WIDTHS.start();
        let maximum =
            (ctx.screen_rect().width() / 3.0).clamp(minimum, *theme::SIDE_PANEL_WIDTHS.end());
        minimum..=maximum
    }

    fn history_panel(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if self.visible.history {
            egui::SidePanel::left("history")
                .default_width(theme::HISTORY_WIDTH)
                .width_range(Self::side_widths(ctx))
                .show_separator_line(false)
                .frame(workspace::card())
                .show(ctx, |ui| {
                    let rerun = workspace::history(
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
    }

    fn variables_panel(&mut self, ctx: &egui::Context, shell: &Shell) {
        if self.visible.variables {
            egui::SidePanel::right("variables")
                .default_width(theme::VARIABLES_WIDTH)
                .width_range(Self::side_widths(ctx))
                .show_separator_line(false)
                .frame(egui::Frame::new().fill(theme::BACKGROUND))
                .show(ctx, |ui| {
                    let rows = shell.variables();
                    if !rows
                        .iter()
                        .any(|row| Some(&row.name) == self.selected_variable.as_ref())
                    {
                        self.selected_variable = rows.first().map(|row| row.name.clone());
                    }
                    workspace::variables(
                        ui,
                        &rows,
                        &mut self.selected_variable,
                        self.properties_open,
                    );
                    let selected = rows
                        .iter()
                        .find(|row| Some(&row.name) == self.selected_variable.as_ref());
                    workspace::properties(ui, selected, &mut self.properties_open);
                });
        }
    }

    fn command_panel(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if self.visible.command {
            egui::TopBottomPanel::bottom("command")
                .default_height(70.0)
                .show_separator_line(false)
                .frame(workspace::card())
                .show(ctx, |ui| {
                    if workspace::command(ui, &mut self.input, shell) {
                        self.run_input(shell);
                        ctx.request_repaint();
                    }
                });
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, shell: &mut Shell, editors: &mut Editors) {
        egui::TopBottomPanel::top("menu")
            .frame(theme::bar_frame())
            .show(ctx, |ui| self.menu_bar(ui, shell, editors));
        egui::TopBottomPanel::top("toolbar")
            .frame(theme::toolbar_frame())
            .show(ctx, |ui| self.toolbar(ui, shell, editors));
        if let Some(error) = shell.last_error.as_deref() {
            egui::TopBottomPanel::bottom("status")
                .default_height(27.0)
                .frame(theme::bar_frame())
                .show(ctx, |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(error).color(theme::ERROR)).truncate(),
                    );
                });
        }
        self.history_panel(ctx, shell);
        self.variables_panel(ctx, shell);
        self.command_panel(ctx, shell);
        egui::CentralPanel::default()
            .frame(workspace::card())
            .show(ctx, |ui| workspace::results_view(ui, &shell.results));
        self.update_title(ctx, shell);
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
    let icon_color = if icon == icons::PLAY {
        theme::COMMAND
    } else {
        theme::TEXT
    };
    let (icon_galley, label_galley) = ui.fonts(|fonts| {
        (
            fonts.layout_no_wrap(icon.into(), egui::FontId::proportional(20.0), icon_color),
            fonts.layout_no_wrap(label.into(), egui::FontId::proportional(13.0), theme::TEXT),
        )
    });
    let padding = ui.spacing().button_padding;
    let gap = 2.0;
    let size = egui::vec2(
        icon_galley.size().x.max(label_galley.size().x),
        icon_galley.size().y + gap + label_galley.size().y,
    ) + 2.0 * padding;
    let (_, rect) = ui.allocate_space(size);
    let id = egui::Id::new(("main_toolbar", label));
    let response = ui.interact(rect, id, egui::Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        if response.hovered() || response.has_focus() || response.is_pointer_button_down_on() {
            let visuals = ui.style().interact(&response);
            painter.rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        }
        let icon_y = rect.top() + padding.y;
        let label_y = icon_y + icon_galley.size().y + gap;
        for (galley, y, color) in [
            (icon_galley, icon_y, icon_color),
            (label_galley, label_y, theme::TEXT),
        ] {
            let x = rect.center().x - galley.size().x / 2.0;
            painter.galley(egui::pos2(x, y), galley, color);
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn toolbar_buttons_contain_their_labels_without_overlapping() {
        let labels = [
            "New",
            "Open",
            "Data Editor",
            "Viewer",
            "Do-file Editor",
            "Run",
            "Settings",
        ];
        for (width, wraps) in [(720.0, false), (200.0, true)] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut window = MainWindow::default();
            let mut shell = Shell::default();
            let mut editors = Editors::default();
            let frame = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 380.0),
                )),
                ..Default::default()
            };
            let mut show_toolbar = |ctx: &egui::Context| {
                egui::TopBottomPanel::top("toolbar")
                    .frame(theme::toolbar_frame())
                    .show(ctx, |ui| window.toolbar(ui, &mut shell, &mut editors));
            };
            let _ = ctx.run(frame.clone(), &mut show_toolbar);
            let output = ctx.run(frame, show_toolbar);
            let mut rects: Vec<egui::Rect> = Vec::new();
            for label in labels {
                let button = ctx
                    .read_response(egui::Id::new(("main_toolbar", label)))
                    .expect(label);
                let (text, clip_rect) = output
                    .shapes
                    .iter()
                    .find_map(|shape| {
                        let egui::Shape::Text(text) = &shape.shape else {
                            return None;
                        };
                        (text.galley.text() == label).then_some((text, shape.clip_rect))
                    })
                    .expect(label);
                let bounds = text.visual_bounding_rect();
                assert!(
                    button.rect.contains_rect(bounds),
                    "{label} at {width}: {bounds:?} outside {:?}",
                    button.rect
                );
                assert!(
                    clip_rect.contains_rect(bounds),
                    "{label} at {width}: {bounds:?} is clipped by {clip_rect:?}"
                );
                assert!(
                    rects.iter().all(|rect| !rect.intersects(button.rect)),
                    "{label} overlaps another button at {width}"
                );
                rects.push(button.rect);
            }
            assert_eq!(rects[0].top() < rects[labels.len() - 1].top(), wraps);
        }
    }

    #[test]
    fn workspace_keeps_the_command_controls_visible_at_supported_widths() {
        for width in [640.0, 1280.0] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let mut window = MainWindow {
                input: "display 42".into(),
                ..MainWindow::default()
            };
            let mut shell = Shell::default();
            shell.run("set obs 1");
            shell.run("generate int mpg = 32");
            let mut editors = Editors::default();
            let frame = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 380.0),
                )),
                ..Default::default()
            };
            let output = ctx.run(frame.clone(), |ctx| {
                window.show(ctx, &mut shell, &mut editors)
            });
            let visible_text = |label: &str| {
                output.shapes.iter().rev().find_map(|shape| {
                    let egui::Shape::Text(text) = &shape.shape else {
                        return None;
                    };
                    let bounds = text.visual_bounding_rect();
                    (text.galley.text() == label && shape.clip_rect.contains_rect(bounds))
                        .then_some(bounds)
                })
            };

            let prompt = visible_text(".").expect("visible command prompt");
            let input = visible_text("display 42").expect("visible command input");
            let run = visible_text("Run").expect("visible Run button");
            assert!(prompt.right() < input.left());
            assert!(input.right() < run.left());
            assert!(visible_text("History").is_some());
            assert!(visible_text("Results").is_some());
            assert!(visible_text("Variables").is_some());
            assert!(visible_text("Properties").is_some());

            let pos = run.center();
            let click = egui::RawInput {
                events: vec![
                    egui::Event::PointerMoved(pos),
                    pointer_button(pos, true),
                    pointer_button(pos, false),
                ],
                ..frame
            };
            let _ = ctx.run(click, |ctx| window.show(ctx, &mut shell, &mut editors));
            let entry = shell.history.last().expect("command from Run button");
            assert_eq!((entry.command.as_str(), entry.rc), ("display 42", 0));
            assert!(shell.results.contains(". display 42\n42\n"));
        }
    }
}
