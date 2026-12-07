use eframe::egui::{self, text::LayoutJob, Color32, FontId, TextFormat};

use crate::highlight::{highlight, Kind};
use crate::{shell::Shell, theme};

#[derive(Default)]
pub struct Editor {
    pub text: String,
    pub path: String,
    pub status: String,
    cursor: Option<(usize, usize)>,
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
        Kind::Plain => theme::TEXT,
        Kind::Command => theme::COMMAND,
        Kind::Comment => theme::COMMENT,
        Kind::Text => theme::STRING,
        Kind::Macro => theme::MACRO,
        Kind::Number => theme::TABLE_NUMBER,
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
    pub fn new_file(&mut self) {
        *self = Self::default();
    }

    pub fn pick(&mut self, shell: &mut Shell) {
        let picked = rfd::FileDialog::new()
            .add_filter("do-files", &["do", "ado"])
            .add_filter("all files", &["*"])
            .pick_file();
        if let Some(path) = picked {
            self.open(path.display().to_string(), shell);
        }
    }

    fn open(&mut self, path: String, shell: &mut Shell) {
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                self.status = format!("opened {path}");
                self.path = path;
                self.text = text;
                self.cursor = None;
            }
            Err(error) => {
                self.status = format!("cannot open {path}: {error}");
                shell.report_error(&self.status);
            }
        }
    }

    pub fn save(&mut self, shell: &mut Shell) {
        if self.path.is_empty() {
            self.save_as(shell);
        } else {
            self.write_file(self.path.clone(), shell);
        }
    }

    pub fn save_as(&mut self, shell: &mut Shell) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("do-files", &["do"])
            .set_file_name(self.file_name())
            .save_file()
        {
            self.write_file(path.display().to_string(), shell);
        }
    }

    fn write_file(&mut self, path: String, shell: &mut Shell) {
        match std::fs::write(&path, &self.text) {
            Ok(()) => {
                self.status = format!("saved {path}");
                self.path = path;
            }
            Err(error) => {
                self.status = format!("cannot save {path}: {error}");
                shell.report_error(&self.status);
            }
        }
    }

    pub fn show_code(&mut self, ui: &mut egui::Ui, shell: &Shell) {
        let mut layouter = |ui: &egui::Ui, text: &str, _wrap: f32| {
            ui.fonts(|fonts| fonts.layout_job(layout_job(text, shell)))
        };
        let output = egui::TextEdit::multiline(&mut self.text)
            .code_editor()
            .desired_rows(1)
            .min_size(ui.available_size())
            .desired_width(f32::INFINITY)
            .layouter(&mut layouter)
            .show(ui);
        if let Some(range) = output.cursor_range {
            self.cursor = Some((range.primary.ccursor.index, range.secondary.ccursor.index));
        }
    }

    pub fn run_selection(&self, shell: &mut Shell) {
        let code = selected_or_current_line(&self.text, self.cursor);
        shell.run_do("selection", &code);
    }

    pub fn file_name(&self) -> &str {
        std::path::Path::new(&self.path)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Untitled.do")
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
        let mut editor = Editor::default();
        editor.open("/no/such/file.do".into(), &mut shell);
        assert!(shell.results.contains("cannot open /no/such/file.do"));
        assert_eq!(shell.last_error, Some(editor.status));
    }

    #[test]
    fn run_selection_records_only_the_selected_command() {
        let mut shell = Shell::default();
        let editor = Editor {
            text: "display 1\ndisplay 2\ndisplay 3".into(),
            cursor: Some((10, 19)),
            ..Editor::default()
        };

        editor.run_selection(&mut shell);

        assert_eq!(shell.history.len(), 1);
        assert_eq!(shell.history[0].command, "display 2");
        assert_eq!(shell.history[0].rc, 0);
        assert!(shell.results.contains(". display 2\n2\n"));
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
