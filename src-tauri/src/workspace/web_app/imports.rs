//! Checks a profile's imports against a project, without running or resolving anything.
//! The paths come from profiles that people edit by hand, so an unusual one is unresolved.
use crate::design_systems::DesignSystemProfile;
use crate::dev_server::{read_limited, safe_file};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::Path;

/// Imports of the catalog and of Code Connect that the project lacks, sorted and without repetition.
#[allow(dead_code)] // Consumed by the warning shown when switching Design Systems.
pub(crate) fn unresolved_imports(ds: &DesignSystemProfile, root: &Path) -> Vec<String> {
    let manifest = manifest(root);
    let catalog = ds.catalog_components.iter().map(|c| &c.import_path);
    let mapped = ds.code_connect.entries.iter().map(|e| &e.import_path);
    let imports: BTreeSet<&String> = catalog.chain(mapped).collect();
    imports
        .into_iter()
        .filter(|import| !resolves(root, &manifest, import))
        .cloned()
        .collect()
}

/// `Null` when `package.json` is missing or unreadable, which declares no package.
fn manifest(root: &Path) -> Value {
    let path = safe_file(root, "package.json").ok().flatten();
    path.and_then(|path| read_limited(&path).ok())
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn resolves(root: &Path, manifest: &Value, import: &str) -> bool {
    let (module, path) = match import.strip_prefix("@/") {
        Some(path) => (true, path),
        None => (false, import),
    };
    let parts: Vec<&str> = path.split('/').collect();
    if parts
        .iter()
        .any(|part| matches!(*part, "" | "." | "..") || part.contains('\\'))
    {
        return false;
    }
    if module {
        return [".tsx", ".ts", "/index.tsx", "/index.ts"]
            .iter()
            .any(|suffix| is_file(root, &format!("src/{path}{suffix}")));
    }
    let name = match parts[..] {
        [scope, name, ..] if scope.starts_with('@') => format!("{scope}/{name}"),
        _ => parts[0].to_owned(),
    };
    ["dependencies", "devDependencies"]
        .iter()
        .any(|group| manifest[group].get(&name).is_some())
}

/// The canonical path keeps the case used on disk. macOS and Windows would also find `button.tsx`
/// as `Button.tsx`, but the import would break on other systems.
fn is_file(root: &Path, relative: &str) -> bool {
    matches!(safe_file(root, relative), Ok(Some(path)) if path.canonicalize().is_ok_and(|real| real == path))
}
