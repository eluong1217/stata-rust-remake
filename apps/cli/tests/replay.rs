use std::fs;
use std::path::Path;

use opendo_cli::run_do;

const CASES: [&str; 23] = [
    "ttest_variants",
    "tabulate_percentages",
    "recode_rules",
    "egen_std_pctile",
    "inlist_inrange",
    "numlabel_add",
    "tabulate_summarize",
    "e_sample",
    "logit_probit_factor",
    "collapse_weights",
    "infix_inline",
    "margins_regress",
    "margins_binary",
    "data_editor_commands",
    "export_excel",
    "frames_put_change",
    "graphics_core",
    "import_sas_spss",
    "import_delimited_ranges",
    "import_delimited_types",
    "import_delimited_quotes",
    "insheet_outsheet",
    "export_delimited_options",
];
const PLACEHOLDER: &str = "NEEDS_STATA_OUTPUT";

fn is_input_end(line: &str) -> bool {
    let trimmed = line.trim();
    trimmed == "end" || trimmed.ends_with(". end")
}

fn round_stored_result(line: &str) -> String {
    let stored = line.trim_start().starts_with("r(");
    let Some((name, value)) = line.split_once(" = ").filter(|_| stored) else {
        return line.to_string();
    };
    match value.trim().parse::<f64>() {
        Ok(number) => format!("{name} = {number:.10e}"),
        Err(_) => line.to_string(),
    }
}

fn normalize_session(line: &str) -> String {
    let full_width_rule = line.len() >= 79 && line.bytes().all(|byte| byte == b'-');
    if full_width_rule {
        return "<rule>".to_string();
    }
    match line.get(..20).filter(|_| line.starts_with(" vars:")) {
        Some(count) => count.to_string(),
        None => round_stored_result(line),
    }
}

fn keep_content(lines: Vec<String>) -> Vec<String> {
    lines
        .into_iter()
        .map(|line| normalize_session(&line))
        .filter(|line| {
            !line.trim().is_empty() && line.trim() != "." && !line.starts_with(". log close")
        })
        .collect()
}

fn normalize_expected(log: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut in_data = false;
    let mut started = false;
    for line in log.lines() {
        started = started || line.starts_with(". ");
        if !started {
            continue;
        }
        if line == "end of do-file" {
            break;
        }
        if in_data {
            in_data = !is_input_end(line);
            continue;
        }
        in_data = line.starts_with(". input");
        lines.push(line.to_string());
    }
    keep_content(lines)
}

fn replay(name: &str) -> Result<(), String> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/corpus")
        .join(name);
    let log = fs::read_to_string(source.join("expected.log")).map_err(|e| e.to_string())?;
    if log.starts_with(PLACEHOLDER) {
        return Ok(());
    }
    let scratch = std::env::temp_dir().join(format!("opendo_replay_{name}_{}", std::process::id()));
    fs::create_dir_all(&scratch).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(&source).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        fs::copy(entry.path(), scratch.join(entry.file_name())).map_err(|e| e.to_string())?;
    }
    std::env::set_current_dir(&scratch).map_err(|e| e.to_string())?;
    let (mut output, result) = run_do(Path::new("case.do"));
    if let Err(error) = result {
        output.push_str(&format!("{}\nr({});\n", error.message, error.rc));
    }
    let actual = keep_content(output.lines().map(str::to_string).collect());
    let expected = normalize_expected(&log);
    if actual == expected {
        Ok(())
    } else {
        Err(format!(
            "{name}\n  actual: {actual:?}\n  expected: {expected:?}"
        ))
    }
}

#[test]
fn committed_stata_logs_replay() {
    let home = std::env::current_dir().unwrap();
    let failures: Vec<String> = CASES.iter().filter_map(|name| replay(name).err()).collect();
    std::env::set_current_dir(home).unwrap();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
