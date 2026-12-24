//! Static check of whether a repository's npm dependencies need installing.
//! Runs no command. Repository files go through `scoped_entry`; `node_modules` is the one place
//! where links are followed (pnpm, workspaces), and only while they stay inside the repository.

use super::detect::{read_limited, safe_file};
use crate::acp::files::scoped_entry;
use node_semver::{Range, Version};
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const MAX_LISTED_PACKAGES: usize = 20;
const MAX_PACKAGE_NAME: usize = 214;
const PNP_FILES: &[&str] = &[".pnp.cjs", ".pnp.loader.mjs"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum DependencyState {
    Ready,
    Missing,
    Outdated,
    Unknown,
}

// Consumed by the install plan (Task 6).
#[allow(dead_code)]
#[derive(Debug)]
pub(crate) struct Dependencies {
    pub state: DependencyState,
    /// Absent or out-of-range packages, only filled for `Outdated`.
    pub packages: Vec<String>,
}

impl Dependencies {
    fn without_packages(state: DependencyState) -> Self {
        Self {
            state,
            packages: Vec::new(),
        }
    }
}

/// The path leads outside the repository or cannot be verified.
struct Unverifiable;

enum Installed {
    Satisfied,
    Absent,
}

/// Canonical form of `path`, `None` when nothing is there (including dangling links).
fn contained(root: &Path, path: &Path) -> Result<Option<PathBuf>, Unverifiable> {
    match path.canonicalize() {
        Ok(canonical) if canonical.starts_with(root) => Ok(Some(canonical)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        _ => Err(Unverifiable),
    }
}

fn read_json(path: &Path) -> Result<Value, Unverifiable> {
    let text = read_limited(path).map_err(|_| Unverifiable)?;
    serde_json::from_str(&text).map_err(|_| Unverifiable)
}

/// Names come from the repository and become paths, so only `name` and `@scope/name` pass.
fn is_package_name(name: &str) -> bool {
    let (expected, path) = match name.strip_prefix('@') {
        Some(scoped) => (2, scoped),
        None => (1, name),
    };
    // Listed names are shown to the user, so only npm's length and characters are accepted.
    name.len() <= MAX_PACKAGE_NAME
        && path.split('/').count() == expected
        && path.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && !part.contains("..")
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte))
        })
}

/// `None` means the specification can only be checked for presence.
fn version_range(spec: &str) -> Option<Range> {
    // Protocols, URLs, paths and `owner/repo` shorthands are not ranges.
    if spec.contains([':', '/']) {
        return None;
    }
    // node-semver 2.2 reads `<=2` as `<=2.0.0`, which would report a false mismatch.
    let partial_upper_bound = spec.split("<=").skip(1).any(|rest| {
        let version = rest
            .trim_start()
            .split([' ', '|'])
            .next()
            .unwrap_or_default();
        let mut parts = version.split('.');
        !(0..3).all(|_| {
            parts
                .next()
                .is_some_and(|part| !matches!(part, "x" | "X" | "*"))
        })
    });
    if partial_upper_bound {
        return None;
    }
    // node-semver 2.2 panics on some valid npm ranges, such as `~*`.
    std::panic::catch_unwind(|| Range::parse(spec).ok())
        .ok()
        .flatten()
}

/// Looks `name` up in each `node_modules`, nearest first; the first copy found decides.
fn find_installed(
    root: &Path,
    modules: &[&Result<Option<PathBuf>, Unverifiable>],
    name: &str,
    spec: &str,
) -> Result<Installed, Unverifiable> {
    for directory in modules {
        let Some(directory) = directory.as_ref().map_err(|_| Unverifiable)? else {
            continue;
        };
        let Some(package) = contained(root, &directory.join(name))? else {
            continue;
        };
        let Some(manifest) = contained(root, &package.join("package.json"))? else {
            continue;
        };
        // Opening a FIFO would block forever.
        if !manifest.is_file() {
            return Err(Unverifiable);
        }
        let manifest = read_json(&manifest)?;
        let Some(range) = version_range(spec) else {
            return Ok(Installed::Satisfied);
        };
        let version = manifest["version"]
            .as_str()
            .and_then(|version| Version::parse(version).ok())
            .ok_or(Unverifiable)?;
        return Ok(if range.satisfies(&version) {
            Installed::Satisfied
        } else {
            Installed::Absent
        });
    }
    Ok(Installed::Absent)
}

/// Required dependencies of one manifest. Optional ones may legitimately be absent.
fn declared(manifest: &Value) -> impl Iterator<Item = (&String, &str)> {
    let optional = manifest["optionalDependencies"].as_object();
    ["dependencies", "devDependencies"]
        .into_iter()
        .filter_map(|group| manifest[group].as_object())
        .flat_map(Map::iter)
        .filter(move |(name, _)| !optional.is_some_and(|optional| optional.contains_key(*name)))
        .map(|(name, spec)| (name, spec.as_str().unwrap_or_default()))
}

/// Compares what the root and the script's package declare with what is installed.
// Consumed by the install plan (Task 6).
#[allow(dead_code)]
pub(crate) fn inspect(root: &Path, cwd_relative: &str) -> Dependencies {
    let unknown = || Dependencies::without_packages(DependencyState::Unknown);
    let Ok(root) = root.canonicalize() else {
        return unknown();
    };
    let Ok(package_dir) = scoped_entry(&root, cwd_relative) else {
        return unknown();
    };
    let prefixes: &[String] = &if package_dir == root {
        vec![String::new()]
    } else {
        vec![String::new(), format!("{cwd_relative}/")]
    };

    // Yarn PnP has no `node_modules`, so it must be ruled out before reporting `Missing`.
    let uses_pnp = prefixes.iter().any(|prefix| {
        PNP_FILES
            .iter()
            .any(|file| !matches!(safe_file(&root, &format!("{prefix}{file}")), Ok(None)))
    });
    if uses_pnp {
        return unknown();
    }

    let root_modules = contained(&root, &root.join("node_modules"));
    let package_modules = contained(&root, &package_dir.join("node_modules"));
    if matches!(root_modules, Ok(None)) && matches!(package_modules, Ok(None)) {
        return Dependencies::without_packages(DependencyState::Missing);
    }

    let mut unverified = false;
    let mut absent = BTreeSet::new();
    for (index, prefix) in prefixes.iter().enumerate() {
        let manifest = match safe_file(&root, &format!("{prefix}package.json")) {
            Ok(Some(path)) => read_json(&path),
            _ => Err(Unverifiable),
        };
        let Ok(manifest) = manifest else {
            unverified = true;
            continue;
        };
        // Root declarations resolve from the root: a package may pin another version for itself.
        let modules: &[_] = if index == 0 {
            &[&root_modules]
        } else {
            &[&package_modules, &root_modules]
        };
        for (name, spec) in declared(&manifest) {
            if !is_package_name(name) {
                unverified = true;
                continue;
            }
            match find_installed(&root, modules, name, spec) {
                Ok(Installed::Satisfied) => {}
                Ok(Installed::Absent) => {
                    absent.insert(name.clone());
                }
                Err(Unverifiable) => unverified = true,
            }
        }
    }

    if !absent.is_empty() {
        Dependencies {
            state: DependencyState::Outdated,
            packages: absent.into_iter().take(MAX_LISTED_PACKAGES).collect(),
        }
    } else if unverified {
        unknown()
    } else {
        Dependencies::without_packages(DependencyState::Ready)
    }
}
