mod browser;
mod editor;
mod highlight;
mod panels;
mod portable;
mod results;
mod shell;
mod theme;
mod windows;

use eframe::egui;
use shell::{window_title, Shell};
use windows::{Editors, MainWindow};

#[derive(Default)]
struct App {
    shell: Shell,
    main: MainWindow,
    editors: Editors,
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|input| input.viewport().close_requested()) {
            return;
        }
        self.main.show(ctx, &mut self.shell, &mut self.editors);
        self.editors.show(ctx, &mut self.shell);
    }
}

fn main() -> eframe::Result {
    let _ = std::fs::create_dir_all(portable::current_settings_dir());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(theme::WINDOW_SIZE)
            .with_min_inner_size([640.0, 380.0])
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
