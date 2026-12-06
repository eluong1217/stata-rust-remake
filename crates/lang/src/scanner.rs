use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delimiter {
    Newline,
    Semicolon,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalLine {
    pub text: String,
    pub start_line: usize,
    pub end_line: usize,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LineError {
    #[error("unterminated /* comment starting on line {line}")]
    UnterminatedBlockComment { line: usize },
}

pub fn logical_lines(source: &str) -> Result<Vec<LogicalLine>, LineError> {
    let mut scanner = Scanner::new();
    for (index, line) in source.lines().enumerate() {
        scanner.scan_line(index + 1, line);
    }
    scanner.finish()
}

struct Scanner {
    delimiter: Delimiter,
    text: String,
    start_line: Option<usize>,
    block_comment_line: Option<usize>,
    compound_depth: usize,
    in_quote: bool,
    star_comment: bool,
    continued: bool,
    last_line: usize,
    output: Vec<LogicalLine>,
}

enum Step {
    Advance(usize),
    EndOfLine,
}

impl Scanner {
    fn new() -> Self {
        Scanner {
            delimiter: Delimiter::Newline,
            text: String::new(),
            start_line: None,
            block_comment_line: None,
            compound_depth: 0,
            in_quote: false,
            star_comment: false,
            continued: false,
            last_line: 0,
            output: Vec::new(),
        }
    }

    fn scan_line(&mut self, number: usize, line: &str) {
        self.last_line = number;
        self.continued = false;
        if self.at_command_start() {
            if let Some(delimiter) = parse_delimit(line) {
                self.delimiter = delimiter;
                return;
            }
        }
        let in_literal = self.in_quote || self.compound_depth > 0;
        let skip_indent = !in_literal && self.block_comment_line.is_none();
        let chars: Vec<char> = if skip_indent && !self.text.is_empty() {
            line.trim_start().chars().collect()
        } else {
            line.chars().collect()
        };
        let mut index = 0;
        while index < chars.len() {
            match self.scan_char(number, &chars, index) {
                Step::Advance(count) => index += count,
                Step::EndOfLine => break,
            }
        }
        self.end_line(number);
    }

    fn at_command_start(&self) -> bool {
        self.block_comment_line.is_none()
            && !self.star_comment
            && self.compound_depth == 0
            && self.text.trim().is_empty()
    }

    fn scan_char(&mut self, number: usize, chars: &[char], index: usize) -> Step {
        let current = chars[index];
        let next = chars.get(index + 1).copied();
        if self.block_comment_line.is_some() {
            if current == '*' && next == Some('/') {
                self.block_comment_line = None;
                self.text.push(' ');
                return Step::Advance(2);
            }
            return Step::Advance(1);
        }
        if self.star_comment {
            if self.delimiter == Delimiter::Semicolon && current == ';' {
                self.star_comment = false;
            }
            return Step::Advance(1);
        }
        if self.compound_depth > 0 {
            return self.scan_compound(number, current, next);
        }
        if self.in_quote {
            self.push(number, current);
            if current == '"' {
                self.in_quote = false;
            }
            return Step::Advance(1);
        }
        self.scan_code(number, chars, index)
    }

    fn scan_compound(&mut self, number: usize, current: char, next: Option<char>) -> Step {
        self.push(number, current);
        if current == '"' && next == Some('\'') {
            self.push(number, '\'');
            self.compound_depth -= 1;
            return Step::Advance(2);
        }
        if current == '`' && next == Some('"') {
            self.push(number, '"');
            self.compound_depth += 1;
            return Step::Advance(2);
        }
        Step::Advance(1)
    }

    fn scan_code(&mut self, number: usize, chars: &[char], index: usize) -> Step {
        let current = chars[index];
        let next = chars.get(index + 1).copied();
        let after_blank = index == 0 || chars[index - 1].is_whitespace();
        match current {
            '`' if next == Some('"') => {
                self.push(number, '`');
                self.push(number, '"');
                self.compound_depth = 1;
                Step::Advance(2)
            }
            '"' => {
                self.push(number, '"');
                self.in_quote = true;
                Step::Advance(1)
            }
            '/' if next == Some('*') => {
                self.block_comment_line = Some(number);
                Step::Advance(2)
            }
            '/' if next == Some('/') && after_blank => {
                self.continued = chars.get(index + 2) == Some(&'/');
                Step::EndOfLine
            }
            '*' if self.text.trim().is_empty() => {
                self.star_comment = true;
                Step::Advance(1)
            }
            ';' if self.delimiter == Delimiter::Semicolon => {
                self.emit(number);
                Step::Advance(1)
            }
            _ => {
                self.push(number, current);
                Step::Advance(1)
            }
        }
    }

    fn push(&mut self, number: usize, character: char) {
        if self.start_line.is_none() && !character.is_whitespace() {
            self.start_line = Some(number);
        }
        self.text.push(character);
    }

    fn end_line(&mut self, number: usize) {
        self.in_quote = false;
        if self.delimiter == Delimiter::Newline {
            self.star_comment = false;
            if !self.continued && self.block_comment_line.is_none() && self.compound_depth == 0 {
                self.emit(number);
                return;
            }
        }
        if !self.text.trim().is_empty() {
            self.text.truncate(self.text.trim_end().len());
            self.text.push(' ');
        }
    }

    fn emit(&mut self, number: usize) {
        let text = self.text.trim().to_string();
        let start = self.start_line.take();
        self.text.clear();
        if let Some(start_line) = start {
            if !text.is_empty() {
                self.output.push(LogicalLine {
                    text,
                    start_line,
                    end_line: number,
                });
            }
        }
    }

    fn finish(mut self) -> Result<Vec<LogicalLine>, LineError> {
        if let Some(line) = self.block_comment_line {
            return Err(LineError::UnterminatedBlockComment { line });
        }
        let last = self.last_line;
        self.emit(last);
        Ok(self.output)
    }
}

fn parse_delimit(line: &str) -> Option<Delimiter> {
    let mut words = line.split_whitespace();
    let command = words.next()?.strip_prefix('#')?;
    if command.is_empty() || !"delimit".starts_with(command) {
        return None;
    }
    match words.next() {
        Some(";") => Some(Delimiter::Semicolon),
        Some("cr") => Some(Delimiter::Newline),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Row = (usize, usize, String);

    fn texts(source: &str) -> Vec<Row> {
        logical_lines(source)
            .unwrap_or_default()
            .into_iter()
            .map(|l| (l.start_line, l.end_line, l.text))
            .collect()
    }

    fn row(start: usize, end: usize, text: &str) -> Row {
        (start, end, text.to_string())
    }

    #[test]
    fn plain_lines_keep_numbers() {
        assert_eq!(
            texts("sysuse auto\n\nsummarize price\n"),
            vec![row(1, 1, "sysuse auto"), row(3, 3, "summarize price")]
        );
    }

    #[test]
    fn star_comment_lines_are_dropped() {
        assert_eq!(
            texts("* note\n   * indented\ndisplay 1\n"),
            vec![row(3, 3, "display 1")]
        );
    }

    #[test]
    fn star_inside_command_is_not_a_comment() {
        assert_eq!(texts("display 2 * 3\n"), vec![row(1, 1, "display 2 * 3")]);
    }

    #[test]
    fn double_slash_comments() {
        assert_eq!(
            texts("// whole\ndisplay 1 // trailing\n"),
            vec![row(2, 2, "display 1")]
        );
    }

    #[test]
    fn double_slash_needs_leading_blank() {
        assert_eq!(texts("display 6//2\n"), vec![row(1, 1, "display 6//2")]);
    }

    #[test]
    fn slashes_inside_strings_are_kept() {
        assert_eq!(
            texts("display \"http://x.org\" // c\n"),
            vec![row(1, 1, "display \"http://x.org\"")]
        );
        assert_eq!(
            texts("display `\"a // b \"c\" /* d\"' // e\n"),
            vec![row(1, 1, "display `\"a // b \"c\" /* d\"'")]
        );
    }

    #[test]
    fn block_comment_inline() {
        assert_eq!(texts("display /* x */ 1\n"), vec![row(1, 1, "display   1")]);
    }

    #[test]
    fn block_comment_spans_lines_and_joins() {
        assert_eq!(
            texts("display 1 /* a\nb\nc */ + 2\ndisplay 3\n"),
            vec![row(1, 3, "display 1   + 2"), row(4, 4, "display 3")]
        );
    }

    #[test]
    fn block_comment_hides_line_comment_markers() {
        assert_eq!(
            texts("display 1 /* // */ + 1\n"),
            vec![row(1, 1, "display 1   + 1")]
        );
    }

    #[test]
    fn unterminated_block_comment_is_an_error() {
        assert_eq!(
            logical_lines("display 1\n/* never closed\n"),
            Err(LineError::UnterminatedBlockComment { line: 2 })
        );
    }

    #[test]
    fn triple_slash_joins_lines() {
        assert_eq!(
            texts("regress y ///\n    x1 x2 /// more\n    x3\ndisplay 1\n"),
            vec![row(1, 3, "regress y x1 x2 x3"), row(4, 4, "display 1")]
        );
    }

    #[test]
    fn delimit_semicolon_joins_until_semicolon() {
        let source =
            "#delimit ;\nregress y\n  x1 x2;\ndisplay 1; display 2;\n#delimit cr\ndisplay 3\n";
        assert_eq!(
            texts(source),
            vec![
                row(2, 3, "regress y x1 x2"),
                row(4, 4, "display 1"),
                row(4, 4, "display 2"),
                row(6, 6, "display 3"),
            ]
        );
    }

    #[test]
    fn delimit_abbreviation_and_trailing_comment() {
        assert_eq!(
            texts("#d ; // switch\ndisplay 1;\n"),
            vec![row(2, 2, "display 1")]
        );
    }

    #[test]
    fn semicolon_inside_string_does_not_end_command() {
        assert_eq!(
            texts("#delimit ;\ndisplay \"a;b\";\n"),
            vec![row(2, 2, "display \"a;b\"")]
        );
    }

    #[test]
    fn crlf_endings() {
        assert_eq!(
            texts("display 1\r\n* c\r\ndisplay 2\r\n"),
            vec![row(1, 1, "display 1"), row(3, 3, "display 2")]
        );
    }

    #[test]
    fn missing_final_newline() {
        assert_eq!(texts("display 1"), vec![row(1, 1, "display 1")]);
    }

    #[test]
    fn corpus_cases_scan_cleanly() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
        let entries = std::fs::read_dir(dir).map(|d| d.flatten().collect::<Vec<_>>());
        let entries = entries.unwrap_or_default();
        let mut checked = 0;
        for entry in entries {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("do") {
                let source = std::fs::read_to_string(&path).unwrap_or_default();
                assert!(logical_lines(&source).is_ok(), "{}", path.display());
                checked += 1;
            }
        }
        assert!(checked > 0);
    }
}
