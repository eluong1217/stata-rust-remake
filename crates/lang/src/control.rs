use crate::macros::{format_number, MacroError, MacroScope, MacroStore};
use crate::scanner::LogicalLine;
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ControlError {
    #[error("line {line}: invalid numlist: {text}")]
    InvalidNumlist { line: usize, text: String },
    #[error("line {line}: invalid syntax: {text}")]
    Syntax { line: usize, text: String },
    #[error("line {line}: unmatched }}")]
    UnmatchedBrace { line: usize },
    #[error("line {line}: missing }} for block")]
    MissingBrace { line: usize },
    #[error("line {line}: program definition has no end")]
    MissingEnd { line: usize },
    #[error("line {line}: else without matching if")]
    DanglingElse { line: usize },
    #[error("line {line}: {word} outside a loop")]
    OutsideLoop { line: usize, word: &'static str },
    #[error("line {line}: {source}")]
    Macro { line: usize, source: MacroError },
}

impl ControlError {
    pub fn rc(&self) -> i32 {
        match self {
            ControlError::InvalidNumlist { .. } => 121,
            ControlError::OutsideLoop { .. } => 133,
            _ => 198,
        }
    }

    pub fn line(&self) -> usize {
        match self {
            ControlError::InvalidNumlist { line, .. }
            | ControlError::Syntax { line, .. }
            | ControlError::UnmatchedBrace { line }
            | ControlError::MissingBrace { line }
            | ControlError::MissingEnd { line }
            | ControlError::DanglingElse { line }
            | ControlError::OutsideLoop { line, .. }
            | ControlError::Macro { line, .. } => *line,
        }
    }
}

fn host_error<E>(line: usize) -> impl FnOnce(E) -> RunError<E> {
    move |error| RunError::Host { line, error }
}

#[derive(Debug, Error)]
pub enum RunError<E> {
    #[error(transparent)]
    Control(#[from] ControlError),
    #[error("line {line}: host error")]
    Host { line: usize, error: E },
}

pub trait ControlHost {
    type Error;
    fn execute(&mut self, command: &str, macros: &mut MacroStore) -> Result<(), Self::Error>;
    fn condition(&mut self, expression: &str) -> Result<bool, Self::Error>;
    fn expand_varlist(&mut self, varlist: &str) -> Result<Vec<String>, Self::Error>;
    fn define_program(
        &mut self,
        _line: usize,
        _header: &str,
        _body: &[Node],
    ) -> Result<(), Self::Error> {
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Command {
        line: usize,
        text: String,
    },
    Foreach {
        line: usize,
        header: String,
        body: Vec<Node>,
    },
    Forvalues {
        line: usize,
        header: String,
        body: Vec<Node>,
    },
    While {
        line: usize,
        condition: String,
        body: Vec<Node>,
    },
    If {
        line: usize,
        condition: String,
        then: Vec<Node>,
        otherwise: Vec<Node>,
    },
    Program {
        line: usize,
        header: String,
        body: Vec<Node>,
    },
    Continue {
        line: usize,
    },
    Break {
        line: usize,
    },
}

pub fn parse_numlist(text: &str) -> Result<Vec<f64>, ControlError> {
    numlist(text, 0)
}

fn numlist(text: &str, line: usize) -> Result<Vec<f64>, ControlError> {
    let bad = || ControlError::InvalidNumlist {
        line,
        text: text.to_string(),
    };
    let num = |t: &str| t.parse::<f64>().map_err(|_| bad());
    let spaced = text
        .replace('(', " ( ")
        .replace(')', " ) ")
        .replace('/', " / ")
        .replace(':', " : ");
    let tokens: Vec<&str> = spaced.split_whitespace().collect();
    let at = |i: usize| tokens.get(i).copied().ok_or_else(bad);
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let first = num(tokens[i])?;
        let (step, end, used) = match tokens.get(i + 1).copied() {
            Some("/") => (1.0, num(at(i + 2)?)?, 3),
            Some("(") if tokens.get(i + 3) == Some(&")") => {
                (num(tokens[i + 2])?, num(at(i + 4)?)?, 5)
            }
            Some(_) if matches!(tokens.get(i + 2), Some(&"to") | Some(&":")) => {
                (num(tokens[i + 1])? - first, num(at(i + 3)?)?, 4)
            }
            _ => {
                out.push(first);
                i += 1;
                continue;
            }
        };
        push_range(&mut out, first, step, end).ok_or_else(bad)?;
        i += used;
    }
    Ok(out)
}

fn push_range(out: &mut Vec<f64>, start: f64, step: f64, end: f64) -> Option<()> {
    if step == 0.0 || !step.is_finite() || (end - start) * step < 0.0 {
        return None;
    }
    let count = ((end - start) / step + 1e-9).floor() as usize;
    out.extend((0..=count).map(|k| start + step * k as f64));
    Some(())
}

pub fn parse_program(lines: &[LogicalLine]) -> Result<Vec<Node>, ControlError> {
    let mut rows: Vec<(usize, String)> = lines
        .iter()
        .map(|l| (l.start_line, l.text.trim().to_string()))
        .collect();
    let mut pos = 0;
    let nodes = parse_nodes(&mut rows, &mut pos, false)?;
    match rows.get(pos) {
        Some((line, _)) => Err(ControlError::UnmatchedBrace { line: *line }),
        None => Ok(nodes),
    }
}

type Rows = Vec<(usize, String)>;

fn parse_nodes(rows: &mut Rows, pos: &mut usize, nested: bool) -> Result<Vec<Node>, ControlError> {
    let mut nodes = Vec::new();
    while *pos < rows.len() {
        if rows[*pos].1.starts_with('}') {
            if nested {
                return Ok(nodes);
            }
            return Err(ControlError::UnmatchedBrace { line: rows[*pos].0 });
        }
        if rows[*pos].1.is_empty() {
            *pos += 1;
            continue;
        }
        nodes.push(parse_statement(rows, pos)?);
    }
    Ok(nodes)
}

fn first_word(text: &str) -> &str {
    text.split(|c: char| c.is_whitespace() || c == '{')
        .next()
        .unwrap_or("")
}

fn parse_statement(rows: &mut Rows, pos: &mut usize) -> Result<Node, ControlError> {
    let (line, text) = rows[*pos].clone();
    let word = first_word(&text);
    let opens_block = text.ends_with('{');
    let header = text
        .strip_suffix('{')
        .map(|h| h[word.len().min(h.len())..].trim().to_string())
        .unwrap_or_default();
    match word {
        "continue" if text == word => {
            *pos += 1;
            Ok(Node::Continue { line })
        }
        "break" if text == word => {
            *pos += 1;
            Ok(Node::Break { line })
        }
        "else" => Err(ControlError::DanglingElse { line }),
        "input" if text != word => {
            let length = rows[*pos..]
                .iter()
                .position(|(_, row)| row == "end")
                .ok_or(ControlError::MissingEnd { line })?;
            let text = rows[*pos..*pos + length]
                .iter()
                .map(|(_, row)| row.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            *pos += length + 1;
            Ok(Node::Command { line, text })
        }
        "program" if defines_program(&text) => {
            *pos += 1;
            let body = parse_program_body(rows, pos, line)?;
            let header = text["program".len()..].trim().to_string();
            Ok(Node::Program { line, header, body })
        }
        "foreach" | "forvalues" | "while" | "if" if opens_block => {
            *pos += 1;
            let body = parse_block_body(rows, pos, line)?;
            Ok(match word {
                "foreach" => Node::Foreach { line, header, body },
                "forvalues" => Node::Forvalues { line, header, body },
                "while" => Node::While {
                    line,
                    condition: header,
                    body,
                },
                _ => Node::If {
                    line,
                    condition: header,
                    then: body,
                    otherwise: parse_else(rows, pos)?,
                },
            })
        }
        _ => {
            *pos += 1;
            Ok(Node::Command { line, text })
        }
    }
}

fn defines_program(text: &str) -> bool {
    let rest = text["program".len()..].trim_start();
    let word = first_word(rest);
    !rest.is_empty() && !matches!(word, "drop" | "dir" | "list")
}

fn parse_program_body(
    rows: &mut Rows,
    pos: &mut usize,
    line: usize,
) -> Result<Vec<Node>, ControlError> {
    let length = rows[*pos..]
        .iter()
        .position(|(_, text)| text == "end")
        .ok_or(ControlError::MissingEnd { line })?;
    let mut inner: Rows = rows[*pos..*pos + length].to_vec();
    *pos += length + 1;
    let mut start = 0;
    let body = parse_nodes(&mut inner, &mut start, false)?;
    match inner.get(start) {
        Some((line, _)) => Err(ControlError::UnmatchedBrace { line: *line }),
        None => Ok(body),
    }
}

fn parse_block_body(
    rows: &mut Rows,
    pos: &mut usize,
    line: usize,
) -> Result<Vec<Node>, ControlError> {
    let body = parse_nodes(rows, pos, true)?;
    let Some((_, closer)) = rows.get_mut(*pos) else {
        return Err(ControlError::MissingBrace { line });
    };
    let rest = closer[1..].trim().to_string();
    if rest.is_empty() {
        *pos += 1;
    } else {
        *closer = rest;
    }
    Ok(body)
}

fn parse_else(rows: &mut Rows, pos: &mut usize) -> Result<Vec<Node>, ControlError> {
    let Some((line, text)) = rows.get(*pos).cloned() else {
        return Ok(Vec::new());
    };
    if first_word(&text) != "else" {
        return Ok(Vec::new());
    }
    let rest = text["else".len()..].trim().to_string();
    if first_word(&rest) == "if" {
        rows[*pos].1 = rest;
        return Ok(vec![parse_statement(rows, pos)?]);
    }
    if rest != "{" {
        return Err(ControlError::Syntax { line, text });
    }
    *pos += 1;
    parse_block_body(rows, pos, line)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Flow {
    Normal,
    Continue,
    Break,
}

pub fn run_program<H: ControlHost>(
    nodes: &[Node],
    macros: &mut MacroStore,
    host: &mut H,
) -> Result<(), RunError<H::Error>> {
    run_nodes(nodes, macros, host, false).map(|_| ())
}

fn expand<E>(macros: &mut MacroStore, text: &str, line: usize) -> Result<String, RunError<E>> {
    macros
        .expand(text)
        .map_err(|source| ControlError::Macro { line, source }.into())
}

fn run_nodes<H: ControlHost>(
    nodes: &[Node],
    macros: &mut MacroStore,
    host: &mut H,
    in_loop: bool,
) -> Result<Flow, RunError<H::Error>> {
    for node in nodes {
        let flow = run_node(node, macros, host, in_loop)?;
        if flow != Flow::Normal {
            return Ok(flow);
        }
    }
    Ok(Flow::Normal)
}

fn run_node<H: ControlHost>(
    node: &Node,
    macros: &mut MacroStore,
    host: &mut H,
    in_loop: bool,
) -> Result<Flow, RunError<H::Error>> {
    match node {
        Node::Command { line, text } => {
            let expanded = expand(macros, text, *line)?;
            host.execute(&expanded, macros).map_err(host_error(*line))?;
            Ok(Flow::Normal)
        }
        Node::Continue { line } | Node::Break { line } if !in_loop => {
            let word = if matches!(node, Node::Break { .. }) {
                "break"
            } else {
                "continue"
            };
            Err(ControlError::OutsideLoop { line: *line, word }.into())
        }
        Node::Program { line, header, body } => {
            host.define_program(*line, header, body)
                .map_err(host_error(*line))?;
            Ok(Flow::Normal)
        }
        Node::Continue { .. } => Ok(Flow::Continue),
        Node::Break { .. } => Ok(Flow::Break),
        Node::If {
            line,
            condition,
            then,
            otherwise,
        } => {
            let expression = expand(macros, condition, *line)?;
            let taken = host.condition(&expression).map_err(host_error(*line))?;
            run_nodes(if taken { then } else { otherwise }, macros, host, in_loop)
        }
        Node::While {
            line,
            condition,
            body,
        } => {
            loop {
                let expression = expand(macros, condition, *line)?;
                if !host.condition(&expression).map_err(host_error(*line))? {
                    break;
                }
                if run_nodes(body, macros, host, true)? == Flow::Break {
                    break;
                }
            }
            Ok(Flow::Normal)
        }
        Node::Foreach { line, header, body } => {
            let header = expand(macros, header, *line)?;
            let (variable, items) = foreach_items(&header, *line, macros, host)?;
            run_loop(&variable, items, body, macros, host)
        }
        Node::Forvalues { line, header, body } => {
            let header = expand(macros, header, *line)?;
            let syntax = || ControlError::Syntax {
                line: *line,
                text: header.clone(),
            };
            let (variable, range) = header.split_once('=').ok_or_else(syntax)?;
            let items = numlist(range, *line)?
                .into_iter()
                .map(format_number)
                .collect();
            run_loop(variable.trim(), items, body, macros, host)
        }
    }
}

fn run_loop<H: ControlHost>(
    variable: &str,
    items: Vec<String>,
    body: &[Node],
    macros: &mut MacroStore,
    host: &mut H,
) -> Result<Flow, RunError<H::Error>> {
    for item in items {
        macros
            .set(MacroScope::Local, variable, &item)
            .map_err(|source| ControlError::Macro { line: 0, source })?;
        if run_nodes(body, macros, host, true)? == Flow::Break {
            break;
        }
    }
    Ok(Flow::Normal)
}

fn foreach_items<H: ControlHost>(
    header: &str,
    line: usize,
    macros: &MacroStore,
    host: &mut H,
) -> Result<(String, Vec<String>), RunError<H::Error>> {
    let syntax = || ControlError::Syntax {
        line,
        text: header.to_string(),
    };
    let (variable, rest) = split_word(header);
    let (kind, rest) = split_word(rest);
    let items = match kind {
        "in" => tokenize(rest),
        "of" => {
            let (list_type, rest) = split_word(rest);
            match list_type {
                "local" => tokenize(macros.get(MacroScope::Local, rest.trim()).unwrap_or("")),
                "global" => tokenize(macros.get(MacroScope::Global, rest.trim()).unwrap_or("")),
                "newlist" => tokenize(rest),
                "varlist" => host.expand_varlist(rest).map_err(host_error(line))?,
                "numlist" => numlist(rest, line)?
                    .into_iter()
                    .map(format_number)
                    .collect(),
                _ => return Err(syntax().into()),
            }
        }
        _ => return Err(syntax().into()),
    };
    if variable.is_empty() {
        return Err(syntax().into());
    }
    Ok((variable.to_string(), items))
}

pub(crate) fn split_word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    match text.find(char::is_whitespace) {
        Some(index) => (&text[..index], text[index..].trim_start()),
        None => (text, ""),
    }
}

pub(crate) fn tokenize(text: &str) -> Vec<String> {
    let mut items = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let quoted = rest
            .strip_prefix("`\"")
            .and_then(|r| r.split_once("\"'"))
            .or_else(|| rest.strip_prefix('"').and_then(|r| r.split_once('"')));
        let (item, tail) = quoted.unwrap_or_else(|| split_word(rest));
        items.push(item.to_string());
        rest = tail.trim_start();
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scanner::logical_lines;

    #[derive(Default)]
    struct Recorder {
        seen: Vec<String>,
    }

    impl ControlHost for Recorder {
        type Error = String;

        fn execute(&mut self, command: &str, macros: &mut MacroStore) -> Result<(), String> {
            if let Some(body) = command.strip_prefix("local ") {
                return macros
                    .define(MacroScope::Local, body)
                    .map_err(|e| e.to_string());
            }
            self.seen.push(command.to_string());
            Ok(())
        }

        fn condition(&mut self, expression: &str) -> Result<bool, String> {
            match expression.split_once('<') {
                Some((a, b)) => {
                    Ok(a.trim().parse::<i64>().unwrap_or(0) < b.trim().parse().unwrap_or(0))
                }
                None => Ok(expression.trim() != "0"),
            }
        }

        fn expand_varlist(&mut self, varlist: &str) -> Result<Vec<String>, String> {
            Ok(varlist
                .split_whitespace()
                .map(|v| format!("{v}1"))
                .collect())
        }
    }

    fn run(source: &str) -> Vec<String> {
        let nodes = parse_program(&logical_lines(source).unwrap()).unwrap();
        let mut host = Recorder::default();
        let mut macros = MacroStore::new();
        run_program(&nodes, &mut macros, &mut host).unwrap();
        host.seen
    }

    #[test]
    fn numlists() {
        assert_eq!(parse_numlist("1/4").unwrap(), [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(parse_numlist("10(-3)0").unwrap(), [10.0, 7.0, 4.0, 1.0]);
        assert_eq!(
            parse_numlist("1 3 to 9").unwrap(),
            [1.0, 3.0, 5.0, 7.0, 9.0]
        );
        assert_eq!(parse_numlist("5 4 : 2").unwrap(), [5.0, 4.0, 3.0, 2.0]);
        assert_eq!(
            parse_numlist("1 2.5 7/8 0(.5)1").unwrap(),
            [1.0, 2.5, 7.0, 8.0, 0.0, 0.5, 1.0]
        );
        assert_eq!(parse_numlist("0(.1).3").unwrap().len(), 4);
        assert!(parse_numlist("1 to").is_err());
        assert!(parse_numlist("5/1").is_err());
        assert!(parse_numlist("1(0)5").is_err());
        assert_eq!(parse_numlist("a").unwrap_err().rc(), 121);
    }

    #[test]
    fn foreach_forms() {
        let out = run("foreach x in a \"b c\" d {\ndisplay `x'\n}");
        assert_eq!(out, ["display a", "display b c", "display d"]);
        let out = run("local L p q\nforeach x of local L {\ndisplay `x'\n}");
        assert_eq!(out, ["display p", "display q"]);
        let out = run("foreach x of varlist a b {\ndisplay `x'\n}");
        assert_eq!(out, ["display a1", "display b1"]);
        let out = run("foreach x of numlist 1 3/4 {\ndisplay `x'\n}");
        assert_eq!(out, ["display 1", "display 3", "display 4"]);
    }

    #[test]
    fn forvalues_while_nested() {
        let out = run("forvalues i = 1/2 {\nforvalues j = 1(1)2 {\ndisplay `i'`j'\n}\n}");
        assert_eq!(
            out,
            ["display 11", "display 12", "display 21", "display 22"]
        );
        let out = run("local i 0\nwhile `i' < 3 {\nlocal ++i\ndisplay `i'\n}");
        assert_eq!(out, ["display 1", "display 2", "display 3"]);
    }

    #[test]
    fn if_else_chain() {
        let src = "forvalues i = 1/3 {\nif `i' < 2 {\ndisplay small\n}\nelse if `i' < 3 {\ndisplay mid\n}\nelse {\ndisplay big\n}\n}";
        assert_eq!(run(src), ["display small", "display mid", "display big"]);
        let src = "if 0 {\ndisplay a\n} else {\ndisplay b\n}";
        assert_eq!(run(src), ["display b"]);
    }

    #[test]
    fn input_block_becomes_one_command() {
        let out = run("input x y\n1 2\n. 3\nend\ndisplay done");
        assert_eq!(out, ["input x y\n1 2\n. 3", "display done"]);
    }

    #[test]
    fn continue_and_break() {
        let src = "forvalues i = 1/5 {\nif `i' < 2 {\ncontinue\n}\nif 3 < `i' {\nbreak\n}\ndisplay `i'\n}";
        assert_eq!(run(src), ["display 2", "display 3"]);
    }

    #[test]
    fn structural_errors() {
        let parse = |s: &str| parse_program(&logical_lines(s).unwrap());
        assert_eq!(parse("}"), Err(ControlError::UnmatchedBrace { line: 1 }));
        assert_eq!(
            parse("while 1 {\ndisplay a"),
            Err(ControlError::MissingBrace { line: 1 })
        );
        assert_eq!(
            parse("else {\n}"),
            Err(ControlError::DanglingElse { line: 1 })
        );
        let nodes = parse("break").unwrap();
        let mut host = Recorder::default();
        let err = run_program(&nodes, &mut MacroStore::new(), &mut host).unwrap_err();
        assert!(matches!(
            err,
            RunError::Control(ControlError::OutsideLoop { .. })
        ));
    }
}
