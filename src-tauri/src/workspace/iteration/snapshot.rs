//! Disk state, independent of Git's HEAD, index, attributes and ignore rules.
use super::*;
use crate::acp::files::{scoped_entry, write_scoped_bytes};
use crate::design_systems::{DesignSystemStore, PROFILES_FILE};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use walkdir::WalkDir;

const MAX_BYTES: u64 = 256 * 1024 * 1024;
const MAX_ENTRIES: usize = 50_000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    Checkpoint,
    Experiment,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub(super) struct Version {
    hash: String,
    pub mode: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Delta {
    pub path: String,
    pub before: Option<Version>,
    pub after: Option<Version>,
}

pub(super) type Snapshot = BTreeMap<String, Version>;

fn eligible(name: &str) -> bool {
    let folded = name.to_lowercase();
    !name.is_empty()
        && (!name.starts_with('.')
            || matches!(
                name,
                ".gitignore" | ".gitattributes" | ".editorconfig" | ".prettierrc" | ".eslintrc"
            ))
        && !name.contains(['\\', ':', '/'])
        && !name.chars().any(char::is_control)
        && !matches!(
            folded.as_str(),
            "node_modules"
                | "target"
                | "coverage"
                | "dist"
                | "build"
                | "storybook-static"
                | "test-results"
                | "playwright-report"
                | "id_rsa"
                | "id_ed25519"
                | "credentials"
                | "credentials.json"
        )
        && ![".fig", ".pem", ".p12", ".pfx", ".key", ".keystore", ".jks"]
            .iter()
            .any(|ext| folded.ends_with(ext))
}

fn entry(scope: Scope, root: &Path, rel: &str) -> AppResult<PathBuf> {
    if !(scope == Scope::Experiment && rel == PROFILES_FILE) && !rel.split('/').all(eligible) {
        return Err(invalid("Caminho fora do escopo do ponto de restauração."));
    }
    scoped_entry(root, rel).map_err(|_| conflict())
}

fn conflict() -> AppError {
    invalid("Um dos arquivos mudou, foi movido ou é um link. A restauração foi bloqueada para preservar alterações posteriores.")
}

pub(super) fn read(scope: Scope, root: &Path, rel: &str) -> AppResult<Option<(Version, Vec<u8>)>> {
    let path = entry(scope, root, rel)?;
    let mut file = match fs::File::open(&path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(conflict()),
    };
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(conflict());
    }
    if meta.len() > MAX_BYTES {
        return Err(invalid("O arquivo excede o limite de 256 MiB."));
    }
    #[cfg(unix)]
    let mode = {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o777
    };
    #[cfg(not(unix))]
    let mode = 0o644;
    let mut bytes = Vec::new();
    file.by_ref().take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(conflict());
    }
    if rel == PROFILES_FILE {
        let profiles: DesignSystemStore = serde_json::from_slice(&bytes)
            .map_err(|_| invalid("A configuração dos perfis de Design System é inválida."))?;
        if profiles.active_id.is_empty()
            || !profiles.profiles.iter().any(|p| p.id == profiles.active_id)
        {
            return Err(invalid("A configuração não contém o Design System ativo."));
        }
    }
    Ok(Some((
        Version {
            hash: hash(&bytes),
            mode,
        },
        bytes,
    )))
}

pub(super) fn scan(
    scope: Scope,
    root: &Path,
    mut collect: impl FnMut(&str, &Version, &[u8]) -> AppResult<()>,
) -> AppResult<Snapshot> {
    let mut files = Snapshot::new();
    let mut remaining = MAX_BYTES;
    let mut walker = WalkDir::new(root).follow_root_links(false).into_iter();
    let mut count = 0;
    // The profile is the only exception. Never descend into .figmify, even in an experiment.
    if scope == Scope::Experiment {
        if let Some((version, bytes)) = read(scope, root, PROFILES_FILE)? {
            remaining -= bytes.len() as u64;
            collect(PROFILES_FILE, &version, &bytes)?;
            files.insert(PROFILES_FILE.into(), version);
            count += 1;
        }
    }
    while let Some(item) = walker.next() {
        let item = item.map_err(|_| invalid("Não foi possível verificar a pasta do projeto."))?;
        if item.depth() == 0 {
            continue;
        }
        count += 1;
        if count > MAX_ENTRIES {
            return Err(invalid(
                "O projeto excede 50.000 entradas para o ponto de restauração.",
            ));
        }
        if !item.file_name().to_str().is_some_and(eligible) || item.file_type().is_symlink() {
            if item.file_type().is_dir() {
                walker.skip_current_dir();
            }
            continue;
        }
        let rel = item
            .path()
            .strip_prefix(root)
            .ok()
            .and_then(Path::to_str)
            .ok_or_else(conflict)?
            .replace('\\', "/");
        if item.file_type().is_dir() {
            entry(scope, root, &rel)?;
            continue;
        }
        if !item.file_type().is_file() {
            continue;
        }
        let (version, bytes) = read(scope, root, &rel)?.ok_or_else(conflict)?;
        remaining = remaining
            .checked_sub(bytes.len() as u64)
            .ok_or_else(|| invalid("O projeto excede 256 MiB para o ponto de restauração."))?;
        collect(&rel, &version, &bytes)?;
        files.insert(rel, version);
    }
    Ok(files)
}

pub(super) fn diff(before: &Snapshot, after: &Snapshot) -> Vec<Delta> {
    before
        .keys()
        .chain(after.keys())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter(|path| before.get(*path) != after.get(*path))
        .map(|path| Delta {
            path: path.clone(),
            before: before.get(path).cloned(),
            after: after.get(path).cloned(),
        })
        .collect()
}

pub(super) fn blob(folder: &Path, version: &Version) -> AppResult<PathBuf> {
    if version.hash.len() != 64 || !version.hash.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(conflict());
    }
    scoped_entry(folder, &version.hash).map_err(|_| conflict())
}

pub(super) fn write(
    scope: Scope,
    root: &Path,
    rel: &str,
    content: Option<(&Version, &[u8])>,
) -> AppResult<()> {
    let path = entry(scope, root, rel)?;
    if let Some((version, bytes)) = content {
        if hash(bytes) != version.hash {
            return Err(conflict());
        }
        let path = write_scoped_bytes(root, rel, bytes)
            .map_err(|_| invalid("Não foi possível gravar o arquivo do projeto."))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(version.mode & 0o777))?;
        }
        #[cfg(not(unix))]
        let _ = path;
    } else {
        fs::remove_file(path)?;
    }
    Ok(())
}

/// Check every affected path before the first write. If the disk changes
/// during application, roll back only the bytes we ourselves just wrote.
pub(super) fn apply(
    scope: Scope,
    root: &Path,
    changes: &[Delta],
    mut bytes: impl FnMut(&str, &Version) -> AppResult<Vec<u8>>,
) -> AppResult<()> {
    let mut edits = Vec::new();
    let mut budget = MAX_BYTES * 2;
    for change in changes {
        let current = read(scope, root, &change.path)?;
        if current.as_ref().map(|(v, _)| v) != change.before.as_ref() {
            return Err(conflict());
        }
        let desired = change
            .after
            .as_ref()
            .map(|v| bytes(&change.path, v))
            .transpose()?;
        if let Some((v, buf)) = change.after.as_ref().zip(desired.as_ref()) {
            if hash(buf) != v.hash {
                return Err(conflict());
            }
        }
        let size =
            current.as_ref().map_or(0, |(_, b)| b.len()) + desired.as_ref().map_or(0, Vec::len);
        budget = budget.checked_sub(size as u64).ok_or_else(conflict)?;
        edits.push((change, current, desired));
    }
    for (i, (change, _, desired)) in edits.iter().enumerate() {
        let result = read(scope, root, &change.path).and_then(|now| {
            if now.as_ref().map(|(v, _)| v) != change.before.as_ref() {
                return Err(conflict());
            }
            if change.path == PROFILES_FILE {
                if let Some((_, prior)) = now {
                    DesignSystemStore::backup_retired_profiles(root, &prior)?;
                }
            }
            write(
                scope,
                root,
                &change.path,
                change.after.as_ref().zip(desired.as_deref()),
            )
        });
        if let Err(error) = result {
            let mut failed = false;
            for (change, old, _) in edits[..i].iter().rev() {
                if !read(scope, root, &change.path)
                    .is_ok_and(|now| now.as_ref().map(|(v, _)| v) == change.after.as_ref())
                    || write(
                        scope,
                        root,
                        &change.path,
                        old.as_ref().map(|(v, b)| (v, b.as_slice())),
                    )
                    .is_err()
                {
                    failed = true;
                }
            }
            if failed {
                return Err(invalid(
                    "Restauração parcial. Confira os arquivos modificados antes de continuar.",
                ));
            }
            return Err(error);
        }
    }
    Ok(())
}
