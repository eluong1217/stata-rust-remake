use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Prefix {
    By {
        varlist: String,
        sort: bool,
        options: Vec<CommandOption>,
    },
    Quietly,
    Noisily,
    Capture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeightKind {
    Frequency,
    Analytic,
    Probability,
    Importance,
    Unspecified,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Weight {
    pub kind: WeightKind,
    pub exp: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOption {
    pub name: String,
    pub argument: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Command {
    pub prefixes: Vec<Prefix>,
    pub name: String,
    pub arguments: String,
    pub exp: Option<String>,
    pub if_exp: Option<String>,
    pub in_range: Option<String>,
    pub weight: Option<Weight>,
    pub options: Vec<CommandOption>,
    pub raw: String,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("line {line}, column {column}: {kind}")]
pub struct ParseError {
    pub line: usize,
    pub column: usize,
    pub kind: ParseErrorKind,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ParseErrorKind {
    #[error("unmatched quote")]
    UnmatchedQuote,
    #[error("unmatched parenthesis or bracket")]
    UnmatchedBracket,
    #[error("command name expected")]
    MissingCommand,
    #[error("by prefix requires a colon")]
    MissingColon,
    #[error("{0} requires a value")]
    EmptyClause(&'static str),
    #[error("{0} specified more than once")]
    DuplicateClause(&'static str),
    #[error("invalid option {0}")]
    InvalidOption(String),
    #[error("unexpected text {0}")]
    UnexpectedText(String),
}

pub fn parse_command(text: &str, line: usize) -> Result<Command, ParseError> {
    if let Some(rest) = text.trim_start().strip_prefix("syntax") {
        if rest.is_empty() || rest.starts_with(char::is_whitespace) {
            return Ok(Command {
                name: "syntax".to_string(),
                arguments: rest.trim().to_string(),
                raw: text.to_string(),
                ..Command::default()
            });
        }
    }
    let chars: Vec<char> = text.chars().collect();
    let to_error = |(index, kind): (usize, ParseErrorKind)| ParseError {
        line,
        column: index + 1,
        kind,
    };
    let nesting = Nesting::scan(&chars).map_err(to_error)?;
    let parser = Parser {
        chars: &chars,
        nesting,
    };
    parser.command().map_err(to_error)
}

pub(crate) type Failure = (usize, ParseErrorKind);

struct Nesting {
    top_level: Vec<bool>,
    partner: Vec<Option<usize>>,
}

impl Nesting {
    fn scan(chars: &[char]) -> Result<Self, Failure> {
        let mut nesting = Nesting {
            top_level: vec![false; chars.len()],
            partner: vec![None; chars.len()],
        };
        let mut open: Vec<usize> = Vec::new();
        let mut pos = 0;
        while pos < chars.len() {
            let at_top = open.is_empty();
            match chars[pos] {
                '`' if chars.get(pos + 1) == Some(&'"') => pos = compound_quote_end(chars, pos)?,
                '"' => pos = quote_end(chars, pos)?,
                '(' | '[' => {
                    nesting.top_level[pos] = at_top;
                    open.push(pos);
                    pos += 1;
                }
                ')' | ']' => {
                    match open.pop() {
                        Some(start) if closes(chars[start], chars[pos]) => {
                            nesting.partner[start] = Some(pos);
                        }
                        _ => return Err((pos, ParseErrorKind::UnmatchedBracket)),
                    }
                    pos += 1;
                }
                _ => {
                    nesting.top_level[pos] = at_top;
                    pos += 1;
                }
            }
        }
        match open.last() {
            Some(&start) => Err((start, ParseErrorKind::UnmatchedBracket)),
            None => Ok(nesting),
        }
    }
}

fn closes(opener: char, closer: char) -> bool {
    matches!((opener, closer), ('(', ')') | ('[', ']'))
}

pub(crate) fn quote_end(chars: &[char], start: usize) -> Result<usize, Failure> {
    chars[start + 1..]
        .iter()
        .position(|c| *c == '"')
        .map(|offset| start + offset + 2)
        .ok_or((start, ParseErrorKind::UnmatchedQuote))
}

pub(crate) fn compound_quote_end(chars: &[char], start: usize) -> Result<usize, Failure> {
    let mut depth = 0usize;
    let mut pos = start;
    while pos + 1 < chars.len() {
        match (chars[pos], chars[pos + 1]) {
            ('`', '"') => depth += 1,
            ('"', '\'') => depth -= 1,
            _ => {
                pos += 1;
                continue;
            }
        }
        pos += 2;
        if depth == 0 {
            return Ok(pos);
        }
    }
    Err((start, ParseErrorKind::UnmatchedQuote))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    Arguments,
    Exp,
    If,
    In,
    AfterWeight,
    Options,
}

struct Parser<'a> {
    chars: &'a [char],
    nesting: Nesting,
}

impl Parser<'_> {
    fn command(&self) -> Result<Command, Failure> {
        let mut command = Command::default();
        let pos = self.prefixes(&mut command.prefixes)?;
        let name_end = self.name_end(pos);
        if name_end == pos {
            return Err((pos, ParseErrorKind::MissingCommand));
        }
        command.name = self.text(pos, name_end);
        command.raw = self.text(name_end, self.chars.len());
        if !has_free_syntax(&command.name) {
            self.clauses(name_end, &mut command)?;
        }
        Ok(command)
    }

    fn prefixes(&self, prefixes: &mut Vec<Prefix>) -> Result<usize, Failure> {
        let mut pos = self.skip_blanks(0);
        loop {
            let word_end = self.word_end(pos);
            let word = self.text(pos, word_end);
            let separated = matches!(self.chars.get(word_end), None | Some(':'))
                || self.chars[word_end].is_whitespace();
            let (prefix, prefix_end) = match prefix_kind(&word).filter(|_| separated) {
                Some(PrefixKind::By { sort }) => self.by_prefix(pos, word_end, sort)?,
                Some(PrefixKind::Simple(prefix)) => (prefix, word_end),
                None => return Ok(pos),
            };
            prefixes.push(prefix);
            pos = self.skip_blanks(prefix_end);
            if self.chars.get(pos) == Some(&':') {
                pos = self.skip_blanks(pos + 1);
            }
        }
    }

    fn by_prefix(&self, start: usize, body: usize, sort: bool) -> Result<(Prefix, usize), Failure> {
        let colon = self
            .find_top(body, self.chars.len(), |c| c == ':')
            .ok_or((start, ParseErrorKind::MissingColon))?;
        let comma = self.find_top(body, colon, |c| c == ',');
        let varlist = self.text(body, comma.unwrap_or(colon));
        if varlist.is_empty() {
            return Err((start, ParseErrorKind::EmptyClause("by")));
        }
        let options = match comma {
            Some(comma) => self.options(comma + 1, colon)?,
            None => Vec::new(),
        };
        let prefix = Prefix::By {
            varlist,
            sort,
            options,
        };
        Ok((prefix, colon))
    }

    fn clauses(&self, from: usize, command: &mut Command) -> Result<(), Failure> {
        let mut section = Section::Arguments;
        let mut start = from;
        let mut pos = from;
        while pos < self.chars.len() && section != Section::Options {
            if !self.nesting.top_level[pos] {
                pos += 1;
                continue;
            }
            if let Some((weight, close)) = self.weight_at(pos)? {
                self.store(command, section, start, pos)?;
                if command.weight.replace(weight).is_some() {
                    return Err((pos, ParseErrorKind::DuplicateClause("weight")));
                }
                section = Section::AfterWeight;
                start = close + 1;
                pos = start;
                continue;
            }
            match self.boundary_at(pos, section) {
                Some((next, body)) => {
                    self.store(command, section, start, pos)?;
                    section = next;
                    start = body;
                    pos = body;
                }
                None => pos += 1,
            }
        }
        self.store(command, section, start, self.chars.len())
    }

    fn boundary_at(&self, pos: usize, section: Section) -> Option<(Section, usize)> {
        match self.chars[pos] {
            ',' => Some((Section::Options, pos + 1)),
            '=' if section == Section::Arguments && self.is_assignment(pos) => {
                Some((Section::Exp, pos + 1))
            }
            _ if self.keyword_at(pos, "if") => Some((Section::If, pos + 2)),
            _ if self.keyword_at(pos, "in") => Some((Section::In, pos + 2)),
            _ => None,
        }
    }

    fn store(
        &self,
        command: &mut Command,
        section: Section,
        start: usize,
        end: usize,
    ) -> Result<(), Failure> {
        let body = self.text(start, end);
        let clause = match section {
            Section::Arguments => {
                command.arguments = body;
                return Ok(());
            }
            Section::Options => {
                command.options = self.options(start, end)?;
                return Ok(());
            }
            Section::AfterWeight if body.is_empty() => return Ok(()),
            Section::AfterWeight => {
                let at = self.skip_blanks(start);
                return Err((at, ParseErrorKind::UnexpectedText(body)));
            }
            Section::Exp => (&mut command.exp, "="),
            Section::If => (&mut command.if_exp, "if"),
            Section::In => (&mut command.in_range, "in"),
        };
        let keyword_at = start.saturating_sub(clause.1.len());
        if body.is_empty() {
            return Err((keyword_at, ParseErrorKind::EmptyClause(clause.1)));
        }
        if clause.0.replace(body).is_some() {
            return Err((keyword_at, ParseErrorKind::DuplicateClause(clause.1)));
        }
        Ok(())
    }

    fn weight_at(&self, pos: usize) -> Result<Option<(Weight, usize)>, Failure> {
        if self.chars[pos] != '[' {
            return Ok(None);
        }
        let Some(close) = self.nesting.partner[pos] else {
            return Ok(None);
        };
        let Some(equals) = (pos + 1..close).find(|&i| self.chars[i] == '=') else {
            return Ok(None);
        };
        let Some(kind) = weight_kind(&self.text(pos + 1, equals)) else {
            return Ok(None);
        };
        let exp = self.text(equals + 1, close);
        if exp.is_empty() {
            return Err((pos, ParseErrorKind::EmptyClause("weight")));
        }
        Ok(Some((Weight { kind, exp }, close)))
    }

    fn options(&self, start: usize, end: usize) -> Result<Vec<CommandOption>, Failure> {
        let mut options = Vec::new();
        let mut pos = self.skip_blanks(start);
        while pos < end {
            let name_end = self.word_end(pos);
            let mut next = name_end;
            let mut argument = None;
            if self.chars.get(name_end) == Some(&'(') {
                if let Some(close) = self.nesting.partner[name_end] {
                    argument = Some(self.text(name_end + 1, close));
                    next = close + 1;
                }
            }
            let ends_cleanly = next >= end || self.chars[next].is_whitespace();
            if name_end == pos || !ends_cleanly {
                let token_end = (next..end)
                    .find(|&i| self.chars[i].is_whitespace())
                    .unwrap_or(end);
                return Err((
                    pos,
                    ParseErrorKind::InvalidOption(self.text(pos, token_end)),
                ));
            }
            options.push(CommandOption {
                name: self.text(pos, name_end),
                argument,
            });
            pos = self.skip_blanks(next);
        }
        Ok(options)
    }

    fn is_assignment(&self, pos: usize) -> bool {
        let before = pos.checked_sub(1).map(|i| self.chars[i]);
        let after = self.chars.get(pos + 1).copied();
        !matches!(before, Some('=' | '!' | '<' | '>' | '~')) && after != Some('=')
    }

    fn keyword_at(&self, pos: usize, keyword: &str) -> bool {
        let starts_word = pos == 0 || self.chars[pos - 1].is_whitespace();
        let end = pos + keyword.len();
        starts_word
            && self.word_end(pos) == end
            && self.chars[pos..end].iter().copied().eq(keyword.chars())
    }

    fn find_top(&self, start: usize, end: usize, wanted: impl Fn(char) -> bool) -> Option<usize> {
        (start..end).find(|&i| self.nesting.top_level[i] && wanted(self.chars[i]))
    }

    fn name_end(&self, start: usize) -> usize {
        (start..self.chars.len())
            .find(|&i| self.chars[i].is_whitespace() || ",\"=[(".contains(self.chars[i]))
            .unwrap_or(self.chars.len())
    }

    fn word_end(&self, start: usize) -> usize {
        (start..self.chars.len())
            .find(|&i| !is_name_char(self.chars[i]))
            .unwrap_or(self.chars.len())
    }

    fn skip_blanks(&self, start: usize) -> usize {
        (start..self.chars.len())
            .find(|&i| !self.chars[i].is_whitespace())
            .unwrap_or(self.chars.len())
    }

    fn text(&self, start: usize, end: usize) -> String {
        let end = end.min(self.chars.len());
        let start = start.min(end);
        self.chars[start..end]
            .iter()
            .collect::<String>()
            .trim()
            .to_string()
    }
}

pub(crate) enum PrefixKind {
    By { sort: bool },
    Simple(Prefix),
}

fn abbreviates(word: &str, full: &str, minimum: usize) -> bool {
    word.len() >= minimum && full.starts_with(word)
}

fn has_free_syntax(name: &str) -> bool {
    const FREE_SYNTAX: [(&str, usize); 9] = [
        ("local", 3),
        ("global", 2),
        ("display", 2),
        ("foreach", 7),
        ("forvalues", 4),
        ("while", 5),
        ("if", 2),
        ("else", 4),
        ("eststo", 6),
    ];
    FREE_SYNTAX
        .iter()
        .any(|&(full, minimum)| abbreviates(name, full, minimum))
}

pub(crate) fn prefix_kind(word: &str) -> Option<PrefixKind> {
    let abbreviates = |full: &str, minimum: usize| abbreviates(word, full, minimum);
    if word == "by" {
        Some(PrefixKind::By { sort: false })
    } else if abbreviates("bysort", 3) {
        Some(PrefixKind::By { sort: true })
    } else if abbreviates("quietly", 3) {
        Some(PrefixKind::Simple(Prefix::Quietly))
    } else if abbreviates("noisily", 1) {
        Some(PrefixKind::Simple(Prefix::Noisily))
    } else if abbreviates("capture", 3) {
        Some(PrefixKind::Simple(Prefix::Capture))
    } else {
        None
    }
}

fn weight_kind(keyword: &str) -> Option<WeightKind> {
    match keyword {
        "fweight" | "fw" => Some(WeightKind::Frequency),
        "aweight" | "aw" => Some(WeightKind::Analytic),
        "pweight" | "pw" => Some(WeightKind::Probability),
        "iweight" | "iw" => Some(WeightKind::Importance),
        "weight" => Some(WeightKind::Unspecified),
        _ => None,
    }
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Command {
        let parsed = parse_command(text, 1);
        assert!(parsed.is_ok(), "{text}: {parsed:?}");
        parsed.unwrap_or_default()
    }

    fn failure(text: &str) -> (usize, ParseErrorKind) {
        match parse_command(text, 7) {
            Err(error) => {
                assert_eq!(error.line, 7);
                (error.column, error.kind)
            }
            Ok(command) => panic!("{text} parsed as {command:?}"),
        }
    }

    fn option(name: &str, argument: Option<&str>) -> CommandOption {
        CommandOption {
            name: name.to_string(),
            argument: argument.map(str::to_string),
        }
    }

    fn some(text: &str) -> Option<String> {
        Some(text.to_string())
    }

    #[test]
    fn full_standard_syntax() {
        let command =
            parse("regress price mpg weight if foreign == 1 in 1/50 [aw=pop], robust level(90)");
        assert_eq!(command.name, "regress");
        assert_eq!(command.arguments, "price mpg weight");
        assert_eq!(command.exp, None);
        assert_eq!(command.if_exp, some("foreign == 1"));
        assert_eq!(command.in_range, some("1/50"));
        assert_eq!(
            command.weight,
            Some(Weight {
                kind: WeightKind::Analytic,
                exp: "pop".to_string()
            })
        );
        assert_eq!(
            command.options,
            vec![option("robust", None), option("level", Some("90"))]
        );
    }

    #[test]
    fn assignment_expression() {
        let command = parse("generate y = x[_n-1] + (z != 2) if x >= 3");
        assert_eq!(command.arguments, "y");
        assert_eq!(command.exp, some("x[_n-1] + (z != 2)"));
        assert_eq!(command.if_exp, some("x >= 3"));
        assert_eq!(command.weight, None);
        let tight = parse("gen y=x==1");
        assert_eq!((tight.name.as_str(), tight.exp), ("gen", some("x==1")));
    }

    #[test]
    fn delimiters_inside_quotes_and_parens_are_ignored() {
        let command =
            parse("replace s = \"a, if b in c\" if inlist(x, 1, 2), title(`\"x, \"y\"\"')");
        assert_eq!(command.exp, some("\"a, if b in c\""));
        assert_eq!(command.if_exp, some("inlist(x, 1, 2)"));
        assert_eq!(
            command.options,
            vec![option("title", Some("`\"x, \"y\"\"'"))]
        );
    }

    #[test]
    fn clauses_in_either_order() {
        let command = parse("list in 1/5 if x > 0");
        assert_eq!(command.in_range, some("1/5"));
        assert_eq!(command.if_exp, some("x > 0"));
        assert!(command.arguments.is_empty());
    }

    #[test]
    fn keywords_need_word_boundaries() {
        let command = parse("list inc ifx if income > 0");
        assert_eq!(command.arguments, "inc ifx");
        assert_eq!(command.if_exp, some("income > 0"));
    }

    #[test]
    fn weight_kinds() {
        let kinds = [
            ("fw", WeightKind::Frequency),
            ("fweight", WeightKind::Frequency),
            ("aweight", WeightKind::Analytic),
            ("pw", WeightKind::Probability),
            ("iweight", WeightKind::Importance),
            ("weight", WeightKind::Unspecified),
        ];
        for (keyword, kind) in kinds {
            let command = parse(&format!("summarize x [{keyword} = w*2]"));
            let expected = Weight {
                kind,
                exp: "w*2".to_string(),
            };
            assert_eq!(command.weight, Some(expected), "{keyword}");
        }
    }

    #[test]
    fn prefixes_stack() {
        let command =
            parse("capture noisily quietly: by foreign rep78 (mpg), sort: summarize price");
        let by = Prefix::By {
            varlist: "foreign rep78 (mpg)".to_string(),
            sort: false,
            options: vec![option("sort", None)],
        };
        assert_eq!(
            command.prefixes,
            vec![Prefix::Capture, Prefix::Noisily, Prefix::Quietly, by]
        );
        assert_eq!(command.name, "summarize");
        assert_eq!(command.arguments, "price");
    }

    #[test]
    fn prefix_abbreviations() {
        let command = parse("cap qui n bys id: gen n = _n");
        let by = Prefix::By {
            varlist: "id".to_string(),
            sort: true,
            options: Vec::new(),
        };
        assert_eq!(
            command.prefixes,
            vec![Prefix::Capture, Prefix::Quietly, Prefix::Noisily, by]
        );
        assert_eq!(command.arguments, "n");
        assert_eq!(command.exp, some("_n"));
    }

    #[test]
    fn prefix_words_inside_longer_names_are_commands() {
        assert!(parse("byte").prefixes.is_empty());
        assert!(parse("notes x").prefixes.is_empty());
        assert_eq!(parse("quietly{").name, "quietly{");
    }

    #[test]
    fn raw_text_after_name_is_kept() {
        let command = parse("display in red \"hi\"");
        assert_eq!(command.raw, "in red \"hi\"");
        assert_eq!(command.in_range, None);
        let command = parse("quietly foreach v in a b in c {");
        assert_eq!(command.prefixes, vec![Prefix::Quietly]);
        assert_eq!(command.raw, "v in a b in c {");
        assert_eq!(parse("loc in : list b in a").raw, "in : list b in a");
        let command = parse("list, nolabel");
        assert_eq!((command.name.as_str(), command.options.len()), ("list", 1));
    }

    #[test]
    fn positioned_errors() {
        let cases = [
            ("display \"abc", 9, ParseErrorKind::UnmatchedQuote),
            ("display `\"a\"", 9, ParseErrorKind::UnmatchedQuote),
            ("gen y = (x", 9, ParseErrorKind::UnmatchedBracket),
            ("gen y = x)", 10, ParseErrorKind::UnmatchedBracket),
            ("gen y = x[1)", 12, ParseErrorKind::UnmatchedBracket),
            ("quietly", 8, ParseErrorKind::MissingCommand),
            ("by foreign summarize", 1, ParseErrorKind::MissingColon),
            ("by : list", 1, ParseErrorKind::EmptyClause("by")),
            ("list if", 6, ParseErrorKind::EmptyClause("if")),
            ("gen y =", 7, ParseErrorKind::EmptyClause("=")),
            ("sum x [fw= ]", 7, ParseErrorKind::EmptyClause("weight")),
            ("list in 1 in 2", 11, ParseErrorKind::DuplicateClause("in")),
            (
                "sum x [fw=a] [aw=b]",
                14,
                ParseErrorKind::DuplicateClause("weight"),
            ),
            (
                "sum x [fw=a] y",
                14,
                ParseErrorKind::UnexpectedText("y".to_string()),
            ),
            (
                "list, sep(1)x ok",
                7,
                ParseErrorKind::InvalidOption("sep(1)x".to_string()),
            ),
            (
                "list, a, b",
                7,
                ParseErrorKind::InvalidOption("a,".to_string()),
            ),
        ];
        for (text, column, kind) in cases {
            assert_eq!(failure(text), (column, kind), "{text}");
        }
    }

    #[test]
    fn error_message_names_position() {
        let error = parse_command("list if", 3).err();
        assert_eq!(
            error.map(|e| e.to_string()),
            some("line 3, column 6: if requires a value")
        );
    }

    fn corpus_files() -> Vec<std::path::PathBuf> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let lang_cases = std::fs::read_dir(root.join("tests/corpus"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|e| e == "do"));
        let oracle_cases = std::fs::read_dir(root.join("../../tests/corpus"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path().join("case.do"))
            .filter(|path| path.is_file());
        lang_cases.chain(oracle_cases).collect()
    }

    #[test]
    fn corpus_lines_parse() {
        let files = corpus_files();
        assert!(files.len() > 6);
        for path in files {
            let source = std::fs::read_to_string(&path).unwrap_or_default();
            let lines = crate::logical_lines(&source).unwrap_or_default();
            assert!(!lines.is_empty(), "{}", path.display());
            for line in lines {
                let parsed = parse_command(&line.text, line.start_line);
                assert!(parsed.is_ok(), "{}: {parsed:?}", path.display());
            }
        }
    }
}
