mod workspace;

use eframe::egui::{self, RichText};
use egui_phosphor::regular as icons;

use crate::{editor::Editor, shell::Shell, theme};

pub(crate) struct DoFileWindow {
    files_open: bool,
    outline_open: bool,
    search: Search,
    pending_close: Option<usize>,
}

#[derive(Clone, Copy)]
enum CloseChoice {
    Save,
    Discard,
    Cancel,
}

impl Default for DoFileWindow {
    fn default() -> Self {
        Self {
            files_open: true,
            outline_open: true,
            search: Search::default(),
            pending_close: None,
        }
    }
}

pub(super) fn title(editor: &Editor) -> String {
    format!(
        "Do-file Editor - OpenStata [{}] - {}",
        env!("CARGO_PKG_VERSION"),
        editor.active().file_name()
    )
}

impl DoFileWindow {
    pub(super) fn show(&mut self, ui: &mut egui::Ui, editor: &mut Editor, shell: &mut Shell) {
        let file = editor.active_path().map(ToOwned::to_owned);
        let position = editor.active().position();
        if self.pending_close.is_none() {
            self.shortcuts(ui, editor);
        }
        if self.pending_close.is_some() {
            ui.disable();
        }
        egui::TopBottomPanel::top("dofile_menu")
            .frame(theme::bar_frame())
            .show_inside(ui, |ui| self.menu(ui, editor, shell));
        egui::TopBottomPanel::top("dofile_toolbar")
            .frame(theme::toolbar_frame())
            .show_inside(ui, |ui| self.toolbar(ui, editor, shell));
        egui::TopBottomPanel::bottom("dofile_status")
            .frame(theme::bar_frame())
            .show_inside(ui, |ui| status_bar(ui, editor, shell));
        workspace::show(ui, editor, shell, self);
        self.confirm_close(ui.ctx(), editor, shell);
        if editor.active().position() != position {
            ui.ctx().request_repaint();
        }
        if editor.active_path() != file.as_deref() {
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        }
    }

    fn request_close(&mut self, editor: &mut Editor, index: usize) {
        if self.pending_close.is_none() && !editor.close_tab(index, false) {
            self.pending_close = Some(index);
        }
    }

    fn confirm_close(&mut self, ctx: &egui::Context, editor: &mut Editor, shell: &mut Shell) {
        let Some(index) = self.pending_close else {
            return;
        };
        let modal = egui::Modal::new(egui::Id::new("dofile_confirm_close")).show(ctx, |ui| {
            ui.label(format!(
                "Save changes to {}?",
                editor.tabs()[index].file_name()
            ));
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    Some(CloseChoice::Save)
                } else if ui.button("Don't Save").clicked() {
                    Some(CloseChoice::Discard)
                } else if ui.button("Cancel").clicked() {
                    Some(CloseChoice::Cancel)
                } else {
                    None
                }
            })
            .inner
        });
        let choice = modal
            .inner
            .or_else(|| modal.should_close().then_some(CloseChoice::Cancel));
        if let Some(choice) = choice {
            self.pending_close = None;
            match choice {
                CloseChoice::Save => {
                    editor.save_tab(index, shell);
                    editor.close_tab(index, false);
                }
                CloseChoice::Discard => {
                    editor.close_tab(index, true);
                }
                CloseChoice::Cancel => {}
            }
            ctx.request_repaint();
        }
    }

    fn shortcuts(&mut self, ui: &egui::Ui, editor: &mut Editor) {
        if ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::W)) {
            self.request_close(editor, editor.active_index());
        }
        if ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::F)) {
            self.search.open();
        }
        if ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Slash)) {
            editor.toggle_comment(ui.ctx());
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui, editor: &mut Editor, shell: &mut Shell) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                menu_action(ui, "New", |_| editor.new_file());
                menu_action(ui, "Open…", |_| editor.pick(shell));
                menu_action(ui, "Save", |_| editor.save(shell));
                menu_action(ui, "Save As…", |_| editor.save_as(shell));
                menu_action(ui, "Close", |_| {
                    self.request_close(editor, editor.active_index())
                });
            });
            ui.menu_button("Edit", |ui| {
                menu_action(ui, "Undo", |ctx| editor.undo_or_redo(ctx, false));
                menu_action(ui, "Redo", |ctx| editor.undo_or_redo(ctx, true));
            });
            ui.menu_button("Search", |ui| {
                menu_action(ui, "Find/Replace", |_| self.search.open());
            });
            ui.menu_button("View", |ui| {
                ui.checkbox(&mut self.files_open, "Files");
                ui.checkbox(&mut self.outline_open, "Outline");
            });
            ui.menu_button("Tools", |ui| {
                menu_action(ui, "Toggle Comment", |ctx| editor.toggle_comment(ctx));
            });
            ui.menu_button("Language", |ui| {
                ui.label("Stata (do-file)");
            });
            ui.menu_button("Run", |ui| {
                menu_action(ui, "Run All", |_| editor.run_file(shell));
                menu_action(ui, "Run Selection", |_| editor.run_selection(shell));
            });
            ui.menu_button("Help", |ui| {
                ui.label("Run Selection runs the current line when there is no selection.");
                ui.label("Use numbered comments such as // 1. Setup to add outline entries.");
            });
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, editor: &mut Editor, shell: &mut Shell) {
        ui.horizontal_wrapped(|ui| {
            let play =
                RichText::new(format!("{}  Play / Run All", icons::PLAY)).color(theme::INSET);
            if ui
                .add(egui::Button::new(play).fill(theme::ACCENT))
                .clicked()
            {
                editor.run_file(shell);
            }
            if tool_button(ui, icons::PLAY_CIRCLE, "Run Selection") {
                editor.run_selection(shell);
            }
            ui.separator();
            if tool_button(ui, icons::FLOPPY_DISK, "Save") {
                editor.save(shell);
            }
            if tool_button(ui, icons::FOLDER_OPEN, "Open") {
                editor.pick(shell);
            }
            if tool_button(ui, icons::FILE, "New") {
                editor.new_file();
            }
            ui.separator();
            if tool_button(ui, icons::ARROW_U_UP_LEFT, "Undo") {
                editor.undo_or_redo(ui.ctx(), false);
            }
            if tool_button(ui, icons::ARROW_U_UP_RIGHT, "Redo") {
                editor.undo_or_redo(ui.ctx(), true);
            }
            ui.separator();
            if tool_button(ui, icons::MAGNIFYING_GLASS, "Find/Replace") {
                self.search.open();
            }
            if tool_button(ui, "//", "Toggle Comment") {
                editor.toggle_comment(ui.ctx());
            }
            let connected = format!("Connected: {}", dataset(shell));
            let minimum_width = ui
                .fonts(|fonts| {
                    fonts
                        .layout_no_wrap(
                            connected.clone(),
                            egui::FontId::proportional(13.0),
                            theme::TEXT,
                        )
                        .size()
                        .x
                })
                .min(240.0)
                + 20.0;
            if ui.available_width() < minimum_width {
                ui.end_row();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                egui::Frame::new()
                    .fill(theme::INSET)
                    .corner_radius(theme::WIDGET_RADIUS)
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.set_max_width(240.0);
                        ui.add(egui::Label::new(&connected).truncate())
                            .on_hover_text(connected);
                    });
            });
        });
    }
}

fn menu_action(ui: &mut egui::Ui, label: &str, action: impl FnOnce(&egui::Context)) {
    if ui.button(label).clicked() {
        action(ui.ctx());
        ui.close_menu();
    }
}

fn tool_button(ui: &mut egui::Ui, icon: &str, label: &str) -> bool {
    ui.add(egui::Button::new(format!("{icon}  {label}")).frame(false))
        .clicked()
}

fn dataset(shell: &Shell) -> &str {
    shell.dataset_name().unwrap_or("untitled")
}

fn status_bar(ui: &mut egui::Ui, editor: &Editor, shell: &Shell) {
    let (line, column) = editor.active().position();
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label("Stata (do-file)");
        ui.label("UTF-8");
        ui.label(format!("Tab Size: {}", egui::text::TAB_SIZE));
        ui.label(format!("Ln {line}, Col {column}"));
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let message = if editor.status.is_empty() {
                format!("Connected to OpenStata [{}]", dataset(shell))
            } else {
                editor.status.clone()
            };
            ui.add(egui::Label::new(&message).truncate())
                .on_hover_text(message);
        });
    });
}

#[derive(Default)]
struct Search {
    visible: bool,
    focus: bool,
    query: String,
    replacement: String,
    feedback: String,
}

impl Search {
    fn open(&mut self) {
        self.visible = true;
        self.focus = true;
        self.feedback.clear();
    }

    fn show(&mut self, ui: &mut egui::Ui, editor: &mut Editor) {
        if !self.visible {
            return;
        }
        theme::toolbar_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                let find = ui.add(
                    egui::TextEdit::singleline(&mut self.query)
                        .desired_width(125.0)
                        .hint_text("Find"),
                );
                if std::mem::take(&mut self.focus) {
                    find.request_focus();
                }
                let replacement = ui.add(
                    egui::TextEdit::singleline(&mut self.replacement)
                        .desired_width(125.0)
                        .hint_text("Replace with"),
                );
                if find.changed() || replacement.changed() {
                    self.feedback.clear();
                }
                let enter =
                    find.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                let enabled = !self.query.is_empty();
                if (ui
                    .add_enabled(enabled, egui::Button::new("Find Next"))
                    .clicked()
                    || enter)
                    && enabled
                {
                    self.feedback = match editor.find_next(&self.query) {
                        true => String::new(),
                        false => "No matches".into(),
                    };
                }
                if ui
                    .add_enabled(enabled, egui::Button::new("Replace"))
                    .clicked()
                {
                    self.feedback = match editor.replace(ui.ctx(), &self.query, &self.replacement) {
                        true => "Replaced 1 match".into(),
                        false => "No matches".into(),
                    };
                }
                if ui
                    .add_enabled(enabled, egui::Button::new("Replace All"))
                    .clicked()
                {
                    self.feedback =
                        match editor.replace_all(ui.ctx(), &self.query, &self.replacement) {
                            0 => "No matches".into(),
                            1 => "Replaced 1 match".into(),
                            count => format!("Replaced {count} matches"),
                        };
                }
                if ui
                    .button(icons::X)
                    .on_hover_text("Close Find/Replace")
                    .clicked()
                {
                    self.visible = false;
                }
                ui.label(RichText::new(&self.feedback).color(theme::TEXT_DIM));
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visible_text(output: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
        output.shapes.iter().find_map(|shape| {
            let egui::Shape::Text(text) = &shape.shape else {
                return None;
            };
            let bounds = text.visual_bounding_rect();
            (text.galley.text() == label && shape.clip_rect.contains_rect(bounds)).then_some(bounds)
        })
    }

    #[test]
    fn editor_layout_and_outline_navigation_work_at_supported_widths() {
        for width in [640.0, 1280.0] {
            let ctx = egui::Context::default();
            theme::apply(&ctx);
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 380.0));
            let mut window = DoFileWindow::default();
            let mut shell = Shell::default();
            let mut editor = Editor::default();
            editor.active_mut().text = "\n".repeat(60) + "// 1. Setup\ndisplay 42";
            assert_eq!(
                title(&editor),
                format!(
                    "Do-file Editor - OpenStata [{}] - Untitled.do",
                    env!("CARGO_PKG_VERSION")
                )
            );
            let mut frame = |events| {
                ctx.run(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::NONE)
                            .show(ctx, |ui| window.show(ui, &mut editor, &mut shell));
                    },
                )
            };
            let _ = frame(Vec::new());
            let output = frame(Vec::new());
            let files = visible_text(&output, "Files").expect("Files pane");
            let line = visible_text(&output, "1").expect("line-number gutter");
            let outline = visible_text(&output, "Outline").expect("Outline pane");
            let status = visible_text(&output, "Ln 1, Col 1").expect("cursor status");
            for label in [
                "File",
                "Edit",
                "Search",
                "View",
                "Tools",
                "Language",
                "Run",
                "Help",
                "Connected: untitled",
                "Tab Size: 4",
                "UTF-8",
                "Stata (do-file)",
            ] {
                assert!(visible_text(&output, label).is_some(), "{width}: {label}");
            }
            assert!(files.right() < line.left());
            assert!(line.right() < outline.left());
            assert!(line.bottom() < status.top());
            let heading = format!("{}  1. Setup", icons::CARET_RIGHT);
            let pos = visible_text(&output, &heading)
                .expect("outline heading")
                .center();
            let click = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let _ = frame(vec![
                egui::Event::PointerMoved(pos),
                click(true),
                click(false),
            ]);
            let output = frame(Vec::new());
            assert!(visible_text(&output, "Ln 61, Col 1").is_some());
            assert!(visible_text(&output, "61").is_some());
        }
    }
}
