mod editor;
mod highlight;
mod host;
mod shell;

use editor::Editor;
use eframe::egui;
use shell::Shell;

#[derive(Default)]
struct App {
    shell: Shell,
    input: String,
    editor: Editor,
    show_editor: bool,
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::SidePanel::left("review").show(ctx, |ui| {
            ui.heading("Review");
            egui::ScrollArea::vertical().show(ui, |ui| {
                let mut picked = None;
                for line in &self.shell.history {
                    if ui.selectable_label(false, line).clicked() {
                        picked = Some(line.clone());
                    }
                }
                if let Some(line) = picked {
                    self.input = line;
                }
            });
        });
        egui::SidePanel::right("variables").show(ctx, |ui| {
            ui.heading("Variables");
            egui::ScrollArea::vertical().show(ui, |ui| {
                for v in self.shell.variables() {
                    ui.label(format!(
                        "{} {} {} {}",
                        v.name, v.storage_type, v.format, v.label
                    ));
                }
            });
        });
        egui::TopBottomPanel::bottom("command").show(ctx, |ui| {
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.input)
                    .desired_width(f32::INFINITY)
                    .hint_text("Command"),
            );
            let submitted = response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if submitted {
                let line = std::mem::take(&mut self.input);
                self.shell.run(&line);
                response.request_focus();
            }
        });
        if self.show_editor {
            egui::TopBottomPanel::top("editor")
                .resizable(true)
                .min_height(200.0)
                .show(ctx, |ui| self.editor.show(ui, &mut self.shell));
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.checkbox(&mut self.show_editor, "Do-file editor");
            egui::ScrollArea::vertical()
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.add(egui::Label::new(
                        egui::RichText::new(&self.shell.results).monospace(),
                    ));
                });
        });
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "opendo",
        eframe::NativeOptions::default(),
        Box::new(|_| Ok(Box::<App>::default())),
    )
}
