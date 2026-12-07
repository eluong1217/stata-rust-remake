use opendo_commands::selected_rows;
use opendo_data::{validate_name, Dataset};
use opendo_lang::{Command, StataError};

pub(super) fn quote(text: &str) -> Result<String, StataError> {
    if text.contains(['\n', '\r', '\0']) {
        return Err(StataError::new(198, "Enter a single line of text"));
    }
    if !text.contains('"') {
        return Ok(format!("\"{text}\""));
    }
    if text.contains("`\"") || text.contains("\"'") {
        return Err(StataError::new(
            198,
            "Text contains a compound quote delimiter",
        ));
    }
    Ok(format!("`\"{text}\"'"))
}

pub(super) fn replace(
    name: &str,
    row: usize,
    value: &str,
    is_string: bool,
) -> Result<String, StataError> {
    let value = if is_string {
        quote(value)?
    } else {
        let value = value.trim();
        match value.as_bytes() {
            [] | [b'.'] => ".".to_owned(),
            [b'.', b'a'..=b'z'] => value.to_owned(),
            _ if value.parse::<f64>().is_ok_and(f64::is_finite) => value.to_owned(),
            _ => return Err(StataError::new(198, "Enter a number or a missing value")),
        }
    };
    Ok(format!("replace {name} = {value} in {}", row + 1))
}

pub(super) fn add_row(observations: usize) -> String {
    format!("set obs {}", observations + 1)
}

pub(super) fn add_column(name: &str, is_string: bool) -> Result<String, StataError> {
    let name = checked_name(name)?;
    Ok(if is_string {
        format!("generate str1 {name} = \"\"")
    } else {
        format!("generate {name} = .")
    })
}

pub(super) fn sort(name: &str) -> String {
    format!("sort {name}")
}

pub(super) fn label(name: &str, label: &str) -> Result<String, StataError> {
    Ok(format!("label variable {name} {}", quote(label)?))
}

pub(super) fn rename(name: &str, new_name: &str) -> Result<String, StataError> {
    Ok(format!("rename {name} {}", checked_name(new_name)?))
}

fn checked_name(name: &str) -> Result<&str, StataError> {
    let name = name.trim();
    validate_name(name)
        .map_err(|error| StataError::new(i32::from(error.return_code()), error.to_string()))?;
    Ok(name)
}

pub(super) fn filter_rows(
    data: &Dataset,
    expression: &str,
) -> Result<Option<Vec<usize>>, StataError> {
    let text = expression.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let condition = match text.split_once(char::is_whitespace) {
        Some(("if", condition)) => condition.trim(),
        _ => text,
    };
    let command = Command {
        if_exp: Some(condition.to_owned()),
        ..Default::default()
    };
    let mask = selected_rows(&command, data)?;
    Ok(Some(
        mask.into_iter()
            .enumerate()
            .filter_map(|(row, include)| include.then_some(row))
            .collect(),
    ))
}

pub(super) fn selection_status(row: usize, column: usize, name: &str) -> String {
    format!("Selected: Row {}, Col {} ({name})", row + 1, column + 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::Shell;

    #[test]
    fn numeric_cell() -> Result<(), StataError> {
        assert_eq!(
            replace("price", 2, " 42.5 ", false)?,
            "replace price = 42.5 in 3"
        );
        assert!(replace("price", 2, "42 if 1", false).is_err());
        Ok(())
    }

    #[test]
    fn string_cell() -> Result<(), StataError> {
        assert_eq!(
            replace("make", 2, "AMC Spirit", true)?,
            "replace make = \"AMC Spirit\" in 3"
        );
        assert_eq!(
            replace("make", 2, "  A \"quote\"  ", true)?,
            "replace make = `\"  A \"quote\"  \"' in 3"
        );
        Ok(())
    }

    #[test]
    fn missing_cell() -> Result<(), StataError> {
        for value in ["", "."] {
            assert_eq!(replace("rep78", 2, value, false)?, "replace rep78 = . in 3");
        }
        assert_eq!(replace("rep78", 2, ".a", false)?, "replace rep78 = .a in 3");
        assert_eq!(replace("make", 2, "", true)?, "replace make = \"\" in 3");
        Ok(())
    }

    #[test]
    fn add_row_command() {
        assert_eq!(add_row(74), "set obs 75");
    }

    #[test]
    fn add_column_command() -> Result<(), StataError> {
        assert_eq!(add_column("price", false)?, "generate price = .");
        assert_eq!(add_column("make", true)?, "generate str1 make = \"\"");
        Ok(())
    }

    #[test]
    fn sort_command() {
        assert_eq!(sort("price"), "sort price");
    }

    #[test]
    fn label_command() -> Result<(), StataError> {
        assert_eq!(
            label("rep78", "Repair record 1978")?,
            "label variable rep78 \"Repair record 1978\""
        );
        Ok(())
    }

    #[test]
    fn rename_command() -> Result<(), StataError> {
        assert_eq!(rename("rep78", "repair")?, "rename rep78 repair");
        assert!(rename("rep78", "repair other").is_err());
        Ok(())
    }

    #[test]
    fn filter_preserves_original_row_indices() -> Result<(), StataError> {
        let mut shell = Shell::default();
        shell.run("set obs 5");
        shell.run("generate price = _n");
        shell.run("generate foreign = mod(_n, 2)");
        assert_eq!(
            filter_rows(shell.data(), "if price > 2 & foreign == 1")?,
            Some(vec![2, 4])
        );
        assert_eq!(filter_rows(shell.data(), "price > 8")?, Some(vec![]));
        assert_eq!(filter_rows(shell.data(), "  ")?, None);
        assert!(filter_rows(shell.data(), "if price >").is_err());
        assert!(filter_rows(shell.data(), "unknown > 0").is_err());
        assert!(filter_rows(shell.data(), "\"text\"").is_err());
        Ok(())
    }

    #[test]
    fn selection_status_has_one_based_coordinates() {
        assert_eq!(
            selection_status(2, 3, "rep78"),
            "Selected: Row 3, Col 4 (rep78)"
        );
    }
}
