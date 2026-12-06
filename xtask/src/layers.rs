use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const LAYERS: [&[&str]; 8] = [
    &["opendo-dta"],
    &["opendo-data"],
    &["opendo-lang"],
    &["opendo-eval"],
    &["opendo-commands"],
    &["opendo-estimate"],
    &["opendo-output"],
    &["opendo-cli", "opendo-gui"],
];

const DEPENDENCY_TABLES: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];

#[derive(Debug, PartialEq, Eq)]
pub struct Violation {
    pub package: String,
    pub dependency: String,
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} depends on {}, which is in a higher layer",
            self.package, self.dependency
        )
    }
}

#[derive(Debug)]
pub enum LayerError {
    Io { path: PathBuf, source: io::Error },
    MissingPackageName(PathBuf),
}

impl fmt::Display for LayerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LayerError::Io { path, source } => write!(f, "{}: {source}", path.display()),
            LayerError::MissingPackageName(path) => {
                write!(f, "{}: missing package name", path.display())
            }
        }
    }
}

impl std::error::Error for LayerError {}

enum Line<'a> {
    Header {
        table: &'a str,
        subkey: Option<&'a str>,
    },
    Entry {
        key: &'a str,
        value: &'a str,
    },
    Other,
}

pub fn layer_of(package: &str) -> Option<usize> {
    LAYERS.iter().position(|names| names.contains(&package))
}

fn classify(raw: &str) -> Line<'_> {
    let line = raw.split('#').next().unwrap_or("").trim();
    if let Some(inner) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
        if inner.starts_with('[') {
            return Line::Header {
                table: "",
                subkey: None,
            };
        }
        return match inner.split_once('.') {
            Some((table, rest)) => Line::Header {
                table: table.trim(),
                subkey: Some(rest.trim().trim_matches('"')),
            },
            None => Line::Header {
                table: inner.trim(),
                subkey: None,
            },
        };
    }
    match line.split_once('=') {
        Some((key, value)) => Line::Entry {
            key: key.trim().trim_matches('"'),
            value: value.trim(),
        },
        None => Line::Other,
    }
}

pub fn package_name(manifest: &str) -> Option<String> {
    let mut in_package = false;
    for raw in manifest.lines() {
        match classify(raw) {
            Line::Header { table, subkey } => in_package = table == "package" && subkey.is_none(),
            Line::Entry { key: "name", value } if in_package => {
                return Some(value.trim_matches('"').to_string());
            }
            _ => {}
        }
    }
    None
}

pub fn dependency_names(manifest: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut active = false;
    for raw in manifest.lines() {
        match classify(raw) {
            Line::Header { table, subkey } => {
                active = DEPENDENCY_TABLES.contains(&table);
                if let (true, Some(name)) = (active, subkey) {
                    names.push(name.to_string());
                    active = false;
                }
            }
            Line::Entry { key, .. } if active => names.push(key.to_string()),
            _ => {}
        }
    }
    names
}

pub fn violations_for(package: &str, dependencies: &[String]) -> Vec<Violation> {
    let Some(own_layer) = layer_of(package) else {
        return Vec::new();
    };
    dependencies
        .iter()
        .filter(|dependency| layer_of(dependency).is_some_and(|layer| layer > own_layer))
        .map(|dependency| Violation {
            package: package.to_string(),
            dependency: dependency.clone(),
        })
        .collect()
}

fn manifest_paths(root: &Path) -> Result<Vec<PathBuf>, LayerError> {
    let mut paths = Vec::new();
    for group in ["crates", "apps"] {
        let dir = root.join(group);
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(source) => return Err(LayerError::Io { path: dir, source }),
        };
        for entry in entries {
            let entry = entry.map_err(|source| LayerError::Io {
                path: dir.clone(),
                source,
            })?;
            let manifest = entry.path().join("Cargo.toml");
            if manifest.is_file() {
                paths.push(manifest);
            }
        }
    }
    paths.sort();
    Ok(paths)
}

pub fn check_workspace(root: &Path) -> Result<Vec<Violation>, LayerError> {
    let mut violations = Vec::new();
    for path in manifest_paths(root)? {
        let text = fs::read_to_string(&path).map_err(|source| LayerError::Io {
            path: path.clone(),
            source,
        })?;
        let package = package_name(&text).ok_or(LayerError::MissingPackageName(path))?;
        violations.extend(violations_for(&package, &dependency_names(&text)));
    }
    Ok(violations)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(name: &str, deps: &str) -> String {
        format!("[package]\nname = \"{name}\"\n\n{deps}\n")
    }

    #[test]
    fn layer_order_matches_spec() {
        let order = [
            "opendo-dta",
            "opendo-data",
            "opendo-lang",
            "opendo-eval",
            "opendo-commands",
            "opendo-estimate",
            "opendo-output",
            "opendo-cli",
        ];
        for pair in order.windows(2) {
            assert!(layer_of(pair[0]) < layer_of(pair[1]));
        }
        assert_eq!(layer_of("opendo-cli"), layer_of("opendo-gui"));
        assert_eq!(layer_of("serde"), None);
    }

    #[test]
    fn parses_all_dependency_forms() {
        let text = manifest(
            "opendo-eval",
            "[dependencies]\nopendo-lang = { path = \"../lang\" }\nserde = \"1\"\n\n[dev-dependencies.opendo-dta]\npath = \"../dta\"\n\n[features]\nopendo-output = []\n",
        );
        assert_eq!(
            dependency_names(&text),
            vec!["opendo-lang", "serde", "opendo-dta"]
        );
        assert_eq!(package_name(&text).as_deref(), Some("opendo-eval"));
    }

    #[test]
    fn downward_and_same_layer_dependencies_pass() {
        let deps = vec!["opendo-dta".to_string(), "opendo-lang".to_string()];
        assert!(violations_for("opendo-eval", &deps).is_empty());
        assert!(violations_for("opendo-cli", &["opendo-gui".to_string()]).is_empty());
    }

    #[test]
    fn upward_dependency_is_reported() {
        let deps = vec!["opendo-commands".to_string()];
        let found = violations_for("opendo-data", &deps);
        assert_eq!(
            found,
            vec![Violation {
                package: "opendo-data".to_string(),
                dependency: "opendo-commands".to_string(),
            }]
        );
    }

    fn scratch_workspace(tag: &str, member: &str, name: &str, deps: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("xtask-layers-{tag}-{}", std::process::id()));
        let dir = root.join(member);
        fs::create_dir_all(&dir).expect("create scratch dir");
        fs::write(dir.join("Cargo.toml"), manifest(name, deps)).expect("write manifest");
        root
    }

    #[test]
    fn workspace_check_fails_on_upward_dependency() {
        let root = scratch_workspace(
            "bad",
            "crates/data",
            "opendo-data",
            "[dependencies]\nopendo-commands = { path = \"../commands\" }",
        );
        let found = check_workspace(&root).expect("check runs");
        fs::remove_dir_all(&root).expect("cleanup");
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn workspace_check_passes_on_downward_dependency() {
        let root = scratch_workspace(
            "good",
            "crates/lang",
            "opendo-lang",
            "[dependencies]\nopendo-data = { path = \"../data\" }",
        );
        let found = check_workspace(&root).expect("check runs");
        fs::remove_dir_all(&root).expect("cleanup");
        assert!(found.is_empty());
    }
}
