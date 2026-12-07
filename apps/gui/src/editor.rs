use eframe::egui::{self, text::LayoutJob, Color32, FontId, TextFormat};

use crate::highlight::{highlight, Kind};
use crate::shell::Shell;

#[derive(Default)]
pub struct Editor {
    pub text: String,
    pub path: String,
    pub status: String,
}

pub fn selected_or_current_line(text: &str, range: Option<(usize, usize)>) -> String {
    let chars: Vec<char> = text.chars().collect();
    let (start, end) = range.map_or((0, 0), |(a, b)| (a.min(b), a.max(b)));
    let (start, end) = (start.min(chars.len()), end.min(chars.len()));
    if start != end {
        return chars[start..end].iter().collect();
    }
    let line_start = chars[..start]
        .iter()
        .rposition(|c| *c == '\n')
        .map_or(0, |p| p + 1);
    let line_end = chars[start..]
        .iter()
        .position(|c| *c == '\n')
        .map_or(chars.len(), |p| start + p);
    chars[line_start..line_end].iter().collect()
}

fn color(kind: Kind) -> Color32 {
    match kind {
        Kind::Plain => Color32::LIGHT_GRAY,
        Kind::Command => Color32::from_rgb(86, 156, 214),
        Kind::Comment => Color32::from_rgb(106, 153, 85),
        Kind::Text => Color32::from_rgb(206, 145, 120),
        Kind::Macro => Color32::from_rgb(220, 220, 170),
        Kind::Number => Color32::from_rgb(181, 206, 168),
    }
}

fn layout_job(text: &str, shell: &Shell) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut in_block = false;
    for line in text.split_inclusive('\n') {
        for (range, kind) in highlight(line, &mut in_block, &|word| shell.is_command(word)) {
            job.append(
                &line[range],
                0.0,
                TextFormat::simple(FontId::monospace(13.0), color(kind)),
            );
        }
    }
    job
}

impl Editor {
    pub fn pick(&mut self, shell: &mut Shell) {
        let picked = rfd::FileDialog::new()
            .add_filter("do-files", &["do", "ado"])
            .add_filter("all files", &["*"])
            .pick_file();
        if let Some(path) = picked {
            self.path = path.display().to_string();
            self.open(shell);
        }
    }

    pub fn open(&mut self, shell: &mut Shell) {
        self.path = self.path.trim().trim_matches('"').to_string();
        match std::fs::read_to_string(&self.path) {
            Ok(text) => {
                self.text = text;
                self.status = format!("opened {}", self.path);
            }
            Err(error) => {
                self.status = format!("cannot open {}: {error}", self.path);
                shell.report_error(&self.status);
            }
        }
    }

    pub fn save(&mut self, shell: &mut Shell) {
        if self.path.trim().is_empty() {
            match rfd::FileDialog::new()
                .add_filter("do-files", &["do"])
                .save_file()
            {
                Some(path) => self.path = path.display().to_string(),
                None => return,
            }
        }
        match std::fs::write(&self.path, &self.text) {
            Ok(()) => self.status = format!("saved {}", self.path),
            Err(error) => {
                self.status = format!("cannot save {}: {error}", self.path);
                shell.report_error(&self.status);
            }
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, shell: &mut Shell) {
        let mut run_selection = false;
        let mut run_file = false;
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.path).hint_text("path.do"));
            if ui.button("Open...").clicked() {
                self.pick(shell);
            }
            if ui.button("Save").clicked() {
                self.save(shell);
            }
            run_selection = ui.button("Run selection").clicked();
            run_file = ui.button("Run file").clicked();
            ui.label(&self.status);
        });
        let mut layouter = |ui: &egui::Ui, text: &str, _wrap: f32| {
            ui.fonts(|fonts| fonts.layout_job(layout_job(text, shell)))
        };
        let output = egui::TextEdit::multiline(&mut self.text)
            .code_editor()
            .desired_width(f32::INFINITY)
            .layouter(&mut layouter)
            .show(ui);
        let range = output
            .cursor_range
            .map(|r| (r.primary.ccursor.index, r.secondary.ccursor.index));
        if run_selection {
            let code = selected_or_current_line(&self.text, range);
            shell.run_do("selection", &code);
        }
        if run_file {
            self.run_file(shell);
        }
    }

    pub fn run_file(&self, shell: &mut Shell) {
        let name = if self.path.is_empty() {
            "editor"
        } else {
            &self.path
        };
        shell.run_do(name, &self.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_failure_is_echoed_to_results() {
        let mut shell = Shell::default();
        let mut editor = Editor {
            path: "/no/such/file.do".into(),
            ..Editor::default()
        };
        editor.open(&mut shell);
        assert!(shell.results.contains("cannot open /no/such/file.do"));
        assert_eq!(shell.last_error, Some(editor.status));
    }

    #[test]
    fn selection_wins_else_current_line() {
        let text = "one\ntwo\nthree";
        assert_eq!(selected_or_current_line(text, Some((4, 7))), "two");
        assert_eq!(selected_or_current_line(text, Some((9, 9))), "three");
        assert_eq!(selected_or_current_line(text, Some((2, 2))), "one");
        assert_eq!(selected_or_current_line(text, None), "one");
    }
}
