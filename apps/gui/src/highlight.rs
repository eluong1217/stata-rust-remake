use std::ops::Range;

use eframe::egui::{text::LayoutJob, Color32, FontId, TextFormat};

use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Command,
    Comment,
    Text,
    Macro,
    Number,
}

const CONTROL_WORDS: [&str; 18] = [
    "if",
    "else",
    "foreach",
    "forvalues",
    "forval",
    "while",
    "local",
    "global",
    "program",
    "end",
    "quietly",
    "qui",
    "capture",
    "cap",
    "noisily",
    "set",
    "version",
    "exit",
];

pub fn highlight(
    text: &str,
    in_block: &mut bool,
    is_command: &dyn Fn(&str) -> bool,
) -> Vec<(Range<usize>, Kind)> {
    let mut spans = Vec::new();
    let mut i = 0;
    let mut first_word = true;
    while i < text.len() {
        let start = i;
        let rest = &text[i..];
        let kind = if *in_block {
            match rest.find("*/") {
                Some(end) => {
                    i += end + 2;
                    *in_block = false;
                }
                None => i = text.len(),
            }
            Kind::Comment
        } else if rest.starts_with("/*") {
            *in_block = true;
            i += 2;
            Kind::Comment
        } else if rest.starts_with("//") || (first_word && rest.starts_with('*')) {
            i = text.len();
            Kind::Comment
        } else if let Some(inner) = rest.strip_prefix('"') {
            i += 1 + inner.find('"').map_or(inner.len(), |end| end + 1);
            Kind::Text
        } else if rest.starts_with('`') || rest.starts_with('$') {
            i += macro_len(rest);
            Kind::Macro
        } else if rest.starts_with(|c: char| c.is_ascii_digit()) {
            i += rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.'))
                .unwrap_or(rest.len());
            Kind::Number
        } else if rest.starts_with(|c: char| c.is_alphabetic() || c == '_') {
            i += rest
                .find(|c: char| !(c.is_alphanumeric() || c == '_'))
                .unwrap_or(rest.len());
            let word = &text[start..i];
            if first_word && (CONTROL_WORDS.contains(&word) || is_command(word)) {
                Kind::Command
            } else {
                Kind::Plain
            }
        } else {
            i += rest.chars().next().map_or(1, char::len_utf8);
            Kind::Plain
        };
        if !text[start..i].trim().is_empty() {
            first_word = false;
        }
        spans.push((start..i, kind));
    }
    spans
}

pub fn layout(text: &str, font_size: f32, is_command: &dyn Fn(&str) -> bool) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut in_block = false;
    for line in text.split_inclusive('\n') {
        for (range, kind) in highlight(line, &mut in_block, is_command) {
            job.append(
                &line[range],
                0.0,
                TextFormat::simple(FontId::monospace(font_size), color(kind)),
            );
        }
    }
    job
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

fn macro_len(rest: &str) -> usize {
    match rest.find(|c: char| c == '\'' || c.is_whitespace()) {
        Some(end) if rest.as_bytes()[end] == b'\'' => end + 1,
        Some(end) => end.max(1),
        None => rest.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(line: &str, block: &mut bool) -> Vec<(String, Kind)> {
        highlight(line, block, &|w| w == "summarize")
            .into_iter()
            .map(|(range, kind)| (line[range].to_string(), kind))
            .filter(|(text, _)| !text.trim().is_empty())
            .collect()
    }

    #[test]
    fn classifies_tokens() {
        let mut block = false;
        let spans = kinds(r#"local n 3 "a b" `n' // note"#, &mut block);
        let found: Vec<Kind> = spans.iter().map(|(_, k)| *k).collect();
        assert_eq!(
            found,
            [
                Kind::Command,
                Kind::Plain,
                Kind::Number,
                Kind::Text,
                Kind::Macro,
                Kind::Comment
            ]
        );
    }

    #[test]
    fn star_comment_and_blocks_span_lines() {
        let mut block = false;
        assert_eq!(kinds("* hello", &mut block)[0].1, Kind::Comment);
        kinds("/* start", &mut block);
        assert!(block);
        assert_eq!(kinds("still */ summarize", &mut block)[0].1, Kind::Comment);
        assert!(!block);
    }

    #[test]
    fn command_layout_preserves_input_and_colors_tokens() {
        let source = "display 42 \"ok\"";
        let job = layout(source, theme::RESULTS_FONT_SIZE, &|word| word == "display");
        assert_eq!(job.text, source);
        let tokens: Vec<_> = job
            .sections
            .iter()
            .map(|section| (&job.text[section.byte_range.clone()], section.format.color))
            .filter(|(text, _)| !text.trim().is_empty())
            .collect();
        assert_eq!(
            tokens,
            [
                ("display", theme::COMMAND),
                ("42", theme::TABLE_NUMBER),
                ("\"ok\"", theme::STRING)
            ]
        );
    }

    #[test]
    fn registry_commands_are_marked_only_first() {
        let mut block = false;
        assert_eq!(kinds("summarize x", &mut block)[0].1, Kind::Command);
        assert_eq!(kinds("x summarize", &mut block)[1].1, Kind::Plain);
    }
}
