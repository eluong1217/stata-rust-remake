use opendo_data::{Dataset, NumericValue};
use opendo_eval::{evaluate, Column, EvalError};
use opendo_lang::{parse_expression, Expr};

use crate::format::{default_number, format_number, format_text, is_string_format};
use crate::OutputError;

const DIRECTIVES: [&str; 4] = ["_col", "_skip", "_newline", "_continue"];
const STYLE_WORDS: [&str; 2] = ["as", "in"];

enum Value {
    Number(NumericValue),
    Text(String),
}

pub struct Scope<'a> {
    pub data: &'a Dataset,
    pub rc: i32,
}

pub fn render(args: &str, scope: &Scope, start_column: usize) -> Result<String, OutputError> {
    let mut out = String::new();
    let mut column = start_column;
    let mut newline = true;
    let mut format: Option<&str> = None;
    let mut rest = args.trim_start();
    while !rest.is_empty() {
        if let Some(tail) = style_tail(rest) {
            rest = tail.trim_start();
            continue;
        }
        if let Some((name, tail)) = directive(rest) {
            rest = tail.trim_start();
            match name {
                "_continue" => newline = false,
                _ => {
                    let (argument, tail) = directive_argument(name, rest)?;
                    rest = tail.trim_start();
                    let text = layout(name, argument, column, scope)?;
                    push(&mut out, &mut column, &text);
                }
            }
            continue;
        }
        if rest.starts_with('%') {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            format = Some(&rest[..end]);
            rest = rest[end..].trim_start();
            if rest.is_empty() {
                return Err(OutputError::Syntax);
            }
            continue;
        }
        let (item, tail) = split_item(rest)?;
        rest = tail.trim_start();
        let text = show(item, format.take(), scope)?;
        push(&mut out, &mut column, &text);
    }
    if newline {
        out.push('\n');
    }
    Ok(out)
}

fn push(out: &mut String, column: &mut usize, text: &str) {
    out.push_str(text);
    *column = match text.rfind('\n') {
        Some(index) => text[index + 1..].chars().count(),
        None => *column + text.chars().count(),
    };
}

fn style_tail(text: &str) -> Option<&str> {
    let (word, tail) = split_word(text);
    if !STYLE_WORDS.contains(&word) {
        return None;
    }
    let (color, tail) = split_word(tail);
    (!color.is_empty()).then_some(tail)
}

fn split_word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    let end = text.find(char::is_whitespace).unwrap_or(text.len());
    text.split_at(end)
}

fn directive(text: &str) -> Option<(&'static str, &str)> {
    DIRECTIVES.iter().find_map(|name| {
        let tail = text.strip_prefix(name)?;
        let boundary = !tail.starts_with(|c: char| c.is_alphanumeric() || c == '_');
        boundary.then_some((*name, tail))
    })
}

fn directive_argument<'a>(
    name: &str,
    rest: &'a str,
) -> Result<(Option<&'a str>, &'a str), OutputError> {
    if !rest.starts_with('(') {
        return if name == "_newline" {
            Ok((None, rest))
        } else {
            Err(OutputError::Syntax)
        };
    }
    let end = matching_paren(rest).ok_or(OutputError::Syntax)?;
    Ok((Some(&rest[1..end]), &rest[end + 1..]))
}

fn matching_paren(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (index, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn layout(
    name: &str,
    argument: Option<&str>,
    column: usize,
    scope: &Scope,
) -> Result<String, OutputError> {
    let count = match argument {
        Some(expression) => whole_number(expression, scope)?,
        None => 1,
    };
    Ok(match name {
        "_col" => " ".repeat(count.saturating_sub(1).saturating_sub(column)),
        "_skip" => " ".repeat(count),
        _ => "\n".repeat(count),
    })
}

fn whole_number(expression: &str, scope: &Scope) -> Result<usize, OutputError> {
    match scalar(expression, scope)? {
        Value::Number(value) => Ok(value.as_number().map_or(0, |n| n.max(0.0) as usize)),
        Value::Text(_) => Err(OutputError::Eval(EvalError::TypeMismatch)),
    }
}

fn split_item(text: &str) -> Result<(&str, &str), OutputError> {
    if let Some(tail) = text.strip_prefix("`\"") {
        let end = compound_end(tail).ok_or(OutputError::Syntax)?;
        return Ok((&text[..end + 4], &tail[end + 2..]));
    }
    if let Some(tail) = text.strip_prefix('"') {
        let end = tail.find('"').ok_or(OutputError::Syntax)?;
        return Ok((&text[..end + 2], &tail[end + 1..]));
    }
    Ok(split_expression(text))
}

fn compound_end(text: &str) -> Option<usize> {
    let mut depth = 1usize;
    let mut index = 0;
    while index < text.len() {
        let tail = &text[index..];
        if tail.starts_with("`\"") {
            depth += 1;
            index += 2;
        } else if tail.starts_with("\"'") {
            depth -= 1;
            if depth == 0 {
                return Some(index);
            }
            index += 2;
        } else {
            index += tail.chars().next().map_or(1, char::len_utf8);
        }
    }
    None
}

fn split_expression(text: &str) -> (&str, &str) {
    let mut depth = 0usize;
    let mut in_quote = false;
    for (index, c) in text.char_indices() {
        match c {
            '"' => in_quote = !in_quote,
            '(' | '[' if !in_quote => depth += 1,
            ')' | ']' if !in_quote => depth = depth.saturating_sub(1),
            c if c.is_whitespace() && !in_quote && depth == 0 => {
                let tail = text[index..].trim_start();
                if starts_new_item(tail) {
                    return (&text[..index], &text[index..]);
                }
            }
            _ => {}
        }
    }
    (text, "")
}

fn starts_new_item(text: &str) -> bool {
    text.starts_with(['"', '%', '`']) || directive(text).is_some() || style_tail(text).is_some()
}

fn show(item: &str, format: Option<&str>, scope: &Scope) -> Result<String, OutputError> {
    let value = scalar(item, scope)?;
    match (value, format) {
        (Value::Number(number), None) => Ok(default_number(number)),
        (Value::Number(number), Some(spec)) => format_number(spec, number),
        (Value::Text(text), None) => Ok(text),
        (Value::Text(text), Some(spec)) if is_string_format(spec) => format_text(spec, &text),
        (Value::Text(_), Some(_)) => Err(OutputError::Eval(EvalError::TypeMismatch)),
    }
}

fn scalar(text: &str, scope: &Scope) -> Result<Value, OutputError> {
    let expr = bind_rc(parse_expression(text.trim())?, scope.rc);
    let scratch;
    let data = if scope.data.n_obs() == 0 {
        scratch = Dataset::with_observations(1);
        &scratch
    } else {
        scope.data
    };
    Ok(match evaluate(&expr, data)? {
        Column::Numeric(values) => Value::Number(first_or_missing(values)),
        Column::Text(values) => Value::Text(values.into_iter().next().unwrap_or_default()),
    })
}

fn first_or_missing(values: Vec<NumericValue>) -> NumericValue {
    values
        .into_iter()
        .next()
        .unwrap_or_else(|| NumericValue::from_f64(f64::NAN))
}

fn bind_rc(expr: Expr, rc: i32) -> Expr {
    let bind = |inner: Box<Expr>| Box::new(bind_rc(*inner, rc));
    match expr {
        Expr::Variable(name) if name == "_rc" => Expr::Number(f64::from(rc)),
        Expr::Subscript { name, index } => Expr::Subscript {
            name,
            index: bind(index),
        },
        Expr::Call { name, arguments } => Expr::Call {
            name,
            arguments: arguments.into_iter().map(|a| bind_rc(a, rc)).collect(),
        },
        Expr::Unary { op, operand } => Expr::Unary {
            op,
            operand: bind(operand),
        },
        Expr::Binary { op, left, right } => Expr::Binary {
            op,
            left: bind(left),
            right: bind(right),
        },
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(args: &str) -> String {
        let data = Dataset::new();
        render(args, &Scope { data: &data, rc: 7 }, 0).unwrap_or_else(|e| e.to_string())
    }

    #[test]
    fn items_concatenate_without_separators() {
        assert_eq!(run("\"rc: \" _rc"), "rc: 7\n");
        assert_eq!(run("\"a\" \"b\" 1+2"), "ab3\n");
        assert_eq!(run(""), "\n");
    }

    #[test]
    fn compound_quotes_may_hold_quotes() {
        assert_eq!(run("`\"say \"hi\"\"'"), "say \"hi\"\n");
    }

    #[test]
    fn formats_apply_to_the_next_item_only() {
        assert_eq!(run("%6.2f 3.14158 \"|\" 2.5"), "  3.14|2.5\n");
        assert_eq!(run("%-5s \"ab\" \"|\""), "ab   |\n");
        assert!(run("%5.2f \"ab\"").contains("type mismatch"));
    }

    #[test]
    fn column_skip_and_newline_directives() {
        assert_eq!(run("\"ab\" _col(6) \"c\""), "ab   c\n");
        assert_eq!(run("\"abcdef\" _col(3) \"x\""), "abcdefx\n");
        assert_eq!(run("_skip(3) \"x\""), "   x\n");
        assert_eq!(run("\"a\" _newline \"b\""), "a\nb\n");
        assert_eq!(run("\"a\" _newline(2) \"b\""), "a\n\nb\n");
        assert_eq!(run("\"a\" _continue"), "a");
    }

    #[test]
    fn style_words_are_ignored() {
        assert_eq!(run("as text \"a\" in red \"b\" as result 2"), "ab2\n");
    }

    #[test]
    fn bad_syntax_has_return_code_198() {
        let data = Dataset::new();
        let scope = Scope { data: &data, rc: 0 };
        for args in ["\"open", "1 +", "_col"] {
            let error = render(args, &scope, 0).err();
            assert_eq!(error.map(|e| e.return_code()), Some(198), "{args}");
        }
    }
}
