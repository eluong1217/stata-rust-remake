use std::ops::Range;

use crate::highlight;

pub(super) fn byte_index(text: &str, character: usize) -> usize {
    text.char_indices()
        .nth(character)
        .map_or(text.len(), |(byte, _)| byte)
}

pub(super) fn character_range(text: &str, bytes: Range<usize>) -> Range<usize> {
    let start = text[..bytes.start].chars().count();
    start..start + text[bytes].chars().count()
}

fn line_start(text: &str, byte: usize) -> usize {
    text[..byte].rfind('\n').map_or(0, |newline| newline + 1)
}

pub(super) fn selected_or_current_line(text: &str, selection: Range<usize>) -> &str {
    if !selection.is_empty() {
        return &text[selection];
    }
    let start = line_start(text, selection.start);
    text[start..].split('\n').next().unwrap_or_default()
}

pub(super) fn cursor_position(text: &str, character: usize) -> (usize, usize) {
    let prefix = &text[..byte_index(text, character)];
    let line = prefix.bytes().filter(|&byte| byte == b'\n').count() + 1;
    let column = prefix[line_start(prefix, prefix.len())..].chars().count() + 1;
    (line, column)
}

pub(super) struct Heading<'a> {
    pub(super) label: &'a str,
    pub(super) character: usize,
}

pub(super) fn outline(text: &str) -> Vec<Heading<'_>> {
    let mut result = Vec::new();
    let mut character = 0;
    let mut in_block = false;
    for line in text.split_inclusive('\n') {
        if !in_block {
            if let Some(label) = heading_label(line) {
                result.push(Heading { label, character });
            }
        }
        if in_block || line.contains("/*") {
            highlight::highlight(line, &mut in_block, &|_| false);
        }
        character += line.chars().count();
    }
    result
}

fn heading_label(line: &str) -> Option<&str> {
    let line = line.trim();
    let label = line
        .strip_prefix("//")
        .or_else(|| line.strip_prefix('*'))?
        .trim();
    let (number, title) = label.split_once('.')?;
    (!number.is_empty()
        && number.bytes().all(|byte| byte.is_ascii_digit())
        && title.starts_with(char::is_whitespace)
        && !title.trim().is_empty())
    .then_some(label)
}

pub(super) fn find_next(text: &str, query: &str, after: usize) -> Option<Range<usize>> {
    if query.is_empty() {
        return None;
    }
    let start = text[after..]
        .find(query)
        .map(|start| after + start)
        .or_else(|| text.find(query))?;
    Some(start..start + query.len())
}

pub(super) fn replace_all(text: &str, query: &str, replacement: &str) -> Option<(String, usize)> {
    if query.is_empty() {
        return None;
    }
    let count = text.matches(query).count();
    (count > 0).then(|| (text.replace(query, replacement), count))
}

pub(super) fn toggle_comments(text: &str, selection: Range<usize>) -> (String, Range<usize>) {
    let first = line_start(text, selection.start);
    let last_byte = if selection.is_empty() {
        selection.end
    } else {
        selection.end - 1
    };
    let end = text.as_bytes()[last_byte..]
        .iter()
        .position(|&byte| byte == b'\n')
        .map_or(text.len(), |offset| last_byte + offset + 1);
    let lines = &text[first..end];
    let uncomment = lines
        .split_inclusive('\n')
        .map(str::trim_start)
        .filter(|line| !line.is_empty())
        .all(|line| line.starts_with("//") && !line.starts_with("///"));

    let mut updated = String::with_capacity(text.len());
    updated.push_str(&text[..first]);
    let mut adjusted = selection.clone();
    let mut offset = first;
    for line in lines.split_inclusive('\n') {
        let content = line.trim_start();
        if content.is_empty() {
            updated.push_str(line);
        } else {
            let indent = line.len() - content.len();
            let (remove, insert) = if uncomment {
                (if content.starts_with("// ") { 3 } else { 2 }, "")
            } else {
                (0, "// ")
            };
            updated.push_str(&line[..indent]);
            updated.push_str(insert);
            updated.push_str(&content[remove..]);
            let marker = offset + indent;
            adjusted.start = adjust_cursor(
                adjusted.start,
                selection.start,
                marker,
                remove,
                insert.len(),
            );
            adjusted.end = adjust_cursor(adjusted.end, selection.end, marker, remove, insert.len());
        }
        offset += line.len();
    }
    updated.push_str(&text[end..]);
    (updated, adjusted)
}

fn adjust_cursor(
    current: usize,
    original: usize,
    marker: usize,
    removed: usize,
    inserted: usize,
) -> usize {
    if original < marker {
        return current;
    }
    current - removed.min(original - marker) + inserted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_wins_else_current_line() {
        let text = "one\ntwo\nthree";
        assert_eq!(selected_or_current_line(text, 4..7), "two");
        assert_eq!(selected_or_current_line(text, 9..9), "three");
        assert_eq!(selected_or_current_line(text, 2..2), "one");
        assert_eq!(selected_or_current_line(text, 0..0), "one");
    }

    #[test]
    fn outline_uses_numbered_comment_headers_and_character_offsets() {
        let text = "display \"é\"\n  // 1. Setup\n/// 2. Continue\n/*\n// 3. Hidden\n*/\n* 4. Results\n// 5.\n";
        let headings = outline(text);
        assert_eq!(
            headings
                .iter()
                .map(|heading| heading.label)
                .collect::<Vec<_>>(),
            ["1. Setup", "4. Results"]
        );
        assert_eq!(cursor_position(text, headings[0].character), (2, 1));
        assert_eq!(cursor_position(text, headings[1].character), (7, 1));
    }

    #[test]
    fn toggle_preserves_indentation_line_endings_and_selection_boundary() {
        let text = "  café\r\n\té\r\n\r\nafter";
        let last = text.find("after").unwrap();
        let (commented, selection) = toggle_comments(text, 0..last);
        assert_eq!(commented, "  // café\r\n\t// é\r\n\r\nafter");
        assert_eq!(&commented[selection.end..], "after");
        let (restored, selection) = toggle_comments(&commented, selection);
        assert_eq!(restored, text);
        assert_eq!(selection, 0..last);
        assert_eq!(toggle_comments("/// continued", 0..0).0, "// /// continued");
        assert_eq!(
            toggle_comments("  // ready", 3..3),
            ("  ready".into(), 2..2)
        );
        assert_eq!(toggle_comments("", 0..0), (String::new(), 0..0));
        assert_eq!(toggle_comments("a\nb", 0..2).0, "// a\nb");
    }

    #[test]
    fn find_wraps_and_replace_is_literal_and_non_overlapping() {
        let text = "é e é";
        assert_eq!(find_next(text, "é", 2), Some(5..7));
        assert_eq!(find_next(text, "é", 7), Some(0..2));
        assert_eq!(find_next(text, "", 0), None);
        assert_eq!(find_next(text, "missing", 0), None);
        assert_eq!(replace_all(text, "é", "$1"), Some(("$1 e $1".into(), 2)));
        assert_eq!(replace_all("aaa", "aa", ""), Some(("a".into(), 1)));
        assert_eq!(replace_all(text, "", "x"), None);
    }
}
