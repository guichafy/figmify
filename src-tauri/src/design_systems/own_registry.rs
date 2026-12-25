//! The registry that the project itself publishes: `registry.json` at its root, with the files it
//! includes. Only reads the project. `shadcn build` is started by `shadcn_cli`.

use super::registry::MAX_CONFIG_BYTES;
use crate::acp::files::scoped_entry;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeSet;
use std::io::Read;
use std::path::Path;

pub(crate) const SOURCE: &str = "registry.json";
pub(crate) const INDEX: &str = "public/r/registry.json";
const MAX_FILES: usize = 200;

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnRegistry {
    pub name: Option<String>,
    pub homepage: Option<String>,
    pub items: Vec<OwnItem>,
    /// What `shadcn build` would refuse or publish incomplete, ready to be shown.
    pub problems: Vec<String>,
    /// Whether `public/r/registry.json` exists, even if it is older than the sources.
    pub built: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnItem {
    pub name: String,
    pub kind: String,
}

fn read(repo: &Path, file: &str) -> Option<Value> {
    let mut raw = Vec::new();
    std::fs::File::open(scoped_entry(repo, file).ok()?)
        .ok()?
        .take(MAX_CONFIG_BYTES + 1)
        .read_to_end(&mut raw)
        .ok()?;
    (raw.len() as u64 <= MAX_CONFIG_BYTES)
        .then(|| serde_json::from_slice(&raw).ok())
        .flatten()
}

/// `None` when the project publishes no registry.
pub(crate) fn inspect(repo: &Path) -> Option<OwnRegistry> {
    if !repo.join(SOURCE).is_file() {
        return None;
    }
    let mut found = OwnRegistry {
        built: scoped_entry(repo, INDEX).is_ok_and(|path| path.is_file()),
        ..Default::default()
    };
    let mut names = BTreeSet::new();
    let mut seen = BTreeSet::from([SOURCE.to_owned()]);
    let mut pending = vec![SOURCE.to_owned()];
    while let Some(file) = pending.pop() {
        let Some(root) = read(repo, &file).filter(Value::is_object) else {
            found.problems.push(format!("{file} não existe ou não é um JSON válido."));
            continue;
        };
        if file == SOURCE {
            let text = |field: &str| {
                let value = root[field].as_str().map(str::trim).filter(|v| !v.is_empty());
                value.map(|v| v.chars().take(200).collect::<String>())
            };
            found.name = text("name");
            found.homepage = text("homepage");
            for (field, value) in [("name", &found.name), ("homepage", &found.homepage)] {
                if value.is_none() {
                    found.problems.push(format!("Preencha {field} em {SOURCE}."));
                }
            }
        }
        // Paths of files and of other registries start at the folder of the file that names them.
        let folder = file.rsplit_once('/').map_or("", |(folder, _)| folder);
        let within = |path: &str| {
            let path = path.trim_start_matches("./");
            if folder.is_empty() { path.to_owned() } else { format!("{folder}/{path}") }
        };
        for item in root["items"].as_array().into_iter().flatten() {
            let Some(name) = item["name"].as_str().filter(|name| !name.is_empty()) else {
                found.problems.push(format!("Há um item sem name em {file}."));
                continue;
            };
            if !names.insert(name.to_owned()) {
                found.problems.push(format!("O item {name} aparece mais de uma vez."));
            }
            let kind = item["type"].as_str().unwrap_or_default();
            if kind.is_empty() {
                found.problems.push(format!("O item {name} não tem type."));
            }
            for path in item["files"].as_array().into_iter().flatten() {
                let path = path["path"].as_str().unwrap_or_default();
                let source = within(path);
                if path.is_empty() || !scoped_entry(repo, &source).is_ok_and(|p| p.is_file()) {
                    found.problems.push(format!("O item {name} aponta para {source}, que não existe."));
                }
            }
            found.items.push(OwnItem {
                name: name.to_owned(),
                kind: kind.trim_start_matches("registry:").to_owned(),
            });
        }
        for include in root["include"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            let include = within(include);
            if seen.len() < MAX_FILES && seen.insert(include.clone()) {
                pending.push(include);
            }
        }
    }
    if found.items.is_empty() && found.problems.is_empty() {
        found.problems.push(format!("Declare ao menos um item em {SOURCE}."));
    }
    found.items.sort_by(|a, b| a.name.cmp(&b.name));
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(repo: &Path, file: &str, text: &str) {
        let path = repo.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn included_files_are_read_relative_to_the_file_that_names_them() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path();
        assert!(inspect(repo).is_none());
        write(repo, "registry.json", r#"{"name":"acme","homepage":"https://acme.com","include":["ui/registry.json"]}"#);
        write(repo, "ui/registry.json", r#"{"include":["./more/registry.json","registry.json"],
            "items":[{"name":"button","type":"registry:ui","files":[{"path":"button.tsx","type":"registry:ui"}]}]}"#);
        write(repo, "ui/more/registry.json", r#"{"items":[{"name":"alert","type":"registry:ui","files":[{"path":"alert.tsx"}]}]}"#);
        write(repo, "ui/button.tsx", "");
        write(repo, "ui/more/alert.tsx", "");
        let found = inspect(repo).unwrap();
        assert_eq!(found.name.as_deref(), Some("acme"));
        assert_eq!(found.items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["alert", "button"]);
        assert_eq!(found.items[0].kind, "ui");
        assert!(found.problems.is_empty(), "{:?}", found.problems);
        assert!(!found.built);
        write(repo, INDEX, "{}");
        assert!(inspect(repo).unwrap().built);
    }

    #[test]
    fn problems_name_what_the_build_would_refuse() {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "registry.json", r#"{"name":"acme","include":["missing/registry.json"],
            "items":[{"name":"a","files":[{"path":"../secret"}]},{"name":"a","type":"registry:ui"},{}]}"#);
        let problems = inspect(dir.path()).unwrap().problems.join("\n");
        for expected in ["homepage", "a não tem type", "../secret, que não existe", "mais de uma vez", "sem name", "missing/registry.json não existe"] {
            assert!(problems.contains(expected), "{expected}: {problems}");
        }
        write(dir.path(), "registry.json", "{");
        assert!(!inspect(dir.path()).unwrap().problems.is_empty());
    }
}
