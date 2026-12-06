use crate::table::NAME_WIDTH;

pub(crate) enum Line {
    Header(String),
    Separator,
    Row { index: usize, label: String },
}

struct Entry {
    header: Option<String>,
    label: String,
}

enum Part {
    Level(String, String),
    Continuous(String, String),
}

fn ts_display(prefix: &str) -> String {
    let chars: Vec<char> = prefix.chars().collect();
    let mut out = String::new();
    for (i, &c) in chars.iter().enumerate() {
        out.push(c);
        if c.is_ascii_alphabetic() && chars.get(i + 1).is_some_and(|n| !n.is_ascii_digit()) {
            out.push('1');
        }
    }
    out
}

fn parse_part(text: &str) -> Part {
    if text.starts_with(|c: char| c.is_ascii_digit()) {
        if let Some((level, var)) = text.split_once('.') {
            return Part::Level(level.trim_end_matches('b').to_string(), var.to_string());
        }
    }
    let bare = text.strip_prefix("c.").unwrap_or(text);
    match bare.rfind('.') {
        Some(at) => Part::Continuous(bare[at + 1..].to_string(), bare[..=at].to_string()),
        None => Part::Continuous(bare.to_string(), String::new()),
    }
}

fn single(part: &Part) -> Entry {
    match part {
        Part::Level(level, var) => Entry {
            header: Some(var.clone()),
            label: format!("{level} "),
        },
        Part::Continuous(var, ts) if ts.is_empty() => Entry {
            header: None,
            label: var.clone(),
        },
        Part::Continuous(var, ts) => Entry {
            header: Some(var.clone()),
            label: ts_display(ts),
        },
    }
}

fn entry(name: &str) -> Entry {
    if !name.contains('.') && !name.contains('#') {
        return Entry {
            header: None,
            label: name.to_string(),
        };
    }
    let texts: Vec<&str> = name.split('#').collect();
    let parts: Vec<Part> = texts.iter().map(|text| parse_part(text)).collect();
    if let [part] = parts.as_slice() {
        return single(part);
    }
    let header = texts
        .iter()
        .zip(&parts)
        .map(|(text, part)| match part {
            Part::Level(_, var) => var.clone(),
            Part::Continuous(..) if text.starts_with("c.") => text.to_string(),
            Part::Continuous(..) => format!("c.{text}"),
        })
        .collect::<Vec<_>>()
        .join("#");
    let levels: Vec<&str> = parts
        .iter()
        .filter_map(|part| match part {
            Part::Level(level, _) => Some(level.as_str()),
            Part::Continuous(..) => None,
        })
        .collect();
    Entry {
        header: Some(header),
        label: format!("{} ", levels.join("#")),
    }
}

pub(crate) fn layout(names: &[String]) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut previous_header: Option<String> = None;
    for (index, name) in names.iter().enumerate() {
        let item = entry(name);
        if item.header.is_none() || item.header != previous_header {
            if index > 0 && (item.header.is_some() || previous_header.is_some()) {
                lines.push(Line::Separator);
            }
            if let Some(header) = &item.header {
                lines.push(Line::Header(header.clone()));
            }
        }
        lines.push(Line::Row {
            index,
            label: item.label,
        });
        previous_header = item.header;
    }
    lines
}

pub(crate) fn label_cell(text: &str) -> String {
    format!("{text:>NAME_WIDTH$} |")
}
