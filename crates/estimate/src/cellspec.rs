use opendo_lang::StataError;

use crate::numfmt::valid_format;

#[derive(Clone, Debug)]
pub(crate) struct Element {
    pub name: String,
    pub format: Option<String>,
    pub star: bool,
    pub par: Option<(String, String)>,
}

pub(crate) type Column = Vec<Element>;

#[derive(Debug, Default)]
pub(crate) struct Stats {
    pub names: Vec<String>,
    pub labels: Vec<String>,
    pub formats: Vec<String>,
}

pub(crate) fn unquote(text: &str) -> &str {
    text.trim().trim_matches('"')
}

pub(crate) fn split_top(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut depth = 0usize;
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                word.push(c);
            }
            '(' if !quoted => {
                depth += 1;
                word.push(c);
            }
            ')' if !quoted => {
                depth = depth.saturating_sub(1);
                word.push(c);
            }
            c if c.is_whitespace() && !quoted && depth == 0 => {
                if !word.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
            }
            c => word.push(c),
        }
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

fn call(token: &str) -> (&str, Option<&str>) {
    match token.split_once('(') {
        Some((name, rest)) if !token.starts_with('"') => {
            (name, Some(rest.strip_suffix(')').unwrap_or(rest)))
        }
        _ => (token, None),
    }
}

fn bad(name: &str) -> StataError {
    StataError::new(198, format!("option {name}() incorrectly specified"))
}

fn element(token: &str) -> Result<Element, StataError> {
    let (name, argument) = call(token);
    let mut found = Element {
        name: name.to_string(),
        format: None,
        star: false,
        par: None,
    };
    for part in split_top(argument.unwrap_or("")) {
        match call(&part) {
            ("fmt", Some(list)) => {
                let first = list.split_whitespace().next().unwrap_or("");
                if !valid_format(first) {
                    return Err(bad("cells"));
                }
                found.format = Some(first.to_string());
            }
            ("star", _) => found.star = true,
            ("par", None) => found.par = Some(("(".to_string(), ")".to_string())),
            ("par", Some(pair)) => {
                let mut sides = split_top(pair).into_iter().map(|s| unquote(&s).to_string());
                let open = sides.next().unwrap_or_default();
                found.par = Some((open, sides.next().unwrap_or_default()));
            }
            _ => return Err(bad("cells")),
        }
    }
    Ok(found)
}

pub(crate) fn parse_cells(text: &str) -> Result<Vec<Column>, StataError> {
    split_top(text)
        .iter()
        .map(|token| match token.strip_prefix('"') {
            Some(inner) => split_top(inner.trim_end_matches('"'))
                .iter()
                .map(|part| element(part))
                .collect(),
            None => Ok(vec![element(token)?]),
        })
        .collect()
}

pub(crate) fn parse_stats(text: &str) -> Result<Stats, StataError> {
    let (names, rest) = text.split_once(',').unwrap_or((text, ""));
    let mut stats = Stats {
        names: split_top(names),
        ..Stats::default()
    };
    for part in split_top(rest) {
        let strings = |list: &str| {
            split_top(list)
                .iter()
                .map(|s| unquote(s).to_string())
                .collect()
        };
        match call(&part) {
            ("labels", Some(list)) => stats.labels = strings(list),
            ("fmt", Some(list)) => stats.formats = strings(list),
            _ => return Err(bad("stats")),
        }
    }
    if stats.formats.iter().any(|f| !valid_format(f)) {
        return Err(bad("stats"));
    }
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unquoted_cells_make_columns() {
        let columns = parse_cells("mean(fmt(2)) sd(fmt(2) par([ ]))").unwrap_or_default();
        assert_eq!(columns.len(), 2);
        assert_eq!(columns[1][0].par, Some(("[".to_string(), "]".to_string())));
        assert_eq!(columns[0][0].format.as_deref(), Some("2"));
    }

    #[test]
    fn quoted_cells_stack() {
        let columns = parse_cells("\"b(star) se(par)\" p").unwrap_or_default();
        assert_eq!(columns.len(), 2);
        assert_eq!(columns[0].len(), 2);
        assert!(columns[0][0].star);
    }

    #[test]
    fn stats_options() {
        let stats = parse_stats("N r2, labels(\"Obs\" \"R2\") fmt(0 3)").unwrap_or_default();
        assert_eq!(stats.names, ["N", "r2"]);
        assert_eq!(stats.labels, ["Obs", "R2"]);
        assert_eq!(stats.formats, ["0", "3"]);
    }
}
