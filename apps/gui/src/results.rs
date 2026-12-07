use eframe::egui::{text::LayoutJob, Color32, FontId, TextFormat};

use crate::theme;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum LineKind {
    Plain,
    Echo,
    Error,
    TableHeader,
    TableRow,
}

fn is_number(token: &str) -> bool {
    let token = token.trim_matches(|c: char| c == '(' || c == ')' || c == '%');
    token.chars().any(|c| c.is_ascii_digit()) && token.parse::<f64>().is_ok()
}

fn is_error_code(line: &str) -> bool {
    line.starts_with("r(") && line.trim_end().ends_with(");")
}

pub fn classify(line: &str) -> LineKind {
    if line == "." || line.starts_with(". ") {
        return LineKind::Echo;
    }
    if is_error_code(line) {
        return LineKind::Error;
    }
    let Some((_, right)) = line.split_once('|') else {
        return LineKind::Plain;
    };
    if right.split_whitespace().any(is_number) {
        LineKind::TableRow
    } else if right.trim().is_empty() || right.trim_start().starts_with(['-', '+']) {
        LineKind::Plain
    } else {
        LineKind::TableHeader
    }
}

pub fn classify_all(text: &str) -> Vec<LineKind> {
    let lines: Vec<&str> = text.lines().collect();
    let mut kinds: Vec<LineKind> = lines.iter().map(|l| classify(l)).collect();
    for i in 1..kinds.len() {
        if kinds[i] == LineKind::Error
            && kinds[i - 1] == LineKind::Plain
            && !lines[i - 1].is_empty()
        {
            kinds[i - 1] = LineKind::Error;
        }
    }
    kinds
}

fn format(color: Color32) -> TextFormat {
    TextFormat::simple(FontId::monospace(theme::RESULTS_FONT_SIZE), color)
}

pub fn layout(text: &str) -> LayoutJob {
    let mut job = LayoutJob::default();
    let kinds = classify_all(text);
    for (line, kind) in text.split_inclusive('\n').zip(kinds) {
        match kind {
            LineKind::Echo => {
                let command = &line[1..];
                let leading = command.len() - command.trim_start().len();
                let end = command[leading..]
                    .find(char::is_whitespace)
                    .map_or(command.len(), |end| leading + end);
                job.append(">", 0.0, format(theme::PROMPT));
                job.append(&command[..end], 0.0, format(theme::COMMAND));
                job.append(&command[end..], 0.0, format(theme::TEXT));
            }
            LineKind::Error => job.append(line, 0.0, format(theme::ERROR)),
            LineKind::TableHeader => job.append(line, 0.0, format(theme::TABLE_HEADER)),
            LineKind::TableRow => {
                let columns = line.find('|').map_or(0, |separator| separator + 1);
                job.append(&line[..columns], 0.0, format(theme::TABLE_HEADER));
                job.append(&line[columns..], 0.0, format(theme::TABLE_NUMBER));
            }
            LineKind::Plain => job.append(line, 0.0, format(theme::TEXT)),
        }
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_lines() {
        assert_eq!(classify(". regress y x"), LineKind::Echo);
        assert_eq!(classify("."), LineKind::Echo);
        assert_eq!(classify("r(199);"), LineKind::Error);
        assert_eq!(
            classify("    Variable |  Obs   Mean"),
            LineKind::TableHeader
        );
        assert_eq!(classify("         x |   10   2.5"), LineKind::TableRow);
        assert_eq!(classify("-----------+-----------"), LineKind::Plain);
        assert_eq!(classify("hello world"), LineKind::Plain);
        assert_eq!(classify(""), LineKind::Plain);
    }

    #[test]
    fn error_message_line_before_code_is_error() {
        let kinds = classify_all(". foo\nunrecognized command: foo\nr(199);\n\n");
        assert_eq!(
            kinds,
            [
                LineKind::Echo,
                LineKind::Error,
                LineKind::Error,
                LineKind::Plain
            ]
        );
    }

    #[test]
    fn layout_changes_only_the_visible_echo_prompt() {
        let text = ". regress y x\n  x |  1.5\n\nr(1);\n";
        let job = layout(text);
        assert_eq!(job.text, "> regress y x\n  x |  1.5\n\nr(1);\n");
        assert_eq!(job.sections[0].format.color, theme::PROMPT);
        assert_eq!(job.sections[1].format.color, theme::COMMAND);
        assert_eq!(job.sections[2].format.color, theme::TEXT);
        assert_eq!(job.sections[3].format.color, theme::TABLE_HEADER);
        assert_eq!(job.sections[4].format.color, theme::TABLE_NUMBER);
    }
}
