use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum VarlistError {
    #[error("variable {0} not found")]
    NotFound(String),
    #[error("ambiguous abbreviation {0}")]
    Ambiguous(String),
    #[error("no variables defined")]
    NoMatch,
}

impl VarlistError {
    pub fn return_code(&self) -> u16 {
        111
    }
}

pub fn resolve_varlist(text: &str, names: &[&str]) -> Result<Vec<String>, VarlistError> {
    let mut resolved = Vec::new();
    for token in tokens(text) {
        resolve_token(&token, names, &mut resolved)?;
    }
    Ok(resolved)
}

fn tokens(text: &str) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut glue_next = false;
    for word in text.split_whitespace() {
        match tokens.last_mut() {
            Some(last) if glue_next || word.starts_with('-') => last.push_str(word),
            _ => tokens.push(word.to_string()),
        }
        glue_next = word.ends_with('-');
    }
    tokens
}

fn resolve_token(token: &str, names: &[&str], out: &mut Vec<String>) -> Result<(), VarlistError> {
    if token == "_all" {
        out.extend(names.iter().map(|name| name.to_string()));
    } else if token.contains(['*', '?', '~']) {
        let before = out.len();
        out.extend(
            names
                .iter()
                .filter(|name| glob(token, name))
                .map(|name| name.to_string()),
        );
        if out.len() == before {
            return Err(VarlistError::NoMatch);
        }
    } else if let Some((start, end)) = token
        .split_once('-')
        .filter(|(a, b)| !a.is_empty() && !b.is_empty())
    {
        let first = position(start, names)?;
        let last = position(end, names)?;
        if first > last {
            return Err(VarlistError::NotFound(token.to_string()));
        }
        out.extend(names[first..=last].iter().map(|name| name.to_string()));
    } else {
        out.push(names[position(token, names)?].to_string());
    }
    Ok(())
}

fn position(token: &str, names: &[&str]) -> Result<usize, VarlistError> {
    if let Some(exact) = names.iter().position(|name| *name == token) {
        return Ok(exact);
    }
    let mut matches = names
        .iter()
        .enumerate()
        .filter(|(_, name)| name.starts_with(token));
    match (matches.next(), matches.next()) {
        (Some((index, _)), None) => Ok(index),
        (Some(_), Some(_)) => Err(VarlistError::Ambiguous(token.to_string())),
        _ => Err(VarlistError::NotFound(token.to_string())),
    }
}

fn glob(pattern: &str, name: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let name: Vec<char> = name.chars().collect();
    glob_from(&pattern, &name)
}

fn glob_from(pattern: &[char], name: &[char]) -> bool {
    match pattern.split_first() {
        None => name.is_empty(),
        Some((&('*' | '~'), rest)) => (0..=name.len()).any(|skip| glob_from(rest, &name[skip..])),
        Some((&'?', rest)) => !name.is_empty() && glob_from(rest, &name[1..]),
        Some((&c, rest)) => name.first() == Some(&c) && glob_from(rest, &name[1..]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NAMES: [&str; 6] = ["price", "mpg", "weight", "x1", "x2", "foreign"];

    fn resolve(text: &str) -> Result<Vec<String>, VarlistError> {
        resolve_varlist(text, &NAMES)
    }

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn abbreviations() {
        assert_eq!(resolve("pri mp"), Ok(strings(&["price", "mpg"])));
        assert_eq!(resolve("x1"), Ok(strings(&["x1"])));
    }

    #[test]
    fn exact_name_beats_ambiguity() {
        assert_eq!(resolve_varlist("x", &["x", "x1"]), Ok(strings(&["x"])));
    }

    #[test]
    fn ambiguous_and_missing_use_code_111() {
        let ambiguous = resolve("x");
        assert_eq!(ambiguous, Err(VarlistError::Ambiguous("x".into())));
        let missing = resolve("nope");
        assert_eq!(missing, Err(VarlistError::NotFound("nope".into())));
        assert_eq!(VarlistError::Ambiguous("x".into()).return_code(), 111);
        assert_eq!(VarlistError::NotFound("n".into()).return_code(), 111);
        assert_eq!(VarlistError::NoMatch.return_code(), 111);
    }

    #[test]
    fn wildcards() {
        assert_eq!(resolve("x*"), Ok(strings(&["x1", "x2"])));
        assert_eq!(resolve("?pg"), Ok(strings(&["mpg"])));
        assert_eq!(resolve("*e*"), Ok(strings(&["price", "weight", "foreign"])));
        assert_eq!(resolve("z*"), Err(VarlistError::NoMatch));
    }

    #[test]
    fn ranges_and_all() {
        let expected = Ok(strings(&["mpg", "weight", "x1"]));
        assert_eq!(resolve("mpg-x1"), expected);
        assert_eq!(resolve("mpg - x1"), expected);
        assert_eq!(resolve("mpg -x1"), expected);
        assert!(resolve("we-pr").is_err());
        assert_eq!(resolve("_all").map(|v| v.len()), Ok(6));
    }
}
