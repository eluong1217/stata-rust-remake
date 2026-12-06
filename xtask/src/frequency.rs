use opendo_lang::{logical_lines, parse_command};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Frequencies {
    pub files: usize,
    pub unparsed: usize,
    pub commands: BTreeMap<String, usize>,
    pub options: BTreeMap<String, usize>,
}

pub fn scan_source(source: &str, totals: &mut Frequencies) {
    totals.files += 1;
    let Ok(lines) = logical_lines(source) else {
        totals.unparsed += 1;
        return;
    };
    for line in lines {
        match parse_command(&line.text, line.start_line) {
            Ok(command) if !command.name.is_empty() => {
                for option in &command.options {
                    let key = format!("{} {}", command.name, option.name.to_lowercase());
                    *totals.options.entry(key).or_default() += 1;
                }
                *totals.commands.entry(command.name).or_default() += 1;
            }
            Ok(_) => {}
            Err(_) => totals.unparsed += 1,
        }
    }
}

fn do_files(dir: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            do_files(&path, found)?;
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("do"))
        {
            found.push(path);
        }
    }
    Ok(())
}

pub fn scan_dir(dir: &Path) -> io::Result<Frequencies> {
    let mut paths = Vec::new();
    do_files(dir, &mut paths)?;
    let mut totals = Frequencies::default();
    for path in paths {
        scan_source(&String::from_utf8_lossy(&fs::read(path)?), &mut totals);
    }
    Ok(totals)
}

fn table(out: &mut String, heading: &str, counts: &BTreeMap<String, usize>) {
    let mut rows: Vec<_> = counts.iter().collect();
    rows.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let _ = writeln!(
        out,
        "\n## {heading}\n\n| Rank | Name | Count |\n|---|---|---|"
    );
    for (rank, (name, count)) in rows.into_iter().enumerate() {
        let _ = writeln!(out, "| {} | `{}` | {} |", rank + 1, name, count);
    }
}

pub fn render_markdown(totals: &Frequencies) -> String {
    let mut out = String::from("# Command-frequency study\n\n");
    let _ = writeln!(
        out,
        "Files scanned: {}. Statements that failed to parse: {}.",
        totals.files, totals.unparsed
    );
    table(&mut out, "Commands", &totals.commands);
    table(&mut out, "Options by command", &totals.options);
    out
}

pub fn run(args: &[String]) -> i32 {
    let Some(dir) = args.first() else {
        eprintln!("usage: cargo xtask frequency <dir>");
        return 2;
    };
    match scan_dir(Path::new(dir)) {
        Ok(totals) => {
            print!("{}", render_markdown(&totals));
            0
        }
        Err(error) => {
            eprintln!("error: {dir}: {error}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_commands_and_options() {
        let mut totals = Frequencies::default();
        scan_source(
            "use x\nsummarize a, detail\nsummarize b, detail\nregress y x, robust\n",
            &mut totals,
        );
        let report = render_markdown(&totals);
        assert!(report.contains("| 1 | `summarize` | 2 |"));
        assert!(report.contains("| 2 | `regress` | 1 |"));
        assert!(report.contains("| 1 | `summarize detail` | 2 |"));
        assert!(report.contains("Files scanned: 1."));
    }

    #[test]
    fn scans_do_files_recursively() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        fs::write(dir.path().join("sub/a.do"), "list\n").unwrap();
        fs::write(dir.path().join("b.txt"), "drop\n").unwrap();
        let totals = scan_dir(dir.path()).unwrap();
        assert_eq!(totals.files, 1);
        assert_eq!(totals.commands.get("list"), Some(&1));
    }
}
