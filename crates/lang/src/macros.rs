use std::collections::HashMap;
use thiserror::Error;

const MAX_DEPTH: usize = 100;
const MAX_LOCAL_NAME: usize = 31;
const MAX_GLOBAL_NAME: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MacroScope {
    Local,
    Global,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MacroError {
    #[error("invalid macro name: {0}")]
    InvalidName(String),
    #[error("macro {0} does not contain a number")]
    NotNumeric(String),
    #[error("macro expansion nested too deeply")]
    TooDeep,
    #[error("unknown extended macro function: {0}")]
    UnknownFunction(String),
    #[error("invalid extended macro function syntax: {0}")]
    InvalidSyntax(String),
    #[error("macro definitions with = expressions are not supported yet")]
    ExpressionUnsupported,
}

#[derive(Debug, Default, Clone)]
pub struct MacroStore {
    locals: HashMap<String, String>,
    globals: HashMap<String, String>,
}

impl MacroStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, scope: MacroScope, name: &str) -> Option<&str> {
        self.table(scope).get(name).map(String::as_str)
    }

    pub fn set(&mut self, scope: MacroScope, name: &str, value: &str) -> Result<(), MacroError> {
        validate_name(scope, name)?;
        if value.is_empty() {
            self.remove(scope, name);
        } else {
            self.table_mut(scope)
                .insert(name.to_string(), value.to_string());
        }
        Ok(())
    }

    pub fn remove(&mut self, scope: MacroScope, name: &str) {
        self.table_mut(scope).remove(name);
    }

    pub(crate) fn swap_locals(
        &mut self,
        locals: HashMap<String, String>,
    ) -> HashMap<String, String> {
        std::mem::replace(&mut self.locals, locals)
    }

    pub fn expand(&mut self, text: &str) -> Result<String, MacroError> {
        self.expand_at_depth(text, 0)
    }

    pub fn define(&mut self, scope: MacroScope, body: &str) -> Result<(), MacroError> {
        let body = body.trim();
        if let Some(name) = body.strip_prefix("++") {
            return self.step_local_definition(scope, name, 1.0);
        }
        if let Some(name) = body.strip_prefix("--") {
            return self.step_local_definition(scope, name, -1.0);
        }
        let name_len = body
            .chars()
            .take_while(|c| is_name_char(*c))
            .map(char::len_utf8)
            .sum::<usize>();
        let (name, rest) = body.split_at(name_len);
        validate_name(scope, name)?;
        let rest = rest.trim();
        if !body[name_len..].is_empty() && !starts_with_separator(&body[name_len..]) {
            return Err(MacroError::InvalidName(body.to_string()));
        }
        if rest.is_empty() {
            self.remove(scope, name);
            return Ok(());
        }
        if rest.starts_with('=') {
            return Err(MacroError::ExpressionUnsupported);
        }
        let value = match rest.strip_prefix(':') {
            Some(spec) => self.extended_function(spec)?,
            None => strip_outer_quotes(rest).to_string(),
        };
        self.set(scope, name, &value)
    }

    fn table(&self, scope: MacroScope) -> &HashMap<String, String> {
        match scope {
            MacroScope::Local => &self.locals,
            MacroScope::Global => &self.globals,
        }
    }

    fn table_mut(&mut self, scope: MacroScope) -> &mut HashMap<String, String> {
        match scope {
            MacroScope::Local => &mut self.locals,
            MacroScope::Global => &mut self.globals,
        }
    }

    fn step_local_definition(
        &mut self,
        scope: MacroScope,
        name: &str,
        delta: f64,
    ) -> Result<(), MacroError> {
        if scope != MacroScope::Local {
            return Err(MacroError::InvalidName(name.to_string()));
        }
        let name = name.trim();
        validate_name(scope, name)?;
        self.step_local(name, delta).map(|_| ())
    }

    fn step_local(&mut self, name: &str, delta: f64) -> Result<String, MacroError> {
        let current = self.get(MacroScope::Local, name).unwrap_or("").trim();
        let number = if current.is_empty() {
            0.0
        } else {
            current
                .parse::<f64>()
                .map_err(|_| MacroError::NotNumeric(name.to_string()))?
        };
        let updated = format_number(number + delta);
        self.set(MacroScope::Local, name, &updated)?;
        Ok(updated)
    }

    fn expand_at_depth(&mut self, text: &str, depth: usize) -> Result<String, MacroError> {
        if depth > MAX_DEPTH {
            return Err(MacroError::TooDeep);
        }
        let chars: Vec<char> = text.chars().collect();
        let mut pos = 0;
        let (out, _) = self.expand_until(&chars, &mut pos, None, depth)?;
        Ok(out)
    }

    fn expand_until(
        &mut self,
        chars: &[char],
        pos: &mut usize,
        stop: Option<char>,
        depth: usize,
    ) -> Result<(String, bool), MacroError> {
        let mut out = String::new();
        while let Some(&c) = chars.get(*pos) {
            let next = chars.get(*pos + 1).copied();
            if Some(c) == stop {
                *pos += 1;
                return Ok((out, true));
            }
            match (c, next) {
                ('\\', Some(escaped @ ('`' | '$'))) => {
                    out.push(escaped);
                    *pos += 2;
                }
                ('`', Some('"')) => {
                    out.push_str("`\"");
                    *pos += 2;
                }
                ('`', _) => {
                    *pos += 1;
                    let (inner, closed) = self.expand_until(chars, pos, Some('\''), depth)?;
                    if closed {
                        out.push_str(&self.resolve_local(&inner, depth)?);
                    } else {
                        out.push('`');
                        out.push_str(&inner);
                    }
                }
                ('$', Some('{')) => {
                    *pos += 2;
                    let (inner, closed) = self.expand_until(chars, pos, Some('}'), depth)?;
                    if closed {
                        out.push_str(&self.resolve_global(inner.trim(), depth)?);
                    } else {
                        out.push_str("${");
                        out.push_str(&inner);
                    }
                }
                ('$', Some(first)) if first.is_ascii_alphabetic() || first == '_' => {
                    *pos += 1;
                    let name = take_global_name(chars, pos);
                    out.push_str(&self.resolve_global(&name, depth)?);
                }
                _ => {
                    out.push(c);
                    *pos += 1;
                }
            }
        }
        Ok((out, false))
    }

    fn resolve_global(&mut self, name: &str, depth: usize) -> Result<String, MacroError> {
        let value = self.get(MacroScope::Global, name).unwrap_or("").to_string();
        self.expand_at_depth(&value, depth + 1)
    }

    fn resolve_local(&mut self, inner: &str, depth: usize) -> Result<String, MacroError> {
        if let Some(spec) = inner.trim_start().strip_prefix(':') {
            return self.extended_function(spec);
        }
        if let Some(name) = macval_target(inner) {
            return Ok(self.get(MacroScope::Local, name).unwrap_or("").to_string());
        }
        if let Some(name) = inner.strip_prefix("++") {
            return self.step_local(name, 1.0);
        }
        if let Some(name) = inner.strip_prefix("--") {
            return self.step_local(name, -1.0);
        }
        if let Some(name) = inner.strip_suffix("++") {
            return self.post_step_local(name, 1.0, depth);
        }
        if let Some(name) = inner.strip_suffix("--") {
            return self.post_step_local(name, -1.0, depth);
        }
        let value = self.get(MacroScope::Local, inner).unwrap_or("").to_string();
        self.expand_at_depth(&value, depth + 1)
    }

    fn post_step_local(
        &mut self,
        name: &str,
        delta: f64,
        depth: usize,
    ) -> Result<String, MacroError> {
        let before = self.get(MacroScope::Local, name).unwrap_or("").to_string();
        self.step_local(name, delta)?;
        self.expand_at_depth(&before, depth + 1)
    }

    fn extended_function(&mut self, spec: &str) -> Result<String, MacroError> {
        let spec = spec.trim();
        let (keyword, rest) = split_first_word(spec);
        match keyword {
            "word" => word_function(rest),
            "list" => self.list_function(rest),
            _ => Err(MacroError::UnknownFunction(keyword.to_string())),
        }
    }

    fn list_function(&self, spec: &str) -> Result<String, MacroError> {
        let invalid = || MacroError::InvalidSyntax(format!("list {spec}"));
        let (first, rest) = split_first_word(spec);
        match first {
            "uniq" | "dups" | "sort" | "retokenize" | "clean" | "sizeof" => {
                let items = self.list_operand(rest.trim())?;
                Ok(list_unary(first, items))
            }
            "posof" => {
                let (needle, rest) = split_first_word(rest);
                let (keyword, name) = split_first_word(rest);
                if keyword != "in" {
                    return Err(invalid());
                }
                let target = strip_outer_quotes(needle);
                let items = self.list_operand(name.trim())?;
                let position = items
                    .iter()
                    .position(|item| item == target)
                    .map_or(0, |index| index + 1);
                Ok(position.to_string())
            }
            _ => {
                let (operator, right) = split_first_word(rest);
                let left = self.list_operand(first)?;
                let right = self.list_operand(right.trim())?;
                list_binary(operator, left, right).ok_or_else(invalid)
            }
        }
    }

    fn list_operand(&self, name: &str) -> Result<Vec<String>, MacroError> {
        validate_name(MacroScope::Local, name)?;
        let value = self.get(MacroScope::Local, name).unwrap_or("");
        Ok(tokenize(value))
    }
}

fn word_function(spec: &str) -> Result<String, MacroError> {
    let (first, rest) = split_first_word(spec);
    if first == "count" {
        return Ok(tokenize(rest).len().to_string());
    }
    let invalid = || MacroError::InvalidSyntax(format!("word {spec}"));
    let index: usize = first.parse().map_err(|_| invalid())?;
    let (keyword, text) = split_first_word(rest);
    if keyword != "of" {
        return Err(invalid());
    }
    let words = tokenize(text);
    let word = index
        .checked_sub(1)
        .and_then(|i| words.get(i))
        .map(|w| strip_outer_quotes(w).to_string());
    Ok(word.unwrap_or_default())
}

fn list_unary(function: &str, items: Vec<String>) -> String {
    match function {
        "uniq" => join(unique(&items)),
        "dups" => {
            let mut seen: Vec<&String> = Vec::new();
            let mut dups = Vec::new();
            for item in &items {
                if seen.contains(&item) {
                    dups.push(item.clone());
                } else {
                    seen.push(item);
                }
            }
            join(dups)
        }
        "sort" => {
            let mut sorted = items;
            sorted.sort();
            join(sorted)
        }
        "sizeof" => items.len().to_string(),
        _ => join(items),
    }
}

fn list_binary(operator: &str, left: Vec<String>, right: Vec<String>) -> Option<String> {
    let result = match operator {
        "|" => {
            let mut union = left;
            union.extend(right);
            join(unique(&union))
        }
        "&" => join(
            unique(&left)
                .into_iter()
                .filter(|item| right.contains(item))
                .collect(),
        ),
        "-" => join(
            left.into_iter()
                .filter(|item| !right.contains(item))
                .collect(),
        ),
        "==" => {
            let mut a = unique(&left);
            let mut b = unique(&right);
            a.sort();
            b.sort();
            bool_text(a == b)
        }
        "===" => bool_text(left == right),
        "in" => bool_text(left.iter().all(|item| right.contains(item))),
        _ => return None,
    };
    Some(result)
}

fn unique(items: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        if !out.contains(item) {
            out.push(item.clone());
        }
    }
    out
}

fn join(items: Vec<String>) -> String {
    items.join(" ")
}

fn bool_text(value: bool) -> String {
    if value { "1" } else { "0" }.to_string()
}

fn tokenize(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut pos = 0;
    while pos < chars.len() {
        if chars[pos].is_whitespace() {
            pos += 1;
            continue;
        }
        let start = pos;
        pos = token_end(&chars, pos);
        tokens.push(chars[start..pos].iter().collect());
    }
    tokens
}

fn token_end(chars: &[char], start: usize) -> usize {
    match (chars.get(start), chars.get(start + 1)) {
        (Some('`'), Some('"')) => compound_quote_end(chars, start),
        (Some('"'), _) => chars[start + 1..]
            .iter()
            .position(|c| *c == '"')
            .map_or(chars.len(), |offset| start + offset + 2),
        _ => chars[start..]
            .iter()
            .position(|c| c.is_whitespace())
            .map_or(chars.len(), |offset| start + offset),
    }
}

fn compound_quote_end(chars: &[char], start: usize) -> usize {
    let mut depth = 0usize;
    let mut pos = start;
    while pos + 1 < chars.len() {
        match (chars[pos], chars[pos + 1]) {
            ('`', '"') => {
                depth += 1;
                pos += 2;
            }
            ('"', '\'') => {
                depth = depth.saturating_sub(1);
                pos += 2;
                if depth == 0 {
                    return pos;
                }
            }
            _ => pos += 1,
        }
    }
    chars.len()
}

fn strip_outer_quotes(text: &str) -> &str {
    if let Some(inner) = text
        .strip_prefix("`\"")
        .and_then(|rest| rest.strip_suffix("\"'"))
    {
        return inner;
    }
    if text.len() >= 2 {
        if let Some(inner) = text.strip_prefix('"').and_then(|r| r.strip_suffix('"')) {
            return inner;
        }
    }
    text
}

fn split_first_word(text: &str) -> (&str, &str) {
    let text = text.trim_start();
    match text.find(char::is_whitespace) {
        Some(index) => (&text[..index], &text[index..]),
        None => (text, ""),
    }
}

fn macval_target(inner: &str) -> Option<&str> {
    inner
        .trim()
        .strip_prefix("macval(")
        .and_then(|rest| rest.strip_suffix(')'))
        .map(str::trim)
}

fn take_global_name(chars: &[char], pos: &mut usize) -> String {
    let mut name = String::new();
    while let Some(&c) = chars.get(*pos) {
        if !is_name_char(c) || name.len() == MAX_GLOBAL_NAME {
            break;
        }
        name.push(c);
        *pos += 1;
    }
    name
}

fn starts_with_separator(text: &str) -> bool {
    text.starts_with(|c: char| c.is_whitespace() || c == '=' || c == ':')
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn validate_name(scope: MacroScope, name: &str) -> Result<(), MacroError> {
    let invalid = || MacroError::InvalidName(name.to_string());
    if name.is_empty() || !name.chars().all(is_name_char) {
        return Err(invalid());
    }
    let valid = match scope {
        MacroScope::Local => name.len() <= MAX_LOCAL_NAME,
        MacroScope::Global => {
            name.len() <= MAX_GLOBAL_NAME && !name.starts_with(|c: char| c.is_ascii_digit())
        }
    };
    if valid {
        Ok(())
    } else {
        Err(invalid())
    }
}

pub(crate) fn format_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store_with(locals: &[(&str, &str)], globals: &[(&str, &str)]) -> MacroStore {
        let mut store = MacroStore::new();
        for (name, value) in locals {
            assert!(store.set(MacroScope::Local, name, value).is_ok());
        }
        for (name, value) in globals {
            assert!(store.set(MacroScope::Global, name, value).is_ok());
        }
        store
    }

    fn expand(store: &mut MacroStore, text: &str) -> String {
        store.expand(text).unwrap_or_else(|e| format!("ERROR {e}"))
    }

    fn define(store: &mut MacroStore, scope: MacroScope, body: &str) {
        assert_eq!(store.define(scope, body), Ok(()), "{body}");
    }

    fn local(store: &MacroStore, name: &str) -> String {
        store
            .get(MacroScope::Local, name)
            .unwrap_or("<undefined>")
            .to_string()
    }

    #[test]
    fn local_expands() {
        let mut s = store_with(&[("x", "hello")], &[]);
        assert_eq!(
            expand(&mut s, "display \"`x' world\""),
            "display \"hello world\""
        );
    }

    #[test]
    fn undefined_macros_expand_to_empty() {
        let mut s = MacroStore::new();
        assert_eq!(expand(&mut s, "a`nope'b$nope c${nope}d"), "ab cd");
    }

    #[test]
    fn nested_locals_expand_inner_first() {
        let mut s = store_with(&[("i", "2"), ("x2", "two"), ("suffix", "2")], &[]);
        assert_eq!(expand(&mut s, "`x`i''"), "two");
        assert_eq!(expand(&mut s, "`x`suffix''"), "two");
    }

    #[test]
    fn global_name_is_longest_run() {
        let mut s = store_with(&[], &[("ab", "AB"), ("a", "A")]);
        assert_eq!(expand(&mut s, "$ab.c"), "AB.c");
        assert_eq!(expand(&mut s, "${a}b"), "Ab");
        assert_eq!(expand(&mut s, "$abc"), "");
    }

    #[test]
    fn dollar_without_name_is_literal() {
        let mut s = MacroStore::new();
        assert_eq!(expand(&mut s, "cost $5 and $ end"), "cost $5 and $ end");
    }

    #[test]
    fn braced_global_with_nested_local() {
        let mut s = store_with(&[("n", "1")], &[("g1", "first")]);
        assert_eq!(expand(&mut s, "${g`n'}"), "first");
    }

    #[test]
    fn global_inside_local_name() {
        let mut s = store_with(&[("var_a", "yes")], &[("which", "a")]);
        assert_eq!(expand(&mut s, "`var_$which'"), "yes");
    }

    #[test]
    fn compound_quotes_pass_through() {
        let mut s = store_with(&[("x", "in")], &[]);
        assert_eq!(
            expand(&mut s, "display `\"say \"`x'\"\"'"),
            "display `\"say \"in\"\"'"
        );
    }

    #[test]
    fn values_are_expanded_recursively() {
        let mut s = store_with(&[("a", "`b'"), ("b", "deep")], &[]);
        assert_eq!(expand(&mut s, "`a'"), "deep");
    }

    #[test]
    fn macval_suppresses_recursive_expansion() {
        let mut s = store_with(&[("a", "`b'"), ("b", "deep")], &[]);
        assert_eq!(expand(&mut s, "`macval(a)'"), "`b'");
    }

    #[test]
    fn self_reference_reports_too_deep() {
        let mut s = store_with(&[("a", "`a'")], &[]);
        assert_eq!(s.expand("`a'"), Err(MacroError::TooDeep));
    }

    #[test]
    fn pre_increment_updates_then_expands() {
        let mut s = store_with(&[("i", "1")], &[]);
        assert_eq!(expand(&mut s, "`++i'"), "2");
        assert_eq!(local(&s, "i"), "2");
        assert_eq!(expand(&mut s, "`--i'"), "1");
    }

    #[test]
    fn post_increment_expands_then_updates() {
        let mut s = store_with(&[("i", "1")], &[]);
        assert_eq!(expand(&mut s, "`i++' `i'"), "1 2");
        assert_eq!(expand(&mut s, "`i--' `i'"), "2 1");
    }

    #[test]
    fn increment_rejects_text() {
        let mut s = store_with(&[("i", "abc")], &[]);
        assert_eq!(s.expand("`++i'"), Err(MacroError::NotNumeric("i".into())));
    }

    #[test]
    fn define_plain_and_quoted() {
        let mut s = MacroStore::new();
        define(&mut s, MacroScope::Local, "x hello world");
        assert_eq!(local(&s, "x"), "hello world");
        define(&mut s, MacroScope::Local, "y \"quoted text\"");
        assert_eq!(local(&s, "y"), "quoted text");
        define(&mut s, MacroScope::Local, "z `\"has \"inner\" quotes\"'");
        assert_eq!(local(&s, "z"), "has \"inner\" quotes");
    }

    #[test]
    fn define_without_value_clears() {
        let mut s = store_with(&[("x", "1")], &[]);
        define(&mut s, MacroScope::Local, "x");
        assert_eq!(local(&s, "x"), "<undefined>");
    }

    #[test]
    fn define_global_and_expand() {
        let mut s = MacroStore::new();
        define(&mut s, MacroScope::Global, "path data/raw");
        assert_eq!(expand(&mut s, "use $path/file"), "use data/raw/file");
    }

    #[test]
    fn define_increment_commands() {
        let mut s = store_with(&[("n", "4")], &[]);
        define(&mut s, MacroScope::Local, "++n");
        assert_eq!(local(&s, "n"), "5");
        define(&mut s, MacroScope::Local, "--n");
        define(&mut s, MacroScope::Local, "--n");
        assert_eq!(local(&s, "n"), "3");
    }

    #[test]
    fn define_rejects_bad_names() {
        let mut s = MacroStore::new();
        assert!(s.define(MacroScope::Local, "a-b 1").is_err());
        assert!(s.define(MacroScope::Global, "1abc x").is_err());
        assert!(s.define(MacroScope::Local, &"n".repeat(32)).is_err());
        assert!(s.define(MacroScope::Global, &"n".repeat(32)).is_ok());
    }

    #[test]
    fn define_expression_is_unsupported() {
        let mut s = MacroStore::new();
        assert_eq!(
            s.define(MacroScope::Local, "x = 1 + 2"),
            Err(MacroError::ExpressionUnsupported)
        );
    }

    #[test]
    fn word_count_respects_quotes() {
        let mut s = MacroStore::new();
        define(&mut s, MacroScope::Local, "n : word count a \"b c\" d");
        assert_eq!(local(&s, "n"), "3");
        define(&mut s, MacroScope::Local, "e : word count");
        assert_eq!(local(&s, "e"), "0");
    }

    #[test]
    fn word_n_of_selects_word() {
        let mut s = MacroStore::new();
        define(&mut s, MacroScope::Local, "w : word 2 of alpha beta gamma");
        assert_eq!(local(&s, "w"), "beta");
        define(&mut s, MacroScope::Local, "w : word 9 of alpha beta");
        assert_eq!(local(&s, "w"), "<undefined>");
    }

    #[test]
    fn inline_extended_function() {
        let mut s = store_with(&[("vars", "x y z")], &[]);
        assert_eq!(expand(&mut s, "`: word count `vars''"), "3");
        assert_eq!(expand(&mut s, "`: word 3 of `vars''"), "z");
    }

    #[test]
    fn list_unary_functions() {
        let mut s = store_with(&[("a", "c a b a c")], &[]);
        let cases = [
            ("uniq a", "c a b"),
            ("dups a", "a c"),
            ("sort a", "a a b c c"),
            ("sizeof a", "5"),
            ("posof \"b\" in a", "3"),
            ("posof \"z\" in a", "0"),
        ];
        for (spec, expected) in cases {
            assert_eq!(
                expand(&mut s, &format!("`: list {spec}'")),
                expected,
                "{spec}"
            );
        }
    }

    #[test]
    fn list_retokenize_normalizes_spacing() {
        let mut s = store_with(&[("a", "  x   y  ")], &[]);
        assert_eq!(expand(&mut s, "`: list retokenize a'"), "x y");
    }

    #[test]
    fn list_binary_functions() {
        let mut s = store_with(&[("a", "x y z"), ("b", "z w"), ("c", "z y x")], &[]);
        let cases = [
            ("a | b", "x y z w"),
            ("a & b", "z"),
            ("a - b", "x y"),
            ("a == c", "1"),
            ("a === c", "0"),
            ("a === a", "1"),
            ("b in a", "0"),
            ("c in a", "1"),
        ];
        for (spec, expected) in cases {
            assert_eq!(
                expand(&mut s, &format!("`: list {spec}'")),
                expected,
                "{spec}"
            );
        }
    }

    #[test]
    fn list_definition_form() {
        let mut s = store_with(&[("a", "1 2"), ("b", "2 3")], &[]);
        define(&mut s, MacroScope::Local, "u : list a | b");
        assert_eq!(local(&s, "u"), "1 2 3");
    }

    #[test]
    fn unknown_extended_function_errors() {
        let mut s = MacroStore::new();
        assert_eq!(
            s.define(MacroScope::Local, "x : frobnicate 1"),
            Err(MacroError::UnknownFunction("frobnicate".into()))
        );
    }

    #[test]
    fn non_ascii_text_is_safe() {
        let mut s = store_with(&[("x", "é")], &[]);
        assert_eq!(expand(&mut s, "ü`x'ß$ñ"), "üéß$ñ");
        define(&mut s, MacroScope::Local, "w : word 2 of ä ö ü");
        assert_eq!(local(&s, "w"), "ö");
    }

    const PLACEHOLDER: &str = "NEEDS_STATA_OUTPUT";

    fn run_corpus_case(source: &str) -> Result<Vec<String>, String> {
        let lines = crate::logical_lines(source).map_err(|e| e.to_string())?;
        let mut store = MacroStore::new();
        let mut output = Vec::new();
        for line in lines {
            let text = store.expand(&line.text).map_err(|e| e.to_string())?;
            let (command, rest) = split_first_word(&text);
            let result = match command {
                "local" => store.define(MacroScope::Local, rest),
                "global" => store.define(MacroScope::Global, rest),
                "display" => {
                    let literal = rest.trim();
                    let inner = strip_outer_quotes(literal);
                    if inner.len() == literal.len() {
                        return Err(format!("not a single string literal: {text}"));
                    }
                    output.push(inner.to_string());
                    Ok(())
                }
                _ => return Err(format!("unsupported corpus command: {text}")),
            };
            result.map_err(|e| format!("line {}: {e}", line.start_line))?;
        }
        Ok(output)
    }

    #[test]
    fn corpus_cases_match_expected_output() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus");
        let entries = std::fs::read_dir(dir).map(|d| d.flatten().collect::<Vec<_>>());
        let mut checked = 0;
        for entry in entries.unwrap_or_default() {
            let path = entry.path();
            let is_macro_case = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("macro_") && n.ends_with(".do"));
            if !is_macro_case {
                continue;
            }
            let source = std::fs::read_to_string(&path).unwrap_or_default();
            let actual = run_corpus_case(&source);
            assert!(actual.is_ok(), "{}: {:?}", path.display(), actual);
            let expected = std::fs::read_to_string(path.with_extension("out")).unwrap_or_default();
            assert!(!expected.is_empty(), "{} lacks .out", path.display());
            if !expected.starts_with(PLACEHOLDER) {
                let expected: Vec<String> = expected.lines().map(str::to_string).collect();
                assert_eq!(actual, Ok(expected), "{}", path.display());
            }
            checked += 1;
        }
        assert!(checked >= 4);
    }

    #[test]
    fn tokenize_keeps_quoted_groups() {
        assert_eq!(
            tokenize("a \"b c\" `\"d \"e\"\"' f"),
            vec!["a", "\"b c\"", "`\"d \"e\"\"'", "f"]
        );
    }
}
