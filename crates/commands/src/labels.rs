use std::collections::BTreeMap;

use opendo_data::validate_name;
use opendo_lang::{Command, Context, StataError};

use crate::select::{data_error, invalid_syntax, resolve_names, varlist_required};
use crate::state::DataState;
use crate::{Registry, StataCommand};

const MAX_LABEL_LENGTH: usize = 80;
const DATASET_NOTES: &str = "_dta";
const SUBCOMMANDS: [(&str, usize); 6] = [
    ("variable", 3),
    ("define", 3),
    ("values", 3),
    ("list", 1),
    ("drop", 3),
    ("data", 3),
];

pub fn register_labels(registry: &mut Registry<DataState>) {
    registry.register(Box::new(Label));
    registry.register(Box::new(Notes));
    registry.register(Box::new(NoteColon("notes:")));
    registry.register(Box::new(NoteColon("note:")));
    registry.register(Box::new(Format));
    registry.register(Box::new(Numlabel));
}

struct Token {
    text: String,
}

fn tokens(text: &str) -> Result<Vec<Token>, StataError> {
    let mut result = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let (token, remainder) = if let Some(body) = rest.strip_prefix("`\"") {
            quoted_token(body, "\"'")?
        } else if let Some(body) = rest.strip_prefix('"') {
            quoted_token(body, "\"")?
        } else {
            let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
            (
                Token {
                    text: rest[..end].to_string(),
                },
                &rest[end..],
            )
        };
        result.push(token);
        rest = remainder.trim_start();
    }
    Ok(result)
}

fn quoted_token<'a>(body: &'a str, closer: &str) -> Result<(Token, &'a str), StataError> {
    let end = body
        .find(closer)
        .ok_or_else(|| StataError::new(198, "unmatched quote"))?;
    let token = Token {
        text: body[..end].to_string(),
    };
    Ok((token, &body[end + closer.len()..]))
}

fn split_options(text: &str) -> (&str, Vec<String>) {
    let mut in_quote = false;
    for (index, c) in text.char_indices() {
        match c {
            '"' => in_quote = !in_quote,
            ',' if !in_quote => {
                let words = text[index + 1..]
                    .split_whitespace()
                    .map(str::to_string)
                    .collect();
                return (&text[..index], words);
            }
            _ => {}
        }
    }
    (text, Vec::new())
}

fn subcommand(word: &str) -> Option<&'static str> {
    SUBCOMMANDS
        .iter()
        .find(|(full, minimum)| word.len() >= *minimum && full.starts_with(word))
        .map(|(full, _)| *full)
}

struct Label;

impl StataCommand<DataState> for Label {
    fn name(&self) -> &'static str {
        "label"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "variable|define|values|list|drop|data ..."
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        let (body, options) = split_options(&command.raw);
        let body = body.trim_start();
        let (word, rest) = body.split_once(char::is_whitespace).unwrap_or((body, ""));
        match subcommand(word) {
            Some("variable") => label_variable(rest, state),
            Some("define") => label_define(rest, &options, state),
            Some("values") => label_values(rest, state),
            Some("list") => label_list(rest, state),
            Some("drop") => label_drop(rest, state),
            Some("data") => label_data(rest, state),
            _ => Err(invalid_syntax()),
        }
    }
}

fn label_text(rest: &str) -> Result<String, StataError> {
    let parts = tokens(rest)?;
    let text = match parts.as_slice() {
        [] => String::new(),
        [only] => only.text.clone(),
        _ => rest.trim().to_string(),
    };
    if text.chars().count() > MAX_LABEL_LENGTH {
        return Err(StataError::new(198, "label too long"));
    }
    Ok(text)
}

fn label_variable(rest: &str, state: &mut DataState) -> Result<(), StataError> {
    let rest = rest.trim_start();
    let (name, text) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    if name.is_empty() {
        return Err(varlist_required());
    }
    let resolved = resolve_names(name, &state.data)?;
    let [target] = resolved.as_slice() else {
        return Err(invalid_syntax());
    };
    let text = label_text(text)?;
    state
        .data
        .variable_mut(target)
        .map_err(data_error)?
        .set_label(text);
    state.changed = true;
    Ok(())
}

fn label_data(rest: &str, state: &mut DataState) -> Result<(), StataError> {
    let text = label_text(rest)?;
    state.data.set_label(text);
    state.changed = true;
    Ok(())
}

fn label_define(rest: &str, options: &[String], state: &mut DataState) -> Result<(), StataError> {
    if let Some(unknown) = options
        .iter()
        .find(|option| !["add", "modify", "replace", "nofix"].contains(&option.as_str()))
    {
        return Err(StataError::new(
            198,
            format!("option {unknown} not allowed"),
        ));
    }
    let has = |name: &str| options.iter().any(|option| option == name);
    let parts = tokens(rest)?;
    let Some((name, pairs)) = parts.split_first() else {
        return Err(invalid_syntax());
    };
    validate_name(&name.text).map_err(data_error)?;
    if pairs.len() % 2 != 0 {
        return Err(invalid_syntax());
    }
    let mut entries = Vec::new();
    for pair in pairs.chunks(2) {
        let value: i32 = pair[0]
            .text
            .parse()
            .map_err(|_| StataError::new(198, "invalid label value"))?;
        entries.push((value, pair[1].text.clone()));
    }
    let existing = state.data.value_labels().get(&name.text).cloned();
    let mut table = match existing {
        Some(_) if has("replace") => BTreeMap::new(),
        Some(table) if has("add") || has("modify") => table,
        Some(_) => {
            return Err(StataError::new(
                110,
                format!("{} already defined", name.text),
            ))
        }
        None => BTreeMap::new(),
    };
    for (value, text) in entries {
        if has("add") && !has("modify") && table.contains_key(&value) {
            return Err(StataError::new(180, "value already labeled"));
        }
        table.insert(value, text);
    }
    state.data.set_value_label_table(name.text.clone(), table);
    state.changed = true;
    Ok(())
}

fn label_values(rest: &str, state: &mut DataState) -> Result<(), StataError> {
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let (varlist, label) = match parts.as_slice() {
        [] => return Err(varlist_required()),
        [only] => (*only, None),
        [varlist, label] => (*varlist, Some(*label)),
        _ => return Err(invalid_syntax()),
    };
    let label = label.filter(|name| *name != ".");
    if let Some(name) = label {
        validate_name(name).map_err(data_error)?;
    }
    let names = resolve_names(varlist, &state.data)?;
    for name in &names {
        if label.is_some() && state.data.is_string(name).map_err(data_error)? {
            return Err(StataError::new(109, "type mismatch"));
        }
    }
    for name in &names {
        state
            .data
            .variable_mut(name)
            .map_err(data_error)?
            .set_value_label(label.map(str::to_string));
    }
    state.changed = true;
    Ok(())
}

fn label_list(rest: &str, state: &mut DataState) -> Result<(), StataError> {
    let tables = state.data.value_labels().clone();
    let mut names: Vec<String> = rest.split_whitespace().map(str::to_string).collect();
    if names.is_empty() {
        names = tables.keys().cloned().collect();
    }
    if let Some(missing) = names.iter().find(|name| !tables.contains_key(*name)) {
        return Err(StataError::new(111, format!("label {missing} not found")));
    }
    for name in names {
        state.print(&format!("{name}:"));
        for (value, text) in &tables[&name] {
            state.print(&format!("{value:>12} {text}"));
        }
    }
    Ok(())
}

fn label_drop(rest: &str, state: &mut DataState) -> Result<(), StataError> {
    let mut names: Vec<String> = rest.split_whitespace().map(str::to_string).collect();
    if names.is_empty() {
        return Err(invalid_syntax());
    }
    if names == ["_all"] {
        names = state.data.value_labels().keys().cloned().collect();
    }
    if let Some(missing) = names
        .iter()
        .find(|name| !state.data.value_labels().contains_key(*name))
    {
        return Err(StataError::new(111, format!("label {missing} not found")));
    }
    for name in &names {
        state.data.remove_value_label_table(name);
    }
    state.changed = true;
    Ok(())
}

struct Numlabel;

impl StataCommand<DataState> for Numlabel {
    fn name(&self) -> &'static str {
        "numlabel"
    }
    fn min_abbrev(&self) -> usize {
        8
    }
    fn syntax(&self) -> &'static str {
        "[lblname-list], add|remove [mask(str) force detail]"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        let (body, option_text) = command
            .raw
            .split_once(',')
            .ok_or_else(|| StataError::new(198, "option add or remove required"))?;
        let mut mask = "#. ".to_string();
        let (mut add, mut remove, mut force) = (false, false, false);
        let mut rest = option_text.trim();
        while !rest.is_empty() {
            let end = rest
                .find(|c: char| c.is_whitespace() || c == '(')
                .unwrap_or(rest.len());
            let (word, tail) = rest.split_at(end);
            rest = tail;
            if let Some(inner) = rest.strip_prefix('(') {
                let close = inner
                    .rfind(')')
                    .ok_or_else(|| StataError::new(198, "unmatched parenthesis"))?;
                if word.is_empty() || !"mask".starts_with(word) {
                    return Err(StataError::new(198, format!("option {word} not allowed")));
                }
                mask = inner[..close].trim_matches('"').to_string();
                rest = inner[close + 1..].trim_start();
                continue;
            }
            rest = rest.trim_start();
            match word {
                "add" => add = true,
                "remove" => remove = true,
                "force" => force = true,
                "detail" => {}
                _ => return Err(StataError::new(198, format!("option {word} not allowed"))),
            }
        }
        if add == remove {
            return Err(StataError::new(198, "specify add or remove"));
        }
        if !mask.contains('#') {
            return Err(StataError::new(198, "mask() must contain #"));
        }
        let mut names: Vec<String> = body.split_whitespace().map(str::to_string).collect();
        if names.is_empty() || names == ["_all"] {
            names = state.data.value_labels().keys().cloned().collect();
        }
        if let Some(missing) = names
            .iter()
            .find(|name| !state.data.value_labels().contains_key(*name))
        {
            return Err(StataError::new(111, format!("label {missing} not found")));
        }
        let mut modified = false;
        for name in names {
            let mut table = state.data.value_labels()[&name].clone();
            let before = table.clone();
            for (value, text) in table.iter_mut() {
                let prefix = mask.replace('#', &value.to_string());
                if add {
                    if force || !text.starts_with(&prefix) {
                        text.insert_str(0, &prefix);
                    }
                } else if let Some(stripped) = text.strip_prefix(&prefix) {
                    *text = stripped.to_string();
                }
            }
            modified |= table != before;
            state.data.set_value_label_table(name, table);
        }
        if modified {
            state.changed = true;
        } else {
            state.print("(no value label to be modified)");
        }
        Ok(())
    }
}

struct NoteColon(&'static str);

impl StataCommand<DataState> for NoteColon {
    fn name(&self) -> &'static str {
        self.0
    }
    fn min_abbrev(&self) -> usize {
        self.0.len()
    }
    fn syntax(&self) -> &'static str {
        ": text"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        add_note(DATASET_NOTES, &command.raw, state)
    }
}

struct Notes;

impl StataCommand<DataState> for Notes {
    fn name(&self) -> &'static str {
        "notes"
    }
    fn min_abbrev(&self) -> usize {
        4
    }
    fn syntax(&self) -> &'static str {
        "[_dta|varname]: text | list [varlist] | drop varlist"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        let raw = command.raw.trim();
        if let Some((target, text)) = raw.split_once(':') {
            return add_note(target.trim(), text, state);
        }
        let (word, rest) = raw.split_once(char::is_whitespace).unwrap_or((raw, ""));
        match word {
            "drop" => drop_notes(rest, state),
            "list" => list_notes(rest, state),
            _ => list_notes(raw, state),
        }
    }
}

fn add_note(target: &str, text: &str, state: &mut DataState) -> Result<(), StataError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(invalid_syntax());
    }
    if target == DATASET_NOTES {
        state.data.add_note(text);
    } else {
        let resolved = resolve_names(target, &state.data)?;
        let [name] = resolved.as_slice() else {
            return Err(invalid_syntax());
        };
        state
            .data
            .variable_mut(name)
            .map_err(data_error)?
            .add_note(text);
    }
    state.changed = true;
    Ok(())
}

fn note_targets(rest: &str, state: &DataState) -> Result<Vec<String>, StataError> {
    if rest.trim().is_empty() {
        let mut targets = vec![DATASET_NOTES.to_string()];
        targets.extend(state.data.variable_names().map(str::to_string));
        return Ok(targets);
    }
    let mut targets = Vec::new();
    for word in rest.split_whitespace() {
        if word == DATASET_NOTES {
            targets.push(word.to_string());
        } else {
            targets.extend(resolve_names(word, &state.data)?);
        }
    }
    Ok(targets)
}

fn notes_of(state: &DataState, target: &str) -> Result<Vec<String>, StataError> {
    if target == DATASET_NOTES {
        return Ok(state.data.notes().to_vec());
    }
    let variable = state.data.variable(target).map_err(data_error)?;
    Ok(variable.notes().to_vec())
}

fn list_notes(rest: &str, state: &mut DataState) -> Result<(), StataError> {
    for target in note_targets(rest, state)? {
        let notes = notes_of(state, &target)?;
        if notes.is_empty() {
            continue;
        }
        state.print("");
        state.print(&format!("{target}:"));
        for (index, note) in notes.iter().enumerate() {
            state.print(&format!("{:>3}.  {note}", index + 1));
        }
    }
    Ok(())
}

fn drop_notes(rest: &str, state: &mut DataState) -> Result<(), StataError> {
    if rest.trim().is_empty() {
        return Err(varlist_required());
    }
    for target in note_targets(rest, state)? {
        if target == DATASET_NOTES {
            state.data.clear_notes();
        } else {
            state
                .data
                .variable_mut(&target)
                .map_err(data_error)?
                .clear_notes();
        }
    }
    state.changed = true;
    Ok(())
}

struct Format;

impl StataCommand<DataState> for Format {
    fn name(&self) -> &'static str {
        "format"
    }
    fn min_abbrev(&self) -> usize {
        3
    }
    fn syntax(&self) -> &'static str {
        "varlist %fmt"
    }
    fn run(
        &self,
        command: &Command,
        state: &mut DataState,
        _context: Context,
    ) -> Result<(), StataError> {
        let words: Vec<&str> = command.raw.split_whitespace().collect();
        let Some(position) = words.iter().position(|word| word.starts_with('%')) else {
            return Err(invalid_syntax());
        };
        let format = words[position];
        let varlist = [&words[..position], &words[position + 1..]].concat();
        if varlist.is_empty() {
            return Err(varlist_required());
        }
        let mut names = Vec::new();
        for word in varlist {
            names.extend(resolve_names(word, &state.data)?);
        }
        for name in &names {
            let is_string = state.data.is_string(name).map_err(data_error)?;
            if !valid_format(format, is_string) {
                return Err(StataError::new(120, "invalid %format"));
            }
        }
        for name in &names {
            state
                .data
                .variable_mut(name)
                .map_err(data_error)?
                .set_format(format);
        }
        state.changed = true;
        Ok(())
    }
}

fn split_digits(text: &str) -> (&str, &str) {
    text.split_at(
        text.find(|c: char| !c.is_ascii_digit())
            .unwrap_or(text.len()),
    )
}

fn valid_format(format: &str, is_string: bool) -> bool {
    let Some(body) = format.strip_prefix('%') else {
        return false;
    };
    if is_string {
        let (width, kind) = split_digits(body.strip_prefix('-').unwrap_or(body));
        return !width.is_empty() && kind == "s";
    }
    if let Some(date) = body.strip_prefix('t') {
        return date.starts_with(['c', 'C', 'd', 'w', 'm', 'q', 'h', 'g', 'y']);
    }
    let (width, tail) = split_digits(body.trim_start_matches(['-', '0', ',', '~']));
    let (has_decimals, kind) = match tail.strip_prefix('.') {
        Some(after) => {
            let (decimals, kind) = split_digits(after);
            (!decimals.is_empty(), kind)
        }
        None => (true, tail),
    };
    !width.is_empty() && has_decimals && matches!(kind, "e" | "f" | "g" | "fc" | "gc")
}

#[cfg(test)]
mod tests {
    use super::valid_format;

    #[test]
    fn format_validation() {
        for good in [
            "%9.0g",
            "%-9.2f",
            "%12.2fc",
            "%td",
            "%tcDDmonYY",
            "%09.2f",
            "%10e",
        ] {
            assert!(valid_format(good, false), "{good}");
        }
        for bad in ["%s", "%9.g", "9.0g", "%9.0x", "%.2f"] {
            assert!(!valid_format(bad, false), "{bad}");
        }
        assert!(valid_format("%-12s", true));
        assert!(!valid_format("%9.0g", true));
    }
}
