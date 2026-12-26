//! Code-only local history. No Git command is ever run in a user's repository.
pub(crate) mod experiment;
mod snapshot;
use crate::{
    acp::files::{is_git_root, scoped_entry},
    error::{AppError, AppResult},
    fs_atomic::replace_file,
    ManagedAppState,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use snapshot::{Delta, Scope, Snapshot};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tauri::State;
use uuid::Uuid;

fn invalid(reason: &str) -> AppError {
    AppError::InvalidInput(reason.into())
}
fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn location(base: &Path, root: &Path) -> AppResult<PathBuf> {
    let root = root.canonicalize()?;
    if base.starts_with(&root) {
        return Err(invalid("Escolha apenas a pasta do projeto."));
    }
    Ok(base.join(hash(root.as_os_str().as_encoded_bytes())))
}

fn private(path: &Path) -> AppResult<()> {
    if fs::symlink_metadata(path).is_ok_and(|m| !m.is_dir()) {
        return Err(invalid("Pasta local inválida."));
    }
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn root(state: &ManagedAppState) -> AppResult<PathBuf> {
    state
        .workspace
        .lock()
        .target_repo_path
        .clone()
        .ok_or_else(|| invalid("Selecione um projeto."))
}

fn checkpoints(root: &Path) -> AppResult<PathBuf> {
    #[cfg(not(test))]
    let storage = crate::dev_server::data_dir()?.join("checkpoints-v1");
    #[cfg(test)]
    let storage = std::env::temp_dir().join("figmify-iteration-tests");
    location(&storage, root)
}

#[derive(Serialize)]
pub(crate) struct Report {
    id: String,
    files: Vec<Change>,
}
#[derive(Serialize)]
pub(super) struct Change {
    path: String,
    kind: &'static str,
}
fn summary(changes: &[Delta]) -> Vec<Change> {
    changes
        .iter()
        .map(|c| Change {
            path: c.path.clone(),
            kind: match (&c.before, &c.after) {
                (None, _) => "added",
                (_, None) => "deleted",
                _ => "modified",
            },
        })
        .collect()
}

pub(crate) struct Checkpoint {
    repo: PathBuf,
    folder: tempfile::TempDir,
    before: Snapshot,
}

impl Checkpoint {
    fn capture(repo: PathBuf, storage: &Path) -> AppResult<Self> {
        private(storage)?;
        let folder = tempfile::tempdir_in(storage.canonicalize()?)?;
        let before = snapshot::scan(Scope::Checkpoint, &repo, |_, version, bytes| {
            let dest = snapshot::blob(folder.path(), version)?;
            if !dest.exists() {
                replace_file(&dest, bytes)?;
            }
            Ok(())
        })?;
        Ok(Self {
            repo,
            folder,
            before,
        })
    }

    fn finish(self) -> AppResult<Report> {
        let after = snapshot::scan(Scope::Checkpoint, &self.repo, |_, _, _| Ok(()))?;
        let changes = snapshot::diff(&self.before, &after);
        let mut keep = std::collections::HashSet::new();
        for change in &changes {
            if let Some(version) = &change.before {
                keep.insert(snapshot::blob(self.folder.path(), version)?);
            }
        }
        for item in fs::read_dir(self.folder.path())? {
            let path = item?.path();
            if !keep.contains(&path) {
                fs::remove_file(path)?;
            }
        }
        replace_file(
            &self.folder.path().join("changes.json"),
            &serde_json::to_vec(&changes)?,
        )?;
        let id = Uuid::new_v4().to_string();
        let storage = self.folder.path().parent().unwrap();
        fs::rename(self.folder.path(), storage.join(&id))?;
        let mut recent = fs::read_dir(storage)?
            .flatten()
            .filter_map(|e| {
                Uuid::parse_str(e.file_name().to_str()?).ok()?;
                e.file_type()
                    .ok()?
                    .is_dir()
                    .then_some((e.metadata().ok()?.modified().ok()?, e.path()))
            })
            .collect::<Vec<_>>();
        recent.sort();
        for (_, old) in recent.iter().rev().skip(30) {
            let _ = fs::remove_dir_all(old);
        }
        Ok(Report {
            id,
            files: summary(&changes),
        })
    }

    pub(crate) async fn begin(repo: PathBuf) -> AppResult<Option<Self>> {
        blocking(move || {
            if !is_git_root(&repo) {
                return Ok(None);
            }
            let storage = checkpoints(&repo)?;
            Self::capture(repo, &storage).map(Some)
        })
        .await
    }
    pub(crate) async fn complete(self) -> AppResult<Report> {
        blocking(move || self.finish()).await
    }
}

fn restore(repo: &Path, storage: &Path, id: &str, confirmed: bool) -> AppResult<()> {
    if !confirmed || !is_git_root(repo) {
        return Err(invalid("Confirme a restauração neste projeto Git."));
    }
    let id = Uuid::parse_str(id)
        .map_err(|_| invalid("Ponto de restauração inválido."))?
        .to_string();
    let folder =
        scoped_entry(storage, &id).map_err(|_| invalid("Ponto de restauração indisponível."))?;
    if !folder.is_dir() {
        return Err(invalid(
            "O ponto de restauração expirou ou pertence a outro projeto.",
        ));
    }
    let path = scoped_entry(&folder, "changes.json").map_err(|_| invalid("Registro inválido."))?;
    let mut changes: Vec<Delta> = serde_json::from_slice(&fs::read(path)?)?;
    for change in &mut changes {
        std::mem::swap(&mut change.before, &mut change.after);
    }
    snapshot::apply(Scope::Checkpoint, repo, &changes, |_, version| {
        Ok(fs::read(snapshot::blob(&folder, version)?)?)
    })
}

async fn blocking<T: Send + 'static>(
    run: impl FnOnce() -> AppResult<T> + Send + 'static,
) -> AppResult<T> {
    tokio::task::spawn_blocking(run)
        .await
        .map_err(|_| invalid("Falha ao preparar a versão do projeto."))?
}

#[tauri::command]
pub(crate) async fn restore_code_checkpoint(
    id: String,
    confirmed: bool,
    state: State<'_, ManagedAppState>,
) -> AppResult<()> {
    let _turn = state.reserve_turn()?;
    let _install = state
        .node_modules
        .try_lock()
        .map_err(|_| AppError::InstallRunning)?;
    let repo = root(&state)?;
    blocking(move || restore(&repo, &checkpoints(&repo)?, &id, confirmed)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_only_the_turn_and_refuses_later_edits_or_unconfirmed_changes() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("project");
        let storage = temp.path().join("versions");
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::write(root.join(".git/index"), "staged").unwrap();
        fs::write(root.join(".env"), "skip").unwrap();
        for name in ["a", "b", "z"] {
            fs::write(root.join(name), "dirty").unwrap();
        }
        let point = Checkpoint::capture(root.clone(), &storage).unwrap();
        assert_eq!(point.before.len(), 3);
        fs::write(root.join("a"), "agent").unwrap();
        fs::write(root.join("c"), [0, 255, 1]).unwrap();
        fs::remove_file(root.join("b")).unwrap();
        let report = point.finish().unwrap();
        assert_eq!(report.files.len(), 3);
        assert!(restore(&root, &storage, &report.id, false).is_err());
        fs::write(root.join("c"), "later").unwrap();
        assert!(restore(&root, &storage, &report.id, true).is_err());
        assert_eq!(fs::read(root.join("a")).unwrap(), b"agent");
        fs::write(root.join("c"), [0, 255, 1]).unwrap();
        fs::write(root.join("z"), "unrelated").unwrap();
        restore(&root, &storage, &report.id, true).unwrap();
        assert_eq!(fs::read(root.join("a")).unwrap(), b"dirty");
        assert_eq!(fs::read(root.join("b")).unwrap(), b"dirty");
        assert!(!root.join("c").exists());
        assert_eq!(fs::read(root.join("z")).unwrap(), b"unrelated");
        assert_eq!(fs::read(root.join(".git/index")).unwrap(), b"staged");
        assert!(restore(&root, &storage, "../bad", true).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn restore_skips_existing_links_and_refuses_a_swapped_parent() {
        use std::os::unix::fs::symlink;
        let repo = tempfile::tempdir().unwrap();
        let store = tempfile::tempdir().unwrap();
        let external = tempfile::tempdir().unwrap();
        let root = repo.path();
        fs::create_dir(root.join(".git")).unwrap();
        fs::create_dir(root.join("src")).unwrap();
        fs::write(root.join("src/file"), "old").unwrap();
        symlink(external.path(), root.join("link")).unwrap();
        let point = Checkpoint::capture(root.to_owned(), store.path()).unwrap();
        fs::write(root.join("src/file"), "new").unwrap();
        let report = point.finish().unwrap();
        fs::rename(root.join("src"), root.join("other")).unwrap();
        symlink(external.path(), root.join("src")).unwrap();
        fs::write(external.path().join("file"), "new").unwrap();
        assert!(restore(root, store.path(), &report.id, true).is_err());
        assert_eq!(fs::read(external.path().join("file")).unwrap(), b"new");
    }
}

#[cfg(test)]
pub(crate) fn clear_test_checkpoints(repo: &Path) {
    fs::remove_dir_all(checkpoints(repo).unwrap()).unwrap();
}
