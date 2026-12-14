use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use toml::Table;

const LAYERS: [&[&str]; 9] = [
    &["opendo-dta"],
    &["opendo-data"],
    &["opendo-graphics"],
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

#[derive(Debug, thiserror::Error)]
pub enum LayerError {
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{}: {message}", path.display())]
    Manifest { path: PathBuf, message: String },
}

pub fn layer_of(package: &str) -> Option<usize> {
    LAYERS.iter().position(|names| names.contains(&package))
}

pub fn package_name(manifest: &Table) -> Option<String> {
    let name = manifest.get("package")?.get("name")?.as_str()?;
    Some(name.to_string())
}

pub fn dependency_names(manifest: &Table) -> Vec<String> {
    DEPENDENCY_TABLES
        .iter()
        .filter_map(|table| manifest.get(*table)?.as_table())
        .flat_map(|table| table.keys().cloned())
        .collect()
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
        let manifest: Table =
            text.parse()
                .map_err(|error: toml::de::Error| LayerError::Manifest {
                    path: path.clone(),
                    message: error.to_string(),
                })?;
        let package = package_name(&manifest).ok_or(LayerError::Manifest {
            path,
            message: "missing package name".to_string(),
        })?;
        violations.extend(violations_for(&package, &dependency_names(&manifest)));
    }
    Ok(violations)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest_text(name: &str, deps: &str) -> String {
        format!("[package]\nname = \"{name}\"\n\n{deps}\n")
    }

    fn manifest(name: &str, deps: &str) -> Table {
        manifest_text(name, deps).parse().unwrap()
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
        fs::write(dir.join("Cargo.toml"), manifest_text(name, deps)).expect("write manifest");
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
