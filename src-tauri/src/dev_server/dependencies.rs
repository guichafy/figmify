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

#[derive(Debug)]
pub(crate) struct Dependencies {
    pub state: DependencyState,
    /// Absent or out-of-range packages, only filled for `Outdated`.
    pub packages: Vec<String>,
    /// Whether some declared package has no installed copy at all, only set for `Outdated`.
    pub any_absent: bool,
}

impl Dependencies {
    fn without_packages(state: DependencyState) -> Self {
        Self {
            state,
            packages: Vec::new(),
            any_absent: false,
        }
    }
}

/// The path leads outside the repository or cannot be verified.
pub(super) struct Unverifiable;

enum Installed {
    Satisfied,
    WrongVersion,
    Absent,
}

/// Canonical form of `path`, `None` when nothing is there (including dangling links).
pub(super) fn contained(root: &Path, path: &Path) -> Result<Option<PathBuf>, Unverifiable> {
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
    // npm takes `*` as any version, while node-semver reads `>=0.0.0` and rejects prereleases.
    if spec.split("||").any(|part| matches!(part.trim(), "" | "*")) {
        return None;
    }
    // node-semver 2.2 panics on `~*`, `~x` and `=*`, printing to stderr even when caught.
    let wildcard_operand = spec.split(['~', '=']).skip(1).any(|rest| {
        rest.trim_start_matches([' ', '>', 'v'])
            .starts_with(['x', 'X', '*'])
    });
    if wildcard_operand {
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
    // Safety net for other inputs that could panic inside the parser.
    std::panic::catch_unwind(|| Range::parse(spec).ok())
        .ok()
        .flatten()
}

fn has_entries(value: &Value) -> bool {
    value.as_object().is_some_and(|object| !object.is_empty())
}

/// npm, Yarn and pnpm let these replace the declared range of any dependency.
fn manifest_overrides(manifest: &Value) -> bool {
    [
        &manifest["overrides"],
        &manifest["resolutions"],
        &manifest["pnpm"]["overrides"],
    ]
    .into_iter()
    .any(has_entries)
}

/// Line-based like the workspace patterns in `detect.rs`: only a top-level, non-empty key counts.
fn workspace_overrides(root: &Path) -> bool {
    let Ok(Some(path)) = safe_file(root, "pnpm-workspace.yaml") else {
        return false;
    };
    let Ok(text) = read_limited(&path) else {
        return false;
    };
    let mut lines = text
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'));
    let Some(inline) = lines.find_map(|line| line.strip_prefix("overrides:")) else {
        return false;
    };
    let inline: String = inline
        .split('#')
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .collect();
    if inline.is_empty() {
        lines
            .next()
            .is_some_and(|line| line.starts_with([' ', '\t']))
    } else {
        inline != "{}"
    }
}

/// Looks `name` up in each `node_modules`, nearest first; the first copy found decides.
fn find_installed(
    root: &Path,
    modules: &[&Result<Option<PathBuf>, Unverifiable>],
    name: &str,
    range: Option<&Range>,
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
        let Some(range) = range else {
            return Ok(Installed::Satisfied);
        };
        let version = manifest["version"]
            .as_str()
            .and_then(|version| Version::parse(version).ok())
            .ok_or(Unverifiable)?;
        return Ok(if range.satisfies(&version) {
            Installed::Satisfied
        } else {
            Installed::WrongVersion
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

    let manifests: Vec<Result<Value, Unverifiable>> = prefixes
        .iter()
        .map(
            |prefix| match safe_file(&root, &format!("{prefix}package.json")) {
                Ok(Some(path)) => read_json(&path),
                _ => Err(Unverifiable),
            },
        )
        .collect();

    let root_modules = contained(&root, &root.join("node_modules"));
    let package_modules = contained(&root, &package_dir.join("node_modules"));
    if matches!(root_modules, Ok(None)) && matches!(package_modules, Ok(None)) {
        // With nothing to install, package managers create no `node_modules`.
        let nothing_declared = manifests.iter().all(|manifest| {
            manifest
                .as_ref()
                .is_ok_and(|manifest| declared(manifest).next().is_none())
        });
        return Dependencies::without_packages(if nothing_declared {
            DependencyState::Ready
        } else {
            DependencyState::Missing
        });
    }

    // Overrides live at the repository root and reach every workspace package.
    let overridden = workspace_overrides(&root)
        || matches!(manifests.first(), Some(Ok(manifest)) if manifest_overrides(manifest));
    let mut unverified = false;
    let mut any_absent = false;
    let mut pending = BTreeSet::new();
    for (index, manifest) in manifests.iter().enumerate() {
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
        for (name, spec) in declared(manifest) {
            if !is_package_name(name) {
                unverified = true;
                continue;
            }
            // An overridden project can only be checked for presence.
            let range = version_range(spec).filter(|_| !overridden);
            match find_installed(&root, modules, name, range.as_ref()) {
                Ok(Installed::Satisfied) => {}
                Ok(Installed::WrongVersion) => {
                    pending.insert(name.clone());
                }
                Ok(Installed::Absent) => {
                    any_absent = true;
                    pending.insert(name.clone());
                }
                Err(Unverifiable) => unverified = true,
            }
        }
    }

    if !pending.is_empty() {
        Dependencies {
            state: DependencyState::Outdated,
            any_absent,
            packages: pending.into_iter().take(MAX_LISTED_PACKAGES).collect(),
        }
    } else if unverified {
        unknown()
    } else {
        Dependencies::without_packages(DependencyState::Ready)
    }
}
