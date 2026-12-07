mod data;
mod dofile;
mod main;

use eframe::egui;

use crate::{editor::Editor, shell::Shell, theme};

use self::data::DataWindow;
pub(crate) use self::main::MainWindow;

#[derive(Default)]
pub(crate) struct Editors {
    dofile: Editor,
    dofile_window: dofile::DoFileWindow,
    data: DataWindow,
    dofile_view: EditorViewport,
    data_view: EditorViewport,
}

impl Editors {
    pub(crate) fn show(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        let history_len = shell.history.len();
        let results_len = shell.results.len();
        self.dofile_view
            .show(ctx, "do-file-editor", &dofile::title(&self.dofile), |ui| {
                self.dofile_window.show(ui, &mut self.dofile, shell)
            });
        let data_title = self.data.title(shell);
        self.data_view.show(ctx, "data-editor", &data_title, |ui| {
            self.data.show(ui, shell)
        });
        if shell.history.len() != history_len || shell.results.len() != results_len {
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    }
}

#[derive(Default)]
struct EditorViewport {
    open: bool,
    focus: bool,
}

impl EditorViewport {
    fn open(&mut self, ctx: &egui::Context) {
        self.open = true;
        self.focus = true;
        ctx.request_repaint();
    }

    fn close_if_requested(&mut self, viewport: &egui::ViewportInfo) -> bool {
        if !viewport.close_requested() {
            return false;
        }
        *self = Self::default();
        true
    }

    fn show(
        &mut self,
        ctx: &egui::Context,
        id: &str,
        title: &str,
        mut contents: impl FnMut(&mut egui::Ui),
    ) {
        if !self.open {
            return;
        }

        let id = egui::ViewportId::from_hash_of(id);
        let builder = egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size(theme::WINDOW_SIZE)
            .with_min_inner_size([640.0, 380.0]);
        ctx.show_viewport_immediate(id, builder, |ctx, class| {
            if class == egui::ViewportClass::Embedded {
                egui::Window::new(title)
                    .id(egui::Id::new(id))
                    .open(&mut self.open)
                    .default_size(theme::WINDOW_SIZE)
                    .show(ctx, &mut contents);
            } else if ctx.input(|input| self.close_if_requested(input.viewport())) {
                ctx.request_repaint_of(egui::ViewportId::ROOT);
            } else {
                if std::mem::take(&mut self.focus) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(theme::BACKGROUND))
                    .show(ctx, &mut contents);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::App;

    #[test]
    fn closing_an_editor_leaves_the_other_window_and_shell_running() {
        let ctx = eframe::egui::Context::default();
        let mut app = App::default();
        assert!(!app.editors.dofile_view.open);
        assert!(!app.editors.data_view.open);

        app.editors.dofile_view.open(&ctx);
        app.editors.data_view.open(&ctx);
        app.editors.dofile.active_mut().text = "display 42".into();
        assert!(!app
            .editors
            .dofile_view
            .close_if_requested(&eframe::egui::ViewportInfo::default()));
        let close = eframe::egui::ViewportInfo {
            events: vec![eframe::egui::ViewportEvent::Close],
            ..Default::default()
        };
        assert!(app.editors.dofile_view.close_if_requested(&close));

        assert!(!app.editors.dofile_view.open);
        assert!(!app.editors.dofile_view.focus);
        assert!(app.editors.data_view.open);
        app.main.input = "clear".into();
        app.main.run_input(&mut app.shell);
        assert_eq!(app.shell.history[0].rc, 0);

        app.editors.dofile_view.open(&ctx);
        assert!(app.editors.dofile_view.focus);
        assert!(app.editors.data_view.close_if_requested(&close));
        assert!(!app.editors.data_view.open);
        assert!(app.editors.dofile_view.open);
        assert_eq!(app.editors.dofile.active().text, "display 42");
    }

    #[test]
    fn command_line_runs_command_with_editor_visible() {
        let mut app = App::default();
        app.editors
            .dofile_view
            .open(&eframe::egui::Context::default());
        app.editors.dofile.active_mut().text = "frobnicate".into();
        app.main.input = "clear".into();
        app.main.run_input(&mut app.shell);
        assert_eq!(app.shell.history.len(), 1);
        assert_eq!(app.shell.history[0].command, "clear");
        assert_eq!(app.shell.history[0].rc, 0);
    }

    #[test]
    fn do_file_commands_reach_shared_results_history_and_dataset() {
        let mut app = App::default();
        app.main.input = "set obs 3".into();
        app.main.run_input(&mut app.shell);
        app.editors.dofile.active_mut().text =
            "generate x = 42\ncount\nfrobnicate\ndisplay 99".into();

        app.editors.dofile.run_file(&mut app.shell);

        assert!(app.shell.results.contains(". count\n"));
        assert!(app.shell.results.contains(". generate x = 42\n"));
        assert!(app.shell.results.contains("r(199);"));
        let history: Vec<_> = app
            .shell
            .history
            .iter()
            .map(|entry| (entry.command.as_str(), entry.rc))
            .collect();
        assert_eq!(
            history,
            [
                ("set obs 3", 0),
                ("generate x = 42", 0),
                ("count", 0),
                ("frobnicate", 199)
            ]
        );
        assert_eq!(app.shell.data().n_obs(), 3);
        assert_eq!(
            crate::browser::cell_text(app.shell.data(), 0, 2, true).trim(),
            "42"
        );
        app.main.input = "display x[3]".into();
        app.main.run_input(&mut app.shell);
        assert!(app.shell.results.contains(". display x[3]\n42\n"));
    }
}
