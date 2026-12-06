use crate::fverror::FvError;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base {
    Lowest,
    NoBase,
    Value(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Continuous,
    Factor(Base),
    Level(i64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TsKind {
    L,
    F,
    D,
    S,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TsOp {
    pub kind: TsKind,
    pub n: u32,
}

impl fmt::Display for TsOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let letter = match self.kind {
            TsKind::L => 'L',
            TsKind::F => 'F',
            TsKind::D => 'D',
            TsKind::S => 'S',
        };
        if self.n == 1 {
            write!(f, "{letter}.")
        } else {
            write!(f, "{letter}{}.", self.n)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Factor {
    pub var: String,
    pub kind: Kind,
    pub ts: Vec<TsOp>,
}

pub type Term = Vec<Factor>;

enum Part {
    Continuous,
    Factor(Base),
    Level(i64),
    Ts(TsKind, Vec<u32>),
}

fn syntax(text: &str) -> FvError {
    FvError::Syntax(text.to_string())
}

fn split_top(spec: &str) -> Vec<String> {
    let mut tokens = vec![String::new()];
    let mut depth = 0i32;
    for c in spec.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if c.is_whitespace() && depth == 0 {
            if !tokens.last().is_some_and(String::is_empty) {
                tokens.push(String::new());
            }
        } else if let Some(last) = tokens.last_mut() {
            last.push(c);
        }
    }
    tokens.retain(|t| !t.is_empty());
    tokens
}

fn split_operands(token: &str) -> Result<(Vec<String>, bool), FvError> {
    let mut operands = vec![String::new()];
    let (mut single, mut double) = (false, false);
    let mut chars = token.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '#' {
            if chars.peek() == Some(&'#') {
                chars.next();
                double = true;
            } else {
                single = true;
            }
            operands.push(String::new());
        } else if let Some(last) = operands.last_mut() {
            last.push(c);
        }
    }
    if (single && double) || operands.iter().any(String::is_empty) {
        return Err(syntax(token));
    }
    Ok((operands, double))
}

fn positive(text: &str) -> Option<u32> {
    text.parse::<u32>().ok().filter(|n| *n > 0)
}

fn parse_numlist(inner: &str, whole: &str) -> Result<Vec<u32>, FvError> {
    let mut values = Vec::new();
    for item in inner.split_whitespace() {
        match item.split_once('/') {
            Some((a, b)) => {
                let (a, b) = positive(a).zip(positive(b)).ok_or_else(|| syntax(whole))?;
                values.extend(a..=b);
            }
            None => values.push(positive(item).ok_or_else(|| syntax(whole))?),
        }
    }
    if values.is_empty() {
        return Err(syntax(whole));
    }
    Ok(values)
}

fn parse_part(part: &str) -> Result<Part, FvError> {
    let bad = || syntax(part);
    if part == "c" {
        return Ok(Part::Continuous);
    }
    if part == "i" {
        return Ok(Part::Factor(Base::Lowest));
    }
    if let Some(rest) = part.strip_prefix("ib") {
        if rest == "n" {
            return Ok(Part::Factor(Base::NoBase));
        }
        return rest
            .parse()
            .map(|v| Part::Factor(Base::Value(v)))
            .map_err(|_| bad());
    }
    if !part.is_empty() && part.chars().all(|c| c.is_ascii_digit()) {
        return part.parse().map(Part::Level).map_err(|_| bad());
    }
    let kind = match part.chars().next() {
        Some('L') => TsKind::L,
        Some('F') => TsKind::F,
        Some('D') => TsKind::D,
        Some('S') => TsKind::S,
        _ => return Err(bad()),
    };
    let rest = &part[1..];
    let counts = if rest.is_empty() {
        vec![1]
    } else if let Some(inner) = rest.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
        parse_numlist(inner, part)?
    } else {
        vec![positive(rest).ok_or_else(bad)?]
    };
    Ok(Part::Ts(kind, counts))
}

fn valid_name(name: &str) -> bool {
    name.chars().next().is_some_and(|c| !c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn parse_operand(operand: &str) -> Result<(Vec<Factor>, bool), FvError> {
    let (prefix, var) = operand.rsplit_once('.').unwrap_or(("", operand));
    if !valid_name(var) {
        return Err(syntax(operand));
    }
    let mut kind = None;
    let mut ts_groups: Vec<(TsKind, Vec<u32>)> = Vec::new();
    if !prefix.is_empty() {
        for piece in prefix.split('.') {
            match parse_part(piece)? {
                Part::Continuous => kind = Some(Kind::Continuous),
                Part::Factor(b) => kind = Some(Kind::Factor(b)),
                Part::Level(l) => kind = Some(Kind::Level(l)),
                Part::Ts(k, ns) => ts_groups.push((k, ns)),
            }
        }
    }
    if !ts_groups.is_empty() && !matches!(kind, None | Some(Kind::Continuous)) {
        return Err(syntax(operand));
    }
    let explicit = kind.is_some();
    let mut ts_lists: Vec<Vec<TsOp>> = vec![Vec::new()];
    for (k, ns) in ts_groups {
        ts_lists = ts_lists
            .iter()
            .flat_map(|list| {
                ns.iter().map(move |&n| {
                    let mut next = list.clone();
                    next.push(TsOp { kind: k, n });
                    next
                })
            })
            .collect();
    }
    let factors = ts_lists
        .into_iter()
        .map(|ts| Factor {
            var: var.to_string(),
            kind: kind.unwrap_or(Kind::Continuous),
            ts,
        })
        .collect();
    Ok((factors, explicit))
}

fn parse_token(token: &str) -> Result<Vec<Term>, FvError> {
    let (operands, double) = split_operands(token)?;
    let parsed = operands
        .iter()
        .map(|o| parse_operand(o))
        .collect::<Result<Vec<_>, _>>()?;
    if parsed.len() == 1 {
        return Ok(parsed
            .into_iter()
            .flat_map(|(alts, _)| alts)
            .map(|f| vec![f])
            .collect());
    }
    let mut factors = Vec::new();
    for (mut alts, explicit) in parsed {
        if alts.len() != 1 {
            return Err(syntax(token));
        }
        let mut factor = alts.remove(0);
        if !explicit {
            if !factor.ts.is_empty() {
                return Err(syntax(token));
            }
            factor.kind = Kind::Factor(Base::Lowest);
        }
        factors.push(factor);
    }
    if !double {
        return Ok(vec![factors]);
    }
    let mut terms: Vec<Term> = Vec::new();
    for factor in factors {
        let previous = terms.clone();
        terms.push(vec![factor.clone()]);
        for mut term in previous {
            term.push(factor.clone());
            terms.push(term);
        }
    }
    Ok(terms)
}

pub fn parse_terms(spec: &str) -> Result<Vec<Term>, FvError> {
    let mut terms = Vec::new();
    for token in split_top(spec) {
        terms.extend(parse_token(&token)?);
    }
    if terms.is_empty() {
        return Err(syntax(spec));
    }
    Ok(terms)
}
