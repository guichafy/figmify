//! Create a real detached linked worktree from the eligible working files.
//! We own its bare repository and index. The source's .git file, config, hooks,
//! attributes, remotes, refs and object store are never consulted by Git.
use super::*;
use crate::workspace::{sync::WorkspaceUpdate, Repository};
use std::{
    io::Write,
    process::{Command, Stdio},
};
use tauri::AppHandle;

fn base() -> AppResult<PathBuf> {
    let storage = crate::dev_server::data_dir()?.join("experiments-v1");
    private(&storage)?;
    Ok(storage.canonicalize()?)
}

#[derive(Deserialize, Serialize)]
struct Origin {
    id: String,
    repo: PathBuf,
    before: Snapshot,
}

struct Experiment {
    dir: PathBuf,
    checkout: PathBuf,
    source: Origin,
    identity: String,
}

fn git_failed() -> AppError {
    invalid("Não foi possível criar o worktree privado. Confira a instalação local do Git.")
}

fn create_git(root: &Path, dir: &Path, id: &str) -> AppResult<Snapshot> {
    let (binary, path) = crate::dev_server::runner::resolve_binary_outside_repo("git", root)
        .map_err(|_| git_failed())?;
    let git = |args: &[&str]| {
        let mut cmd = Command::new(&binary);
        cmd.current_dir(dir)
            .env_clear()
            .env("PATH", &path)
            .env("HOME", dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", dir.join("no-config"))
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("GIT_ATTR_NOSYSTEM", "1")
            .args([
                "-c",
                "core.hooksPath=disabled-hooks",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "gc.auto=0",
                "-c",
                "maintenance.auto=false",
                "-c",
                "protocol.allow=never",
            ])
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        if let Some(system) = std::env::var_os("SystemRoot") {
            cmd.env("SystemRoot", system);
        }
        cmd
    };
    let run = |args: &[&str]| -> AppResult<()> {
        if !git(args).status().map_err(|_| git_failed())?.success() {
            return Err(git_failed());
        }
        Ok(())
    };
    run(&[
        "init",
        "--bare",
        "--template=",
        "--initial-branch=source",
        "mirror",
    ])?;
    let mut child = git(&["--git-dir=mirror", "fast-import", "--quiet", "--done"])
        .stdin(Stdio::piped())
        .spawn()
        .map_err(|_| git_failed())?;
    let result = (|| -> AppResult<Snapshot> {
        let mut stdin = child.stdin.take().ok_or_else(git_failed)?;
        // Every path is a quoted string, every payload has an exact byte count.
        // No filters, clean drivers or repository-defined commands are involved.
        stdin.write_all(
            b"commit refs/heads/source\ncommitter Figmify <local@invalid> 1 +0000\ndata 5\nStart\n",
        )?;
        let tree = snapshot::scan(Scope::Experiment, root, |rel, version, bytes| {
            let mode = if version.mode & 0o111 != 0 {
                "100755"
            } else {
                "100644"
            };
            let quoted = rel.replace('"', "\\\"");
            writeln!(stdin, "M {mode} inline \"{quoted}\"\ndata {}", bytes.len())?;
            stdin.write_all(bytes)?;
            stdin.write_all(b"\n")?;
            Ok(())
        })?;
        stdin.write_all(b"\ndone\n")?;
        Ok(tree)
    })();
    if result.is_err() {
        let _ = child.kill();
    }
    let exit = child.wait().map_err(|_| git_failed())?;
    let tree = result?;
    if !exit.success() {
        return Err(git_failed());
    }
    run(&[
        "--git-dir=mirror",
        "worktree",
        "add",
        "--no-checkout",
        "--detach",
        id,
        "refs/heads/source",
    ])?;
    run(&["-C", id, "read-tree", "--reset", "HEAD"])?;
    let checkout = dir.join(id);
    // The last Git invocation precedes the first project file in this tree.
    for (name, version) in &tree {
        let (_, bytes) = snapshot::read(Scope::Experiment, root, name)?.ok_or_else(git_failed)?;
        snapshot::write(Scope::Experiment, &checkout, name, Some((version, &bytes)))?;
    }
    Ok(tree)
}

impl Experiment {
    fn from_origin(storage: &Path, repo: &Path) -> AppResult<Self> {
        let current = Self::from_dir(storage, location(storage, repo)?)?;
        if current.source.repo != repo.canonicalize()? {
            return Err(invalid("O worktree pertence a outro projeto."));
        }
        Ok(current)
    }

    fn open(storage: &Path, checkout: &Path) -> AppResult<Self> {
        let dir = checkout.parent().ok_or_else(git_failed)?.to_owned();
        let current = Self::from_dir(storage, dir)?;
        if current.checkout != checkout || checkout.canonicalize()? != checkout {
            return Err(git_failed());
        }
        Ok(current)
    }

    fn from_dir(storage: &Path, dir: PathBuf) -> AppResult<Self> {
        if dir.parent() != Some(storage) || dir.canonicalize()? != dir {
            return Err(invalid("O projeto não é um experimento do Figmify."));
        }
        let path = scoped_entry(&dir, "origin.json").map_err(|_| git_failed())?;
        let source: Origin = serde_json::from_slice(&fs::read(path)?)?;
        let id = Uuid::parse_str(&source.id)
            .map_err(|_| git_failed())?
            .to_string();
        let checkout = scoped_entry(&dir, &id).map_err(|_| git_failed())?;
        if id != source.id || !is_git_root(&checkout) {
            return Err(git_failed());
        }
        if source.repo.starts_with(storage)
            || !is_git_root(&source.repo)
            || location(storage, &source.repo)? != dir
            || source.repo.canonicalize()? != source.repo
        {
            return Err(invalid("O projeto de origem mudou de lugar."));
        }
        // Bind both kinds of confirmation to this directory, even if its path is reused.
        let meta = fs::symlink_metadata(&checkout)?;
        #[cfg(unix)]
        let physical = {
            use std::os::unix::fs::MetadataExt;
            (meta.dev(), meta.ino())
        };
        #[cfg(not(unix))]
        let physical = meta.created().ok();
        let identity = hash(&serde_json::to_vec(&(&source.repo, &checkout, physical))?);
        Ok(Self {
            dir,
            checkout,
            source,
            identity,
        })
    }

    fn start(storage: &Path, repo: &Path) -> AppResult<Self> {
        let repo = repo.canonicalize()?;
        if !is_git_root(&repo) || repo.starts_with(storage) {
            return Err(invalid("Escolha um repositório Git de origem."));
        }
        let dir = location(storage, &repo)?;
        private(storage)?;
        if dir.exists() {
            return Self::from_dir(storage, dir);
        }
        fs::create_dir(&dir)?;
        let result = (|| {
            // Chat and checkpoint stores are keyed by canonical checkout path.
            let id = Uuid::new_v4().to_string();
            let before = create_git(&repo, &dir, &id)?;
            replace_file(
                &dir.join("origin.json"),
                &serde_json::to_vec(&Origin { id, repo, before })?,
            )?;
            Self::from_dir(storage, dir.clone())
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&dir);
        }
        result
    }

    fn changes(&self) -> AppResult<Vec<Delta>> {
        let current = snapshot::scan(Scope::Experiment, &self.checkout, |_, _, _| Ok(()))?;
        Ok(snapshot::diff(&self.source.before, &current))
    }

    fn revision(&self, changes: &[Delta]) -> AppResult<String> {
        Ok(hash(&serde_json::to_vec(&(&self.identity, changes))?))
    }

    fn review(&self, status: &mut Status) -> AppResult<()> {
        match self.changes() {
            Ok(changes) => {
                status.files = summary(&changes);
                status.revision = Some(self.revision(&changes)?);
            }
            Err(error) => {
                status.review_failure = Some(ReviewFailure {
                    reason: match error {
                        AppError::InvalidInput(reason) => reason,
                        _ => "Verifique o acesso aos arquivos da cópia.".into(),
                    },
                    discard_token: self.identity.clone(),
                });
            }
        }
        Ok(())
    }

    fn verify_identity(&self) -> AppResult<()> {
        let storage = self.dir.parent().ok_or_else(git_failed)?;
        if Self::open(storage, &self.checkout)?.identity != self.identity {
            return Err(invalid(
                "O worktree mudou. Confira o experimento novamente.",
            ));
        }
        Ok(())
    }

    fn finish(&self, revision: &str, action: Action) -> AppResult<()> {
        self.verify_identity()?;
        if action == Action::DiscardWithoutReview {
            if revision != self.identity {
                return Err(invalid("Confirme o descarte deste worktree sem revisão."));
            }
            return Ok(());
        }
        let changes = self.changes()?;
        if revision.is_empty() || self.revision(&changes)? != revision {
            return Err(invalid("A versão mudou. Revise as alterações novamente."));
        }
        if action == Action::Apply {
            // An ignored link or special file replacing a regular file is not a deletion.
            for change in changes.iter().filter(|change| change.after.is_none()) {
                if snapshot::read(Scope::Experiment, &self.checkout, &change.path)?.is_some() {
                    return Err(invalid("A versão mudou. Revise as alterações novamente."));
                }
            }
            snapshot::apply(Scope::Experiment, &self.source.repo, &changes, |path, _| {
                snapshot::read(Scope::Experiment, &self.checkout, path)?
                    .map(|(_, bytes)| bytes)
                    .ok_or_else(git_failed)
            })?;
        }
        Ok(())
    }

    fn cleanup(self) -> AppResult<()> {
        // Retire only this checkout. A new one can never reuse its conversation or blobs.
        self.verify_identity()?;
        let versions = checkpoints(&self.checkout)?;
        fs::remove_dir_all(&self.dir)?;
        if versions.exists() {
            fs::remove_dir_all(versions)?;
        }
        Ok(())
    }

    // A broken project configuration may prevent Repository::load from ever reopening the copy.
    fn discard_from_origin(
        storage: &Path,
        repo: &Path,
        revision: &str,
        action: Action,
    ) -> AppResult<()> {
        if !matches!(action, Action::Discard | Action::DiscardWithoutReview) {
            return Err(invalid(
                "Retome o experimento antes de aplicar as alterações.",
            ));
        }
        let work = Self::from_origin(storage, repo)?;
        work.finish(revision, action)?;
        work.cleanup()
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ReviewFailure {
    reason: String,
    discard_token: String,
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Status {
    available: bool,
    active: bool,
    resume: bool,
    files: Vec<Change>,
    revision: Option<String>,
    review_failure: Option<ReviewFailure>,
}

fn status(storage: &Path, repo: &Path, review: bool) -> AppResult<Status> {
    let active = repo.starts_with(storage);
    let available = is_git_root(repo);
    let resume = available && !active && location(storage, repo)?.join("origin.json").is_file();
    let mut status = Status {
        available,
        active,
        resume,
        ..Status::default()
    };
    if review {
        if active {
            Experiment::open(storage, repo)?.review(&mut status)?;
        } else if resume {
            Experiment::from_origin(storage, repo)?.review(&mut status)?;
        }
    }
    Ok(status)
}

#[tauri::command]
pub(crate) async fn code_experiment_status(
    review: bool,
    state: State<'_, ManagedAppState>,
) -> AppResult<Status> {
    let repo = root(&state)?;
    blocking(move || status(&base()?, &repo, review)).await
}

#[derive(Deserialize, PartialEq, Eq, Copy, Clone)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Action {
    Start,
    Apply,
    Discard,
    DiscardWithoutReview,
}

#[derive(Serialize)]
pub(crate) struct SwitchResult {
    workspace: WorkspaceUpdate,
    warning: Option<String>,
}

#[tauri::command]
pub(crate) async fn switch_code_experiment(
    action: Action,
    revision: Option<String>,
    from_origin: bool,
    confirmed: bool,
    app: AppHandle,
    state: State<'_, ManagedAppState>,
) -> AppResult<SwitchResult> {
    if !confirmed {
        return Err(invalid("Confirme a troca do ambiente de Code."));
    }
    let _turn = state.reserve_turn()?;
    let _install = state
        .node_modules
        .try_lock()
        .map_err(|_| AppError::InstallRunning)?;
    let repo = root(&state)?;
    if from_origin {
        blocking(move || {
            Experiment::discard_from_origin(
                &base()?,
                &repo,
                revision.as_deref().unwrap_or(""),
                action,
            )
        })
        .await?;
        return Ok(SwitchResult {
            workspace: state.workspace.lock().to_update(),
            warning: None,
        });
    }
    let experiment = blocking(move || {
        let storage = base()?;
        if action == Action::Start {
            Experiment::start(&storage, &repo)
        } else {
            Experiment::open(&storage, &repo)
        }
    })
    .await?;
    let next = if action == Action::Start {
        experiment.checkout.clone()
    } else {
        experiment.source.repo.clone()
    };
    let candidate = next.clone();
    let previous = blocking(move || Repository::load(candidate)).await?;
    let _server = state
        .dev_server
        .stop_for_repo_change(Some(&next), Some(&app))
        .await;
    let _preview = state
        .workbench_preview
        .stop_for_repo_change(Some(&next), Some(&app))
        .await;
    let (repo, cleanup, mut warning) = blocking(move || {
        if action == Action::Start {
            return Ok((previous, None, None));
        }
        experiment.finish(revision.as_deref().unwrap_or(""), action)?;
        let mut warning = None;
        let repo = if action == Action::Apply {
            Repository::load(next).unwrap_or_else(|_| {
                warning = Some("Arquivos aplicados. Confira a configuração do projeto antes de recarregar o catálogo.".into());
                previous
            })
        } else {
            previous
        };
        Ok((repo, Some(experiment), warning))
    }).await?;
    state.reset_sessions().await;
    state.reference_cache.clear();
    let snap = {
        let mut ws = state.workspace.lock();
        repo.apply(&mut ws);
        crate::storybook::monitor::replace(&app, ws.target_repo_path.clone());
        ws.to_update()
    };
    if let Some(work) = cleanup {
        if blocking(move || work.cleanup()).await.is_err() {
            warning = Some("Projeto original aberto. Não foi possível limpar todos os arquivos privados do experimento.".into());
        }
    }
    Ok(SwitchResult {
        workspace: snap,
        warning,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design_systems::{DesignSystemStore, PROFILES_FILE};
    use crate::workspace::WorkspaceState;

    fn project() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let repo = base.join("project");
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::write(repo.join("demo.tsx"), "original").unwrap();
        (temp, repo, base.join("experiments"))
    }

    #[test]
    fn the_worktree_uses_the_saved_agent_profile_and_reviews_only_the_scoped_configuration() {
        let (_temp, repo, storage) = project();
        let mut profiles = DesignSystemStore::default();
        profiles.set_active("shadcn-base-ui").unwrap();
        profiles.save_to_path(&repo).unwrap();
        fs::write(repo.join(".figmify/other.json"), "unrelated").unwrap();
        let original = fs::read(repo.join(PROFILES_FILE)).unwrap();
        let work = Experiment::start(&storage, &repo).unwrap();
        assert_eq!(
            fs::read(work.checkout.join(PROFILES_FILE)).unwrap(),
            original
        );
        assert!(!work.checkout.join(".figmify/other.json").exists());
        let mut ws = WorkspaceState::empty();
        Repository::load(work.checkout.clone())
            .unwrap()
            .apply(&mut ws);
        assert_eq!(ws.active_ds().id, "shadcn-base-ui");
        assert!(ws
            .active_ds()
            .build_acp_context_block()
            .contains("@base-ui/react"));
        assert!(work.changes().unwrap().is_empty());

        ws.design_systems.set_active("shadcn-ui").unwrap();
        ws.design_systems.save_to_path(&work.checkout).unwrap();
        fs::write(work.checkout.join(".figmify/other.json"), "ignored").unwrap();
        fs::write(work.checkout.join("demo.tsx"), "changed").unwrap();
        let mut status = Status::default();
        work.review(&mut status).unwrap();
        assert_eq!(status.files.len(), 2);
        assert_eq!(status.files[0].path, PROFILES_FILE);
        assert_eq!(status.files[0].kind, "modified");
        let revision = status.revision.unwrap();

        profiles.active_mut().name = "Later edit".into();
        profiles.save_to_path(&repo).unwrap();
        assert!(work.finish(&revision, Action::Apply).is_err());
        assert_eq!(fs::read(repo.join("demo.tsx")).unwrap(), b"original");
        fs::write(repo.join(PROFILES_FILE), original).unwrap();
        work.finish(&revision, Action::Apply).unwrap();
        work.cleanup().unwrap();
        Repository::load(repo.clone()).unwrap().apply(&mut ws);
        assert_eq!(ws.active_ds().id, "shadcn-ui");
        assert_eq!(
            fs::read(repo.join(".figmify/other.json")).unwrap(),
            b"unrelated"
        );

        let next = Experiment::start(&storage, &repo).unwrap();
        profiles.save_to_path(&next.checkout).unwrap();
        let revision = next.revision(&next.changes().unwrap()).unwrap();
        next.finish(&revision, Action::Discard).unwrap();
        next.cleanup().unwrap();
        let saved = DesignSystemStore::load_from_path(&repo).unwrap().unwrap();
        assert_eq!(saved.active_id, "shadcn-ui");
    }

    #[test]
    fn invalid_or_linked_profiles_cannot_be_applied_or_restored_through_checkpoints() {
        let (_temp, repo, storage) = project();
        let work = Experiment::start(&storage, &repo).unwrap();
        let profile = DesignSystemStore::default()
            .save_to_path(&work.checkout)
            .unwrap();
        let changes = work.changes().unwrap();
        assert_eq!(summary(&changes)[0].kind, "added");
        assert!(snapshot::read(Scope::Checkpoint, &work.checkout, PROFILES_FILE).is_err());
        let revision = work.revision(&changes).unwrap();
        fs::write(&profile, r#"{"activeId":"missing","profiles":[]}"#).unwrap();
        assert!(work.changes().is_err());
        assert!(work.finish(&revision, Action::Apply).is_err());
        assert!(!repo.join(PROFILES_FILE).exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            fs::remove_file(&profile).unwrap();
            let other = DesignSystemStore::default().save_to_path(&storage).unwrap();
            symlink(&other, &profile).unwrap();
            assert!(work.changes().is_err());
            fs::remove_file(&profile).unwrap();
            fs::remove_dir(work.checkout.join(".figmify")).unwrap();
            symlink(storage.join(".figmify"), work.checkout.join(".figmify")).unwrap();
            assert!(work.changes().is_err());
            assert!(work.finish(&revision, Action::Apply).is_err());
            assert!(!repo.join(PROFILES_FILE).exists());
        }
    }

    #[test]
    fn origin_can_discard_an_unopenable_worktree_but_cannot_apply_or_target_another_one() {
        let (_temp, repo, storage) = project();
        let profile = DesignSystemStore::default().save_to_path(&repo).unwrap();
        let original = fs::read(&profile).unwrap();
        let checkout = Experiment::start(&storage, &repo).unwrap().checkout;
        fs::write(checkout.join(PROFILES_FILE), b"{").unwrap();
        let resumed = Experiment::start(&storage, &repo).unwrap();
        assert!(Repository::load(resumed.checkout).is_err());
        let review = status(&storage, &repo, true).unwrap();
        assert!(review.resume && !review.active && review.revision.is_none());
        let failure = review.review_failure.unwrap();
        assert!(failure.reason.contains("Design System"));
        let token = failure.discard_token;
        let discard = |revision: &str, action| {
            Experiment::discard_from_origin(&storage, &repo, revision, action)
        };
        assert!(discard("", Action::DiscardWithoutReview).is_err());
        assert!(discard(&token, Action::Apply).is_err());
        assert!(discard(&token, Action::Discard).is_err());
        assert!(checkout.exists());
        discard(&token, Action::DiscardWithoutReview).unwrap();
        assert!(!status(&storage, &repo, false).unwrap().resume);
        assert!(!checkout.exists());
        assert_eq!(fs::read(&profile).unwrap(), original);

        let next = Experiment::start(&storage, &repo).unwrap();
        assert!(discard(&token, Action::DiscardWithoutReview).is_err());
        let reviewed = status(&storage, &repo, true).unwrap().revision.unwrap();
        fs::write(next.checkout.join("demo.tsx"), "newer").unwrap();
        assert!(discard(&reviewed, Action::Discard).is_err());
        let fresh = status(&storage, &repo, true).unwrap().revision.unwrap();
        assert!(discard(&fresh, Action::Apply).is_err());
        discard(&fresh, Action::Discard).unwrap();
        assert!(!next.checkout.exists());
        assert_eq!(fs::read(repo.join("demo.tsx")).unwrap(), b"original");
    }

    #[test]
    fn oversized_worktree_can_only_be_discarded_with_its_own_explicit_confirmation() {
        let (_temp, repo, storage) = project();
        let work = Experiment::start(&storage, &repo).unwrap();
        let path = work.checkout.clone();
        let revision = work.revision(&work.changes().unwrap()).unwrap();
        fs::write(path.join("demo.tsx"), "experiment").unwrap();
        fs::File::create(path.join("movie.mp4"))
            .unwrap()
            .set_len(257 * 1024 * 1024)
            .unwrap();
        let mut status = Status::default();
        work.review(&mut status).unwrap();
        assert!(status.revision.is_none());
        let failure = status.review_failure.unwrap();
        assert!(failure.reason.contains("256 MiB"));
        let token = failure.discard_token;
        assert!(work.finish(&revision, Action::Apply).is_err());
        assert!(work.finish(&token, Action::Apply).is_err());
        assert!(work.finish(&revision, Action::Discard).is_err());
        assert!(work
            .finish(&revision, Action::DiscardWithoutReview)
            .is_err());
        assert!(work.finish("", Action::DiscardWithoutReview).is_err());
        let resumed = Experiment::open(&storage, &path).unwrap();
        resumed
            .finish(&token, Action::DiscardWithoutReview)
            .unwrap();
        resumed.cleanup().unwrap();
        assert!(!path.exists());
        assert_eq!(fs::read(repo.join("demo.tsx")).unwrap(), b"original");
        let next = Experiment::start(&storage, &repo).unwrap();
        assert!(next.finish(&token, Action::DiscardWithoutReview).is_err());
        // A stale cleanup must never remove a later experiment in the same storage folder.
        assert!(work.cleanup().is_err());
        assert!(next.checkout.exists());
    }

    #[test]
    fn detached_private_worktree_uses_dirty_bytes_without_reading_git_config_and_requires_fresh_review(
    ) {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let repo = base.join("project");
        let storage = base.join("experiments");
        fs::create_dir_all(repo.join(".git/hooks")).unwrap();
        fs::write(
            repo.join(".git/config"),
            b"invalid config that Git would reject",
        )
        .unwrap();
        fs::write(repo.join(".git/HEAD"), b"keep").unwrap();
        fs::write(repo.join(".git/index"), b"staged").unwrap();
        fs::write(repo.join(".gitattributes"), b"* filter=custom").unwrap();
        fs::write(repo.join("app file.tsx"), b"dirty").unwrap();
        fs::write(repo.join("arquivo ç.json"), b"{}").unwrap();
        fs::write(repo.join(".env"), b"skip").unwrap();
        let work = Experiment::start(&storage, &repo).unwrap();
        assert!(work.checkout.join(".git").is_file());
        assert!(work
            .dir
            .join("mirror/worktrees")
            .join(&work.source.id)
            .join("index")
            .is_file());
        assert_eq!(
            fs::read(work.checkout.join("app file.tsx")).unwrap(),
            b"dirty"
        );
        assert!(!work.checkout.join(".env").exists());
        assert!(work.changes().unwrap().is_empty());
        fs::write(work.checkout.join("app file.tsx"), b"experiment").unwrap();
        let revision = work.revision(&work.changes().unwrap()).unwrap();
        fs::write(work.checkout.join("new.tsx"), b"new").unwrap();
        assert!(work.finish(&revision, Action::Apply).is_err());
        let revision = work.revision(&work.changes().unwrap()).unwrap();
        fs::write(repo.join("app file.tsx"), b"later").unwrap();
        assert!(work.finish(&revision, Action::Apply).is_err());
        assert!(!repo.join("new.tsx").exists());
        fs::write(repo.join("app file.tsx"), b"dirty").unwrap();
        work.finish(&revision, Action::Apply).unwrap();
        assert_eq!(fs::read(repo.join("app file.tsx")).unwrap(), b"experiment");
        assert_eq!(fs::read(repo.join(".git/HEAD")).unwrap(), b"keep");
        assert_eq!(fs::read(repo.join(".git/index")).unwrap(), b"staged");
        assert_eq!(fs::read(repo.join("new.tsx")).unwrap(), b"new");
    }

    #[test]
    fn experiments_resume_then_discard_without_reusing_a_session() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().canonicalize().unwrap();
        let repo = base.join("project");
        let storage = base.join("experiments");
        fs::create_dir_all(&repo).unwrap();
        fs::write(repo.join(".git"), b"linked worktree marker").unwrap();
        fs::write(repo.join("page.tsx"), "original").unwrap();
        let first = Experiment::start(&storage, &repo).unwrap();
        let first_path = first.checkout.clone();
        fs::write(first.checkout.join("page.tsx"), "experiment").unwrap();
        let resumed = Experiment::start(&storage, &repo).unwrap();
        assert_eq!(first_path, resumed.checkout);
        let revision = resumed.revision(&resumed.changes().unwrap()).unwrap();
        resumed.finish(&revision, Action::Discard).unwrap();
        resumed.cleanup().unwrap();
        assert!(!first_path.exists());
        assert_eq!(fs::read(repo.join("page.tsx")).unwrap(), b"original");
        let second = Experiment::start(&storage, &repo).unwrap();
        assert_ne!(first_path, second.checkout);
        fs::write(second.checkout.join("page.tsx"), "experiment").unwrap();
        assert!(second.finish(&revision, Action::Apply).is_err());
        #[cfg(unix)]
        {
            fs::remove_file(second.checkout.join("page.tsx")).unwrap();
            std::os::unix::fs::symlink(repo.join("page.tsx"), second.checkout.join("page.tsx"))
                .unwrap();
            let revision = second.revision(&second.changes().unwrap()).unwrap();
            assert!(second.finish(&revision, Action::Apply).is_err());
            assert!(repo.join("page.tsx").is_file());
        }
    }
}
