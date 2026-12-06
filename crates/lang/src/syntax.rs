use crate::control::{parse_numlist, split_word};
use crate::macros::format_number;
use crate::parser::{parse_command, Command};
use crate::runtime::StataError;

pub(crate) type Expand<'a> = dyn FnMut(&str) -> Result<Vec<String>, StataError> + 'a;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Positional {
    Varlist,
    Varname,
    NewVars,
    Words,
    Anything,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Flag,
    Text,
    Integer,
    Real,
    Varlist,
    Varname,
    Numlist,
    Passthru,
}

struct Opt {
    local: String,
    min: usize,
    required: bool,
    kind: Kind,
    default: Option<String>,
}

#[derive(Default)]
struct Spec {
    positional: Option<(Positional, bool)>,
    if_clause: Option<bool>,
    in_clause: Option<bool>,
    using: Option<bool>,
    options: Vec<Opt>,
    rest: bool,
    min_vars: usize,
    max_vars: Option<usize>,
}

fn bad(message: &str) -> StataError {
    StataError::new(198, message)
}

fn split_top(text: &str, separator: char) -> (&str, Option<&str>) {
    let mut depth = 0i32;
    for (index, c) in text.char_indices() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth -= 1,
            c if c == separator && depth == 0 => return (&text[..index], Some(&text[index + 1..])),
            _ => {}
        }
    }
    (text, None)
}

fn groups(text: &str) -> Vec<(String, bool)> {
    let mut items = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        if let Some(inner) = rest.strip_prefix('[') {
            let close = matching_bracket(inner);
            items.push((inner[..close].to_string(), false));
            rest = inner[(close + 1).min(inner.len())..].trim_start();
        } else {
            let end = word_end(rest);
            items.push((rest[..end].to_string(), true));
            rest = rest[end..].trim_start();
        }
    }
    items
}

fn matching_bracket(text: &str) -> usize {
    let mut depth = 0i32;
    for (index, c) in text.char_indices() {
        match c {
            '[' => depth += 1,
            ']' if depth == 0 => return index,
            ']' => depth -= 1,
            _ => {}
        }
    }
    text.len()
}

fn word_end(text: &str) -> usize {
    let mut depth = 0i32;
    for (index, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            c if c.is_whitespace() && depth == 0 => return index,
            _ => {}
        }
    }
    text.len()
}

fn words(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let end = word_end(rest);
        out.push(&rest[..end]);
        rest = rest[end..].trim_start();
    }
    out
}

fn parse_spec(text: &str) -> Result<Spec, StataError> {
    let (main, options) = split_top(text, ',');
    let mut spec = Spec::default();
    let mut sections: Vec<(String, bool)> = Vec::new();
    if let Some(options) = options {
        sections.push((options.to_string(), true));
    }
    for (group, required) in groups(main) {
        if let Some(options) = group.trim_start().strip_prefix(',') {
            sections.push((options.to_string(), false));
            continue;
        }
        for word in words(&group) {
            let name = word.split('(').next().unwrap_or(word);
            let positional = match name {
                "varlist" => Some(Positional::Varlist),
                "varname" => Some(Positional::Varname),
                "newvarlist" | "newvarname" => Some(Positional::NewVars),
                "namelist" | "name" => Some(Positional::Words),
                "anything" => Some(Positional::Anything),
                _ => None,
            };
            match name {
                "if" => spec.if_clause = Some(required),
                "in" => spec.in_clause = Some(required),
                "using" | "using/" => spec.using = Some(required),
                name if name.ends_with("weight") => {}
                _ => match positional {
                    Some(kind) => {
                        spec.positional = Some((kind, required));
                        (spec.min_vars, spec.max_vars) = count_bounds(word);
                    }
                    None => return Err(bad(&format!("syntax spec: unknown item {name}"))),
                },
            }
        }
    }
    for (text, honor_required) in sections {
        for (group, required) in groups(&text) {
            for word in words(&group) {
                if word == "*" {
                    spec.rest = true;
                } else {
                    spec.options
                        .push(parse_option(word, required && honor_required)?);
                }
            }
        }
    }
    Ok(spec)
}

fn count_bounds(word: &str) -> (usize, Option<usize>) {
    let bound = |key: &str| {
        word.split(|c: char| c.is_whitespace() || c == '(' || c == ')')
            .find_map(|part| part.strip_prefix(key))
            .and_then(|n| n.parse().ok())
    };
    (bound("min=").unwrap_or(0), bound("max="))
}

fn parse_option(word: &str, required: bool) -> Result<Opt, StataError> {
    let (name, kind_text) = match word.split_once('(') {
        Some((name, rest)) => (name, Some(rest.trim_end_matches(')'))),
        None => (word, None),
    };
    let min = name.chars().take_while(|c| c.is_uppercase()).count();
    let (kind, default) = match kind_text {
        None => (Kind::Flag, None),
        Some(text) => {
            let (kind_word, tail) = split_word(text);
            let default = (!tail.is_empty()).then(|| tail.to_string());
            let kind = match kind_word {
                "string" | "name" | "namelist" => Kind::Text,
                "integer" => Kind::Integer,
                "real" => Kind::Real,
                "varlist" => Kind::Varlist,
                "varname" => Kind::Varname,
                "numlist" => Kind::Numlist,
                "passthru" => Kind::Passthru,
                other => return Err(bad(&format!("syntax spec: unknown option type {other}"))),
            };
            (
                kind,
                default.filter(|_| matches!(kind, Kind::Integer | Kind::Real)),
            )
        }
    };
    Ok(Opt {
        local: name.to_lowercase(),
        min: min.max(1),
        required,
        kind,
        default,
    })
}

fn matches_option(option: &Opt, given: &str) -> bool {
    given.len() >= option.min && option.local.starts_with(&given.to_lowercase())
}

pub(crate) fn apply(
    spec_text: &str,
    zero: &str,
    expand: &mut Expand<'_>,
) -> Result<Vec<(String, String)>, StataError> {
    let spec = parse_spec(spec_text)?;
    let command =
        parse_command(&format!("x {zero}"), 0).map_err(|error| bad(&error.kind.to_string()))?;
    let mut locals = Vec::new();
    positional(&spec, &command, expand, &mut locals)?;
    clause(&spec.if_clause, "if", &command.if_exp, &mut locals)?;
    clause(&spec.in_clause, "in", &command.in_range, &mut locals)?;
    options(&spec, &command, expand, &mut locals)?;
    Ok(locals)
}

fn clause(
    allowed: &Option<bool>,
    word: &str,
    given: &Option<String>,
    locals: &mut Vec<(String, String)>,
) -> Result<(), StataError> {
    match (allowed, given) {
        (None, Some(_)) => Err(StataError::new(101, format!("{word} not allowed"))),
        (Some(true), None) => Err(StataError::new(100, format!("{word} required"))),
        (_, Some(text)) => {
            locals.push((word.to_string(), format!("{word} {text}")));
            Ok(())
        }
        (Some(_), None) => {
            locals.push((word.to_string(), String::new()));
            Ok(())
        }
        (None, None) => Ok(()),
    }
}

fn positional(
    spec: &Spec,
    command: &Command,
    expand: &mut Expand<'_>,
    locals: &mut Vec<(String, String)>,
) -> Result<(), StataError> {
    let (before, after) = match command.arguments.split_once(" using ") {
        Some((before, after)) => (before.trim(), Some(after.trim())),
        None => match command.arguments.strip_prefix("using ") {
            Some(after) => ("", Some(after.trim())),
            None => (command.arguments.trim(), None),
        },
    };
    match (spec.using, after) {
        (None, Some(_)) => return Err(StataError::new(101, "using not allowed")),
        (Some(true), None) => return Err(StataError::new(100, "using required")),
        (Some(_), _) => locals.push(("using".into(), after.unwrap_or("").trim_matches('"').into())),
        (None, None) => {}
    }
    let Some((kind, required)) = spec.positional else {
        return match before.is_empty() {
            true => Ok(()),
            false => Err(bad("invalid syntax")),
        };
    };
    if before.is_empty() {
        if required {
            return Err(StataError::new(100, "varlist required"));
        }
        locals.push((local_name(kind).into(), String::new()));
        return Ok(());
    }
    let value = match kind {
        Positional::Varlist | Positional::Varname => {
            let names = expand(before)?;
            if kind == Positional::Varname && names.len() != 1 {
                return Err(StataError::new(103, "too many variables specified"));
            }
            if names.len() < spec.min_vars {
                return Err(StataError::new(102, "too few variables specified"));
            }
            if spec.max_vars.is_some_and(|max| names.len() > max) {
                return Err(StataError::new(103, "too many variables specified"));
            }
            names.join(" ")
        }
        _ => before.to_string(),
    };
    locals.push((local_name(kind).into(), value));
    Ok(())
}

fn local_name(kind: Positional) -> &'static str {
    match kind {
        Positional::Varlist | Positional::Varname => "varlist",
        Positional::NewVars => "varlist",
        Positional::Words => "namelist",
        Positional::Anything => "anything",
    }
}

fn options(
    spec: &Spec,
    command: &Command,
    expand: &mut Expand<'_>,
    locals: &mut Vec<(String, String)>,
) -> Result<(), StataError> {
    let mut values: Vec<Option<Option<String>>> = vec![None; spec.options.len()];
    let mut rest = Vec::new();
    for given in &command.options {
        let found = spec
            .options
            .iter()
            .position(|option| matches_option(option, &given.name));
        match found {
            Some(index) => values[index] = Some(given.argument.clone()),
            None if spec.rest => rest.push(match &given.argument {
                Some(argument) => format!("{}({argument})", given.name),
                None => given.name.clone(),
            }),
            None => return Err(bad(&format!("option {} not allowed", given.name))),
        }
    }
    for (option, value) in spec.options.iter().zip(values) {
        let text = option_value(option, value, expand)?;
        locals.push((option.local.clone(), text));
    }
    if spec.rest {
        locals.push(("options".into(), rest.join(" ")));
    }
    Ok(())
}

fn option_value(
    option: &Opt,
    value: Option<Option<String>>,
    expand: &mut Expand<'_>,
) -> Result<String, StataError> {
    let name = &option.local;
    let Some(argument) = value else {
        if option.required {
            return Err(bad(&format!("option {name} required")));
        }
        return Ok(option.default.clone().unwrap_or_default());
    };
    let incorrect = || bad(&format!("option {name}() incorrectly specified"));
    match (option.kind, argument) {
        (Kind::Flag, None) => Ok(name.clone()),
        (Kind::Flag, Some(_)) => Err(bad(&format!("option {name} not allowed with arguments"))),
        (_, None) => Err(bad(&format!("option {name}() requires an argument"))),
        (Kind::Text, Some(text)) => Ok(text),
        (Kind::Passthru, Some(text)) => Ok(format!("{name}({text})")),
        (Kind::Real, Some(text)) => text
            .trim()
            .parse::<f64>()
            .map(|_| text.trim().to_string())
            .map_err(|_| incorrect()),
        (Kind::Integer, Some(text)) => match text.trim().parse::<f64>() {
            Ok(number) if number.fract() == 0.0 => Ok(text.trim().to_string()),
            _ => Err(incorrect()),
        },
        (Kind::Varlist, Some(text)) => Ok(expand(&text)?.join(" ")),
        (Kind::Varname, Some(text)) => match expand(&text)?.as_slice() {
            [single] => Ok(single.clone()),
            _ => Err(StataError::new(103, "too many variables specified")),
        },
        (Kind::Numlist, Some(text)) => parse_numlist(&text)
            .map(|numbers| {
                numbers
                    .into_iter()
                    .map(format_number)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .map_err(|_| StataError::new(121, "invalid numlist")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(spec: &str, zero: &str) -> Result<Vec<(String, String)>, StataError> {
        let mut expand = |text: &str| -> Result<Vec<String>, StataError> {
            Ok(text
                .split_whitespace()
                .flat_map(|word| match word {
                    "_all" => vec!["a".to_string(), "b".to_string()],
                    other => vec![other.to_string()],
                })
                .collect())
        };
        apply(spec, zero, &mut expand)
    }

    fn get(locals: &[(String, String)], name: &str) -> String {
        locals
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| "<unset>".into())
    }

    #[test]
    fn varlist_clauses_and_options() {
        let spec = "varlist [if] [in] [, Detail Format(string) N(integer 5)]";
        let locals = run(spec, "_all if x > 0 in 1/3, det format(%9.2f)").unwrap();
        assert_eq!(get(&locals, "varlist"), "a b");
        assert_eq!(get(&locals, "if"), "if x > 0");
        assert_eq!(get(&locals, "in"), "in 1/3");
        assert_eq!(get(&locals, "detail"), "detail");
        assert_eq!(get(&locals, "format"), "%9.2f");
        assert_eq!(get(&locals, "n"), "5");
        let locals = run(spec, "a").unwrap();
        assert_eq!(get(&locals, "detail"), "");
        assert_eq!(get(&locals, "if"), "");
    }

    #[test]
    fn errors_carry_return_codes() {
        let rc = |spec: &str, zero: &str| run(spec, zero).unwrap_err().rc;
        assert_eq!(rc("varlist", ""), 100);
        assert_eq!(rc("[varlist]", "a if 1"), 101);
        assert_eq!(rc("[varlist] [, Detail]", "a, bogus"), 198);
        assert_eq!(rc("[varlist] [, N(integer 5)]", "a, n(2.5)"), 198);
        assert_eq!(rc("varname", "a b"), 103);
        assert_eq!(rc("varlist(numeric min=2)", "a"), 102);
        assert_eq!(rc("[varlist], Need(string)", "a"), 198);
    }

    #[test]
    fn using_numlist_and_leftover_options() {
        let locals = run("using/ [, L(numlist) *]", "using \"f.dta\", l(1/3) keep(x)").unwrap();
        assert_eq!(get(&locals, "using"), "f.dta");
        assert_eq!(get(&locals, "l"), "1 2 3");
        assert_eq!(get(&locals, "options"), "keep(x)");
    }
}
