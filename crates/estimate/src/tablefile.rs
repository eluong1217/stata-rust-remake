#[derive(Clone, Default)]
pub(crate) struct Entry {
    pub text: String,
    pub stars: String,
}

impl Entry {
    pub fn plain(text: impl Into<String>) -> Entry {
        Entry {
            text: text.into(),
            stars: String::new(),
        }
    }
}

pub(crate) enum Line {
    Rule,
    Blank,
    Row(String, Vec<Entry>),
}

#[derive(Clone, Copy, Default)]
pub(crate) struct TexStyle {
    pub booktabs: bool,
    pub fragment: bool,
    pub nofloat: bool,
}

pub(crate) struct Grid {
    pub title: Option<String>,
    pub lines: Vec<Line>,
    pub columns: usize,
    pub notes: Vec<String>,
    pub legend: Vec<(String, String)>,
    pub star_pad: usize,
}

const MIN_MODEL_WIDTH: usize = 12;
const MIN_LABEL_WIDTH: usize = 16;

impl Grid {
    fn legend_text(&self) -> Option<String> {
        let parts: Vec<String> = self
            .legend
            .iter()
            .map(|(symbol, level)| format!("{symbol} {level}"))
            .collect();
        (!parts.is_empty()).then(|| parts.join(", "))
    }

    fn note_lines(&self) -> Vec<String> {
        let mut notes = self.notes.clone();
        notes.extend(self.legend_text());
        notes
    }

    fn padded(&self, entry: &Entry) -> String {
        let fill = self.star_pad.saturating_sub(entry.stars.len());
        format!("{}{}{}", entry.text, entry.stars, " ".repeat(fill))
    }

    fn rows(&self) -> impl Iterator<Item = (&String, &Vec<Entry>)> {
        self.lines.iter().filter_map(|line| match line {
            Line::Row(label, entries) => Some((label, entries)),
            _ => None,
        })
    }

    pub fn screen(&self) -> Vec<String> {
        let label_width = self
            .rows()
            .map(|(label, _)| label.chars().count() + 2)
            .max()
            .unwrap_or(0)
            .max(MIN_LABEL_WIDTH);
        let cell_width = self
            .rows()
            .flat_map(|(_, entries)| entries.iter().map(|e| self.padded(e).len()))
            .max()
            .unwrap_or(0)
            .max(MIN_MODEL_WIDTH - 1)
            + 1;
        let rule = "-".repeat(label_width + self.columns * cell_width);
        let mut out = Vec::new();
        out.extend(self.title.clone());
        for line in &self.lines {
            out.push(match line {
                Line::Rule => rule.clone(),
                Line::Blank => String::new(),
                Line::Row(label, entries) => {
                    let mut text = format!("{label:<label_width$}");
                    for entry in entries {
                        text.push_str(&format!("{:>cell_width$}", self.padded(entry)));
                    }
                    text
                }
            });
        }
        out.extend(self.note_lines());
        out
    }

    pub fn csv(&self) -> Vec<String> {
        let quote = |text: &str| {
            if text.contains([',', '"']) {
                format!("\"{}\"", text.replace('"', "\"\""))
            } else {
                text.to_string()
            }
        };
        let mut out: Vec<String> = self.title.iter().map(|t| quote(t)).collect();
        for (label, entries) in self.rows() {
            let mut cells = vec![quote(label)];
            cells.extend(
                entries
                    .iter()
                    .map(|e| quote(&format!("{}{}", e.text, e.stars))),
            );
            out.push(cells.join(","));
        }
        out.extend(self.note_lines().iter().map(|n| quote(n)));
        out
    }

    pub fn tex(&self, style: TexStyle) -> Vec<String> {
        let rule_count = self
            .lines
            .iter()
            .filter(|l| matches!(l, Line::Rule))
            .count();
        let mut seen = 0;
        let mut rule = || {
            seen += 1;
            let edge = seen == 1 || seen == rule_count;
            match (style.booktabs, edge, seen == 1) {
                (true, true, true) => "\\toprule",
                (true, true, false) => "\\bottomrule",
                (true, false, _) => "\\midrule",
                (false, true, _) => "\\hline\\hline",
                (false, false, _) => "\\hline",
            }
            .to_string()
        };
        let span = self.columns + 1;
        let mut out = Vec::new();
        if !style.fragment {
            if !style.nofloat {
                out.push("\\begin{table}[htbp]\\centering".to_string());
            }
            out.push("\\def\\sym#1{\\ifmmode^{#1}\\else\\(^{#1}\\)\\fi}".to_string());
            if let (false, Some(title)) = (style.nofloat, &self.title) {
                out.push(format!("\\caption{{{}}}", tex_escape(title)));
            }
            out.push(format!("\\begin{{tabular}}{{l*{{{}}}{{c}}}}", self.columns));
        }
        for line in &self.lines {
            match line {
                Line::Rule => out.push(rule()),
                Line::Blank => {}
                Line::Row(label, entries) => {
                    let mut cells = vec![tex_escape(label)];
                    cells.extend(entries.iter().map(tex_entry));
                    out.push(format!("{} \\\\", cells.join(" & ")));
                }
            }
        }
        let mut notes: Vec<String> = self.notes.iter().map(|n| tex_escape(n)).collect();
        if !self.legend.is_empty() {
            let parts: Vec<String> = self
                .legend
                .iter()
                .map(|(symbol, level)| format!("\\sym{{{symbol}}} \\({level}\\)"))
                .collect();
            notes.push(parts.join(", "));
        }
        out.extend(
            notes
                .iter()
                .map(|n| format!("\\multicolumn{{{span}}}{{l}}{{\\footnotesize {n}}}\\\\")),
        );
        if !style.fragment {
            out.push("\\end{tabular}".to_string());
            if !style.nofloat {
                out.push("\\end{table}".to_string());
            }
        }
        out
    }

    pub fn rtf(&self) -> Vec<String> {
        let mut rows: Vec<(String, Vec<String>, bool, bool)> = Vec::new();
        let mut top = false;
        for line in &self.lines {
            match line {
                Line::Rule => {
                    if let (Some(last), false) = (rows.last_mut(), top) {
                        last.3 = true;
                    }
                    top = true;
                }
                Line::Blank => {}
                Line::Row(label, entries) => {
                    let cells = entries
                        .iter()
                        .map(|e| rtf_escape(&format!("{}{}", e.text, e.stars)))
                        .collect();
                    rows.push((rtf_escape(label), cells, top, false));
                    top = false;
                }
            }
        }
        let mut out = vec![
            "{\\rtf1\\ansi\\deff0".to_string(),
            "{\\fonttbl{\\f0 Times New Roman;}}".to_string(),
            "\\fs24".to_string(),
        ];
        out.extend(
            self.title
                .iter()
                .map(|t| format!("\\pard\\qc {}\\par", rtf_escape(t))),
        );
        for (label, cells, with_top, with_bottom) in rows {
            let mut border = String::new();
            if with_top {
                border.push_str("\\clbrdrt\\brdrs\\brdrw10");
            }
            if with_bottom {
                border.push_str("\\clbrdrb\\brdrs\\brdrw10");
            }
            let mut text = "\\trowd\\trgaph108".to_string();
            for index in 0..=self.columns {
                let edge = 3000 + 1500 * index;
                text.push_str(&format!("{border}\\cellx{edge}"));
            }
            text.push_str(&format!("\\pard\\intbl\\ql {label}\\cell"));
            for cell in cells {
                text.push_str(&format!("\\pard\\intbl\\qr {cell}\\cell"));
            }
            text.push_str("\\row");
            out.push(text);
        }
        out.extend(
            self.note_lines()
                .iter()
                .map(|n| format!("\\pard\\ql {}\\par", rtf_escape(n))),
        );
        out.push("}".to_string());
        out
    }
}

fn tex_entry(entry: &Entry) -> String {
    let stars = if entry.stars.is_empty() {
        String::new()
    } else {
        format!("\\sym{{{}}}", entry.stars)
    };
    format!("{}{stars}", tex_escape(&entry.text))
}

fn tex_escape(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '_' | '%' | '&' | '#' | '$' => format!("\\{c}"),
            c => c.to_string(),
        })
        .collect()
}

fn rtf_escape(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\\' | '{' | '}' => format!("\\{c}"),
            c => c.to_string(),
        })
        .collect()
}
