use opendo_data::{Dataset, StorageType};

const RULE_WIDTH: usize = 115;
const MIN_NAME_WIDTH: usize = 16;
const TYPE_WIDTH: usize = 8;
const FORMAT_WIDTH: usize = 11;
const LABEL_WIDTH: usize = 11;
const SIDE_GAP: usize = 26;
const NUMBER_WIDTH: usize = 14;

pub fn describe(file: &str, dataset: &Dataset, timestamp: &str) -> String {
    let rule = "-".repeat(RULE_WIDTH);
    let name_width = dataset
        .variable_names()
        .map(|name| name.len() + 1)
        .max()
        .unwrap_or(0)
        .max(MIN_NAME_WIDTH);
    let mut out = format!("\nContains data from {file}\n");
    out += &header_line("  obs:", dataset.n_obs(), dataset.label());
    out += &header_line(" vars:", dataset.n_vars(), timestamp.trim());
    out += &header_line(" size:", size(dataset), notes_flag(dataset));
    out += &format!("{rule}\n");
    out += &format!("{:1$}storage   display    value\n", "", name_width - 2);
    out += &format!(
        "{:name_width$}{:TYPE_WIDTH$}{:FORMAT_WIDTH$}{:LABEL_WIDTH$}variable label\n",
        "variable name", "type", "format", "label"
    );
    out += &format!("{rule}\n");
    for variable in dataset.variables() {
        out += &format!(
            "{:name_width$}{:TYPE_WIDTH$}{:FORMAT_WIDTH$}{:LABEL_WIDTH$}{}\n",
            variable.name(),
            variable.storage_type().to_string(),
            variable.format(),
            variable.value_label().unwrap_or(""),
            variable.label()
        );
    }
    out += &format!("{rule}\n");
    out += &sorted_by(dataset);
    out
}

fn header_line(label: &str, number: usize, side: &str) -> String {
    let number = with_commas(number);
    format!("{label}{number:>NUMBER_WIDTH$}{:SIDE_GAP$}{side}\n", "")
}

fn sorted_by(dataset: &Dataset) -> String {
    let keys: String = dataset
        .sorted_by()
        .iter()
        .map(|key| format!("  {key}"))
        .collect();
    format!("Sorted by:{}\n", if keys.is_empty() { "  " } else { &keys })
}

fn size(dataset: &Dataset) -> usize {
    let width: usize = dataset
        .variables()
        .iter()
        .map(|variable| storage_width(variable.storage_type()))
        .sum();
    width * dataset.n_obs()
}

fn storage_width(storage: StorageType) -> usize {
    match storage {
        StorageType::Byte => 1,
        StorageType::Int => 2,
        StorageType::Long | StorageType::Float => 4,
        StorageType::Double | StorageType::StrL => 8,
        StorageType::Str(len) => usize::from(len),
    }
}

fn notes_flag(dataset: &Dataset) -> &'static str {
    if dataset.notes().is_empty() && !dataset.chars().contains_key("note0") {
        ""
    } else {
        "(_dta has notes)"
    }
}

fn with_commas(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}
