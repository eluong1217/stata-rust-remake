use thiserror::Error;

use crate::parser::{compound_quote_end, quote_end};

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Number(f64),
    Missing(Option<char>),
    Text(String),
    Variable(String),
    ObservationNumber,
    ObservationCount,
    Subscript {
        name: String,
        index: Box<Expr>,
    },
    Call {
        name: String,
        arguments: Vec<Expr>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Negate,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Or,
    And,
    Equal,
    NotEqual,
    Greater,
    Less,
    GreaterEqual,
    LessEqual,
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("column {column}: {kind}")]
pub struct ExprError {
    pub column: usize,
    pub kind: ExprErrorKind,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ExprErrorKind {
    #[error("unmatched quote")]
    UnmatchedQuote,
    #[error("unexpected character {0}")]
    UnexpectedCharacter(char),
    #[error("invalid number {0}")]
    InvalidNumber(String),
    #[error("unexpected {0}")]
    UnexpectedToken(String),
    #[error("unexpected end of expression")]
    UnexpectedEnd,
}

pub fn parse_expression(text: &str) -> Result<Expr, ExprError> {
    let tokens = lex(text)?;
    let mut parser = ExprParser {
        tokens,
        pos: 0,
        end_column: text.chars().count() + 1,
    };
    let expr = parser.binary(0)?;
    match parser.peek() {
        Some(token) => Err(parser.unexpected(token)),
        None => Ok(expr),
    }
}

#[derive(Debug, Clone, PartialEq)]
enum TokenKind {
    Number(f64),
    Missing(Option<char>),
    Text(String),
    Name(String),
    Symbol(&'static str),
}

#[derive(Debug, Clone)]
struct Token {
    kind: TokenKind,
    text: String,
    column: usize,
}

const SYMBOLS: [&str; 20] = [
    "==", "!=", "~=", ">=", "<=", "|", "&", ">", "<", "+", "-", "*", "/", "^", "!", "~", "(", ")",
    "[", "]",
];

fn lex(text: &str) -> Result<Vec<Token>, ExprError> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut pos = 0;
    while pos < chars.len() {
        if chars[pos].is_whitespace() {
            pos += 1;
            continue;
        }
        let (kind, end) = lex_token(&chars, pos).map_err(|(at, kind)| ExprError {
            column: at + 1,
            kind,
        })?;
        tokens.push(Token {
            kind,
            text: chars[pos..end].iter().collect(),
            column: pos + 1,
        });
        pos = end;
    }
    Ok(tokens)
}

type LexResult = Result<(TokenKind, usize), (usize, ExprErrorKind)>;

fn lex_token(chars: &[char], pos: usize) -> LexResult {
    let next = chars.get(pos + 1).copied();
    match chars[pos] {
        '"' => {
            let end = quote_end(chars, pos).map_err(|_| unmatched_quote(pos))?;
            Ok((TokenKind::Text(collect(chars, pos + 1, end - 1)), end))
        }
        '`' if next == Some('"') => {
            let end = compound_quote_end(chars, pos).map_err(|_| unmatched_quote(pos))?;
            Ok((TokenKind::Text(collect(chars, pos + 2, end - 2)), end))
        }
        c if c.is_ascii_digit() || (c == '.' && next.is_some_and(|n| n.is_ascii_digit())) => {
            lex_number(chars, pos)
        }
        '.' => Ok(lex_missing(chars, pos)),
        c if c.is_alphabetic() || c == '_' => {
            let end = run_end(chars, pos, is_name_char);
            Ok((TokenKind::Name(collect(chars, pos, end)), end))
        }
        ',' => Ok((TokenKind::Symbol(","), pos + 1)),
        c => lex_symbol(chars, pos).ok_or((pos, ExprErrorKind::UnexpectedCharacter(c))),
    }
}

fn unmatched_quote(pos: usize) -> (usize, ExprErrorKind) {
    (pos, ExprErrorKind::UnmatchedQuote)
}

fn lex_number(chars: &[char], pos: usize) -> LexResult {
    let mut end = run_end(chars, pos, |c| c.is_ascii_digit() || c == '.');
    if matches!(chars.get(end), Some('e' | 'E')) {
        let sign = usize::from(matches!(chars.get(end + 1), Some('+' | '-')));
        if chars.get(end + 1 + sign).is_some_and(char::is_ascii_digit) {
            end = run_end(chars, end + 1 + sign, |c| c.is_ascii_digit());
        }
    }
    let text = collect(chars, pos, end);
    match text.parse::<f64>() {
        Ok(value) => Ok((TokenKind::Number(value), end)),
        Err(_) => Err((pos, ExprErrorKind::InvalidNumber(text))),
    }
}

fn lex_missing(chars: &[char], pos: usize) -> (TokenKind, usize) {
    let letter = chars.get(pos + 1).copied();
    let after = chars.get(pos + 2).copied();
    match letter {
        Some(c) if c.is_ascii_lowercase() && !after.is_some_and(is_name_char) => {
            (TokenKind::Missing(Some(c)), pos + 2)
        }
        _ => (TokenKind::Missing(None), pos + 1),
    }
}

fn lex_symbol(chars: &[char], pos: usize) -> Option<(TokenKind, usize)> {
    SYMBOLS.iter().find_map(|symbol| {
        let len = symbol.len();
        let matches = chars
            .get(pos..pos + len)
            .is_some_and(|s| s.iter().copied().eq(symbol.chars()));
        matches.then_some((TokenKind::Symbol(symbol), pos + len))
    })
}

fn run_end(chars: &[char], start: usize, keep: impl Fn(char) -> bool) -> usize {
    (start..chars.len())
        .find(|&i| !keep(chars[i]))
        .unwrap_or(chars.len())
}

fn collect(chars: &[char], start: usize, end: usize) -> String {
    chars[start..end].iter().collect()
}

fn is_name_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

const LEVELS: [&[(&str, BinaryOp)]; 6] = [
    &[("|", BinaryOp::Or)],
    &[("&", BinaryOp::And)],
    &[("==", BinaryOp::Equal)],
    &[
        ("!=", BinaryOp::NotEqual),
        ("~=", BinaryOp::NotEqual),
        (">", BinaryOp::Greater),
        ("<", BinaryOp::Less),
        (">=", BinaryOp::GreaterEqual),
        ("<=", BinaryOp::LessEqual),
    ],
    &[("+", BinaryOp::Add), ("-", BinaryOp::Subtract)],
    &[("*", BinaryOp::Multiply), ("/", BinaryOp::Divide)],
];

struct ExprParser {
    tokens: Vec<Token>,
    pos: usize,
    end_column: usize,
}

impl ExprParser {
    fn binary(&mut self, level: usize) -> Result<Expr, ExprError> {
        let Some(operators) = LEVELS.get(level) else {
            return self.negation();
        };
        let mut left = self.binary(level + 1)?;
        while let Some(op) = self.symbol_op(operators) {
            self.pos += 1;
            let right = self.binary(level + 1)?;
            left = binary(op, left, right);
        }
        Ok(left)
    }

    fn negation(&mut self) -> Result<Expr, ExprError> {
        if self.eat("-") {
            return Ok(unary(UnaryOp::Negate, self.negation()?));
        }
        self.power()
    }

    fn power(&mut self) -> Result<Expr, ExprError> {
        let mut left = self.prefixed()?;
        while self.eat("^") {
            let right = self.prefixed()?;
            left = binary(BinaryOp::Power, left, right);
        }
        Ok(left)
    }

    fn prefixed(&mut self) -> Result<Expr, ExprError> {
        if self.eat("!") || self.eat("~") {
            return Ok(unary(UnaryOp::Not, self.prefixed()?));
        }
        if self.eat("-") {
            return Ok(unary(UnaryOp::Negate, self.prefixed()?));
        }
        self.primary()
    }

    fn primary(&mut self) -> Result<Expr, ExprError> {
        let token = self.next()?;
        match token.kind {
            TokenKind::Number(value) => Ok(Expr::Number(value)),
            TokenKind::Missing(letter) => Ok(Expr::Missing(letter)),
            TokenKind::Text(text) => Ok(Expr::Text(text)),
            TokenKind::Name(name) => self.named(name),
            TokenKind::Symbol("(") => {
                let inner = self.binary(0)?;
                self.expect(")")?;
                Ok(inner)
            }
            _ => Err(self.unexpected(&token)),
        }
    }

    fn named(&mut self, name: String) -> Result<Expr, ExprError> {
        if self.eat("(") {
            let arguments = self.arguments()?;
            return Ok(Expr::Call { name, arguments });
        }
        if self.eat("[") {
            let index = Box::new(self.binary(0)?);
            self.expect("]")?;
            return Ok(Expr::Subscript { name, index });
        }
        Ok(match name.as_str() {
            "_n" => Expr::ObservationNumber,
            "_N" => Expr::ObservationCount,
            _ => Expr::Variable(name),
        })
    }

    fn arguments(&mut self) -> Result<Vec<Expr>, ExprError> {
        let mut arguments = Vec::new();
        if self.eat(")") {
            return Ok(arguments);
        }
        loop {
            arguments.push(self.binary(0)?);
            if self.eat(")") {
                return Ok(arguments);
            }
            self.expect(",")?;
        }
    }

    fn symbol_op(&self, operators: &[(&'static str, BinaryOp)]) -> Option<BinaryOp> {
        let token = self.peek()?;
        operators
            .iter()
            .find(|(symbol, _)| token.kind == TokenKind::Symbol(symbol))
            .map(|&(_, op)| op)
    }

    fn eat(&mut self, symbol: &'static str) -> bool {
        let found = self
            .peek()
            .is_some_and(|token| token.kind == TokenKind::Symbol(symbol));
        if found {
            self.pos += 1;
        }
        found
    }

    fn expect(&mut self, symbol: &'static str) -> Result<(), ExprError> {
        if self.eat(symbol) {
            return Ok(());
        }
        Err(match self.peek() {
            Some(token) => self.unexpected(token),
            None => self.end(),
        })
    }

    fn next(&mut self) -> Result<Token, ExprError> {
        let token = self.peek().cloned().ok_or_else(|| self.end())?;
        self.pos += 1;
        Ok(token)
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn unexpected(&self, token: &Token) -> ExprError {
        ExprError {
            column: token.column,
            kind: ExprErrorKind::UnexpectedToken(token.text.clone()),
        }
    }

    fn end(&self) -> ExprError {
        ExprError {
            column: self.end_column,
            kind: ExprErrorKind::UnexpectedEnd,
        }
    }
}

fn unary(op: UnaryOp, operand: Expr) -> Expr {
    Expr::Unary {
        op,
        operand: Box::new(operand),
    }
}

fn binary(op: BinaryOp, left: Expr, right: Expr) -> Expr {
    Expr::Binary {
        op,
        left: Box::new(left),
        right: Box::new(right),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Expr {
        let parsed = parse_expression(text);
        assert!(parsed.is_ok(), "{text}: {parsed:?}");
        parsed.unwrap_or(Expr::Missing(None))
    }

    fn failure(text: &str) -> (usize, ExprErrorKind) {
        match parse_expression(text) {
            Err(error) => (error.column, error.kind),
            Ok(expr) => panic!("{text} parsed as {expr:?}"),
        }
    }

    fn render(expr: &Expr) -> String {
        match expr {
            Expr::Number(value) => value.to_string(),
            Expr::Missing(None) => ".".to_string(),
            Expr::Missing(Some(letter)) => format!(".{letter}"),
            Expr::Text(text) => format!("{text:?}"),
            Expr::Variable(name) => name.clone(),
            Expr::ObservationNumber => "#n".to_string(),
            Expr::ObservationCount => "#N".to_string(),
            Expr::Subscript { name, index } => format!("{name}[{}]", render(index)),
            Expr::Call { name, arguments } => {
                let arguments: Vec<String> = arguments.iter().map(render).collect();
                format!("{name}({})", arguments.join(","))
            }
            Expr::Unary { op, operand } => {
                let symbol = match op {
                    UnaryOp::Negate => "-",
                    UnaryOp::Not => "!",
                };
                format!("({symbol}{})", render(operand))
            }
            Expr::Binary { op, left, right } => {
                format!("({} {op:?} {})", render(left), render(right))
            }
        }
    }

    fn shape(text: &str) -> String {
        render(&parse(text))
    }

    fn truth(value: bool) -> f64 {
        f64::from(u8::from(value))
    }

    fn evaluate(expr: &Expr) -> f64 {
        match expr {
            Expr::Number(value) => *value,
            Expr::Unary { op, operand } => {
                let value = evaluate(operand);
                match op {
                    UnaryOp::Negate => -value,
                    UnaryOp::Not => truth(value == 0.0),
                }
            }
            Expr::Binary { op, left, right } => {
                let (a, b) = (evaluate(left), evaluate(right));
                match op {
                    BinaryOp::Or => truth(a != 0.0 || b != 0.0),
                    BinaryOp::And => truth(a != 0.0 && b != 0.0),
                    BinaryOp::Equal => truth(a == b),
                    BinaryOp::NotEqual => truth(a != b),
                    BinaryOp::Greater => truth(a > b),
                    BinaryOp::Less => truth(a < b),
                    BinaryOp::GreaterEqual => truth(a >= b),
                    BinaryOp::LessEqual => truth(a <= b),
                    BinaryOp::Add => a + b,
                    BinaryOp::Subtract => a - b,
                    BinaryOp::Multiply => a * b,
                    BinaryOp::Divide => a / b,
                    BinaryOp::Power => a.powf(b),
                }
            }
            other => panic!("test evaluator cannot handle {other:?}"),
        }
    }

    fn value(text: &str) -> f64 {
        evaluate(&parse(text))
    }

    #[test]
    fn documented_operator_order() {
        assert_eq!(value("-2^2"), -4.0);
        assert_eq!(value("2^-2"), 0.25);
        assert_eq!(value("2^3^2"), 64.0);
        assert_eq!(value("!0==2"), 0.0);
        assert_eq!(value("!5+1"), 1.0);
        assert_eq!(value("!2^0"), 1.0);
        assert_eq!(value("2==1<3"), 0.0);
        assert_eq!(value("1|0&0"), 1.0);
        assert_eq!(value("1+2*3^2"), 19.0);
        assert_eq!(value("1-2-3"), -4.0);
        assert_eq!(value("8/2/2"), 2.0);
        assert_eq!(value("2--3"), 5.0);
        assert_eq!(value("2*-3"), -6.0);
    }

    #[test]
    fn tree_shapes() {
        assert_eq!(shape("-2^2"), "(-(2 Power 2))");
        assert_eq!(shape("!a==b"), "((!a) Equal b)");
        assert_eq!(shape("a~=b"), "(a NotEqual b)");
        assert_eq!(shape("~a"), "(!a)");
        assert_eq!(shape("a<=b>=c"), "((a LessEqual b) GreaterEqual c)");
        assert_eq!(shape("a & b | c & d"), "((a And b) Or (c And d))");
        assert_eq!(shape("(a | b) & c"), "((a Or b) And c)");
    }

    #[test]
    fn operands() {
        assert_eq!(shape("x[_n-1]"), "x[(#n Subtract 1)]");
        assert_eq!(shape("_N"), "#N");
        assert_eq!(shape("_b[mpg]"), "_b[mpg]");
        assert_eq!(shape("runiform()"), "runiform()");
        assert_eq!(
            shape("cond(x > 0, sqrt(x), .a)"),
            "cond((x Greater 0),sqrt(x),.a)"
        );
        assert_eq!(
            shape(".5 + 5. + 1.5e-3 + 2E+2"),
            "(((0.5 Add 5) Add 0.0015) Add 200)"
        );
        assert_eq!(shape(". == .z"), "(. Equal .z)");
        assert_eq!(
            shape("\"a, b\" + `\"say \"hi\"\"'"),
            "(\"a, b\" Add \"say \\\"hi\\\"\")"
        );
        assert_eq!(shape("`\"\"'"), "\"\"");
        assert_eq!(shape("é_1 + _pi"), "(é_1 Add _pi)");
    }

    #[test]
    fn positioned_errors() {
        let cases = [
            ("x = 1", 3, ExprErrorKind::UnexpectedCharacter('=')),
            ("\"abc", 1, ExprErrorKind::UnmatchedQuote),
            ("1 + `\"a\"", 5, ExprErrorKind::UnmatchedQuote),
            ("(1 + 2", 7, ExprErrorKind::UnexpectedEnd),
            ("1 +", 4, ExprErrorKind::UnexpectedEnd),
            ("", 1, ExprErrorKind::UnexpectedEnd),
            ("x[1", 4, ExprErrorKind::UnexpectedEnd),
            ("1 2", 3, ExprErrorKind::UnexpectedToken("2".to_string())),
            ("f(1,)", 5, ExprErrorKind::UnexpectedToken(")".to_string())),
            ("1)", 2, ExprErrorKind::UnexpectedToken(")".to_string())),
            ("1..2", 1, ExprErrorKind::InvalidNumber("1..2".to_string())),
            ("x $ y", 3, ExprErrorKind::UnexpectedCharacter('$')),
        ];
        for (text, column, kind) in cases {
            assert_eq!(failure(text), (column, kind), "{text}");
        }
    }

    #[test]
    fn corpus_precedence_cases() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
        let source = std::fs::read_to_string(root.join("expr_precedence.do")).unwrap_or_default();
        let expected =
            std::fs::read_to_string(root.join("expr_precedence.out")).unwrap_or_default();
        let actual: Vec<f64> = source
            .lines()
            .filter_map(|line| line.strip_prefix("display "))
            .map(value)
            .collect();
        assert!(actual.len() > 15);
        if expected.starts_with("NEEDS_STATA_OUTPUT") {
            return;
        }
        let expected: Vec<f64> = expected
            .lines()
            .map(|line| line.trim().parse().unwrap_or(f64::NAN))
            .collect();
        assert_eq!(actual.len(), expected.len());
        for (index, (a, e)) in actual.iter().zip(&expected).enumerate() {
            let close = (a - e).abs() <= 1e-7 * e.abs().max(1.0);
            assert!(close, "line {}: {a} vs {e}", index + 1);
        }
    }
}
