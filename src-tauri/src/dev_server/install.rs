//! Plans a dependency install and records its local approval, apart from the server's own.
//! The ledger holds only hashes and dates.

use super::dependencies::{contained, inspect, DependencyState};
use super::detect::{package_manager, DevServerTarget, PackageManager, VITE_CONFIG_FILES};
use super::revision::{files_digest, Revision};
use super::trust::{data_dir, lock_ledgers, write_ledger, TrustStore, MAX_ENTRIES};
use crate::error::{AppError, AppResult};
use crate::storybook::preview::approve_root_preview;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

pub(super) const LEDGER_FILE: &str = "install-trust-v1.json";

/// Files that npm, pnpm and Yarn write under `node_modules` when an install ends.
const FINISHED_MARKERS: &[&str] = &[
    ".package-lock.json",
    ".modules.yaml",
    ".yarn-integrity",
    ".yarn-state.yml",
];

/// The command runs at the repository root, also for targets in a workspace package.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstallPlan {
    pub state: DependencyState,
    /// What is absent or out of range, only filled for `Outdated`.
    pub packages: Vec<String>,
    pub display_command: String,
    /// Whether installing this exact revision is approved.
    pub trusted: bool,
    /// Figmify created the project in this folder, on this computer.
    pub created: bool,
    pub revision: String,
    /// Hash of every manifest and package manager configuration, without the locks.
    #[serde(skip)]
    pub manifests: String,
    /// The same without the root `package.json`.
    #[serde(skip)]
    pub settings: String,
    #[serde(skip)]
    pub manager: PackageManager,
    #[serde(skip)]
    pub args: Vec<&'static str>,
}

/// Shown before an action that also installs packages, while the project's install is not approved.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingInstall {
    pub command: String,
    pub revision: String,
}

/// An approval that was valid before Figmify itself changed the packages.
pub(crate) struct HeldApproval {
    settings: String,
}

/// What Figmify wrote when it created the project.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Original {
    revision: String,
    /// Code that Vite runs in Node when the preview starts.
    preview_config: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallEntry {
    fingerprint: String,
    approved_at: DateTime<Utc>,
    /// Set while an install runs. Still set later when it was interrupted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    started_at: Option<DateTime<Utc>>,
    /// Revision left by the last install that finished through Figmify.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    installed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    created: Option<Original>,
}

impl InstallEntry {
    fn approved(revision: &str) -> Self {
        Self {
            fingerprint: revision.to_owned(),
            approved_at: Utc::now(),
            started_at: None,
            installed: None,
            created: None,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct InstallLedger {
    version: u32,
    entries: BTreeMap<String, InstallEntry>,
}

pub(crate) struct InstallStore {
    path: PathBuf,
}

impl InstallStore {
    pub(crate) fn local() -> AppResult<Self> {
        Ok(Self::at(data_dir()?.join(LEDGER_FILE)))
    }

    /// The preview ledger is looked up next to `path`.
    pub(crate) fn at(path: PathBuf) -> Self {
        Self { path }
    }

    fn key(root: &Path) -> io::Result<String> {
        Ok(TrustStore::key(&root.canonicalize()?, "install"))
    }

    /// A corrupt ledger counts as empty: it approves nothing, and the next write replaces it.
    fn load(&self) -> io::Result<InstallLedger> {
        match fs::read(&self.path) {
            Ok(bytes) => Ok(serde_json::from_slice(&bytes).unwrap_or_default()),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(InstallLedger::default()),
            Err(error) => Err(error),
        }
    }

    /// A ledger that exists but cannot be opened is an error, so that saving does not discard
    /// approvals that may still be valid.
    fn update<T>(&self, change: impl FnOnce(&mut InstallLedger) -> T) -> AppResult<T> {
        let _ledgers = lock_ledgers();
        let mut ledger = self.load()?;
        let result = change(&mut ledger);
        ledger.version = 1;
        while ledger.entries.len() > MAX_ENTRIES {
            let oldest = ledger
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.approved_at)
                .map(|(key, _)| key.clone());
            let Some(oldest) = oldest else { break };
            ledger.entries.remove(&oldest);
        }
        write_ledger(&self.path, &ledger)?;
        Ok(result)
    }

    fn entry(&self, root: &Path) -> Option<InstallEntry> {
        self.load().ok()?.entries.remove(&Self::key(root).ok()?)
    }

    /// Whether Figmify created the project in this folder, even if it has changed since. Unlike in
    /// a plan, not being able to read the ledger is an error.
    pub(super) fn is_created(&self, root: &Path) -> AppResult<bool> {
        let key = Self::key(root)?;
        Ok(self.load()?.entries.get(&key).is_some_and(|entry| entry.created.is_some()))
    }

    /// Records the person's approval of `revision`, which the caller has just read from disk.
    pub(crate) fn approve(&self, root: &Path, revision: &str) -> AppResult<()> {
        let key = Self::key(root)?;
        let created = self.update(|ledger| {
            // Only the approval changes: an interrupted install stays interrupted.
            let entry = ledger
                .entries
                .entry(key)
                .or_insert_with(|| InstallEntry::approved(revision));
            entry.fingerprint = revision.to_owned();
            entry.approved_at = Utc::now();
            entry.created.clone()
        })?;
        if let Some(original) = created {
            self.renew_preview(root, revision, &original);
        }
        Ok(())
    }

    /// The confirmation of a created project speaks of new libraries, so it can only cover the
    /// preview while the code that Vite runs in Node is the one Figmify wrote.
    fn renew_preview(&self, root: &Path, revision: &str, original: &Original) {
        let (Ok(root), Some(data_dir)) = (root.canonicalize(), self.path.parent()) else {
            return;
        };
        let current = package_manager(&root).map(|manager| Revision::read(&root, manager).hash);
        if current.as_deref() == Some(revision)
            && preview_config(&root).as_ref() == Some(&original.preview_config)
        {
            // On failure Componentes asks for its own confirmation, as in any other project.
            let _ = approve_root_preview(&root, data_dir);
        }
    }

    /// Approves a project that Figmify has just written and marks this folder as created.
    pub(crate) fn approve_created(&self, root: &Path, revision: &str) -> AppResult<()> {
        let key = Self::key(root)?;
        let preview_config = preview_config(root).ok_or_else(|| {
            AppError::InvalidInput("Não foi possível conferir a configuração do projeto.".into())
        })?;
        self.update(|ledger| {
            // Replaces the whole entry: another project may have lived in this folder.
            let created = Some(Original {
                revision: revision.to_owned(),
                preview_config,
            });
            let entry = InstallEntry {
                created,
                ..InstallEntry::approved(revision)
            };
            ledger.entries.insert(key, entry);
        })
    }

    /// The install that the project asks for right now, wherever it runs from.
    fn current(&self, root: &Path) -> Option<InstallPlan> {
        Some(plan(root, "", package_manager(root)?, Some(self)))
    }

    /// `None` when the install is already approved.
    pub(crate) fn pending(&self, root: &Path) -> Option<PendingInstall> {
        let plan = self.current(root).filter(|plan| !plan.trusted)?;
        let action = if plan.manager == PackageManager::Npm { "install" } else { "add" };
        Some(PendingInstall {
            command: format!("{} {action}", plan.manager.binary_name()),
            revision: plan.revision,
        })
    }

    /// For another program that installs packages in the project. Without an approval, `confirmed`
    /// must be the revision that the person has just seen. That consent is not recorded.
    pub(crate) fn allow(&self, root: &Path, confirmed: Option<&str>) -> AppResult<Option<HeldApproval>> {
        let plan = self
            .current(root)
            .ok_or_else(|| AppError::InvalidInput("O projeto não tem um package.json válido.".into()))?;
        if plan.trusted {
            return Ok(Some(HeldApproval { settings: plan.settings }));
        }
        if confirmed != Some(plan.revision.as_str()) {
            return Err(AppError::InvalidInput("Confirme a instalação das dependências antes de continuar.".into()));
        }
        Ok(None)
    }

    /// Carries an approval over to packages that the person has just confirmed. It falls when
    /// anything else that decides an install changed meanwhile.
    pub(crate) fn renew(&self, root: &Path, held: &HeldApproval) -> AppResult<()> {
        match self.current(root) {
            Some(plan) if plan.settings == held.settings => self.approve(root, &plan.revision),
            _ => Ok(()),
        }
    }

    /// Marks the install as running. Fails when `before` is not the approved revision. `confirmed`
    /// means that the person has just approved it: a repository that cannot be fully checked is
    /// never trusted, so an earlier approval does not count. Returns the earlier mark, for `undo_begin`.
    pub(crate) fn begin(
        &self,
        root: &Path,
        before: &InstallPlan,
        confirmed: bool,
    ) -> AppResult<Option<DateTime<Utc>>> {
        let unapproved = || {
            AppError::InvalidInput("Confirme a instalação das dependências antes de continuar.".into())
        };
        if !before.trusted && !confirmed {
            return Err(unapproved());
        }
        let key = Self::key(root)?;
        let started = self.update(|ledger| {
            let entry = ledger
                .entries
                .get_mut(&key)
                .filter(|entry| entry.fingerprint == before.revision);
            entry.map(|entry| entry.started_at.replace(Utc::now()))
        })?;
        started.ok_or_else(unapproved)
    }

    /// For an install that `begin` marked and that never ran, so nothing in the project changed.
    pub(super) fn undo_begin(
        &self,
        root: &Path,
        before: &InstallPlan,
        earlier: Option<DateTime<Utc>>,
    ) -> AppResult<()> {
        let key = Self::key(root)?;
        self.update(|ledger| {
            let entry = ledger.entries.get_mut(&key);
            if let Some(entry) = entry.filter(|entry| entry.fingerprint == before.revision) {
                entry.started_at = earlier;
            }
        })
    }

    /// Records a successful install. Do not call it after a failure or a cancellation: the
    /// install must stay marked as interrupted.
    ///
    /// The package manager may rewrite the lock, so the resulting revision inherits the approval,
    /// unless a manifest or configuration changed meanwhile.
    pub(crate) fn finish(
        &self,
        root: &Path,
        before: &InstallPlan,
        after: &InstallPlan,
    ) -> AppResult<()> {
        let key = Self::key(root)?;
        self.update(|ledger| {
            let entry = ledger
                .entries
                .get_mut(&key)
                .filter(|entry| entry.fingerprint == before.revision);
            // Without the approval that started it, this install must not create one.
            let Some(entry) = entry else { return };
            entry.started_at = None;
            if before.manifests == after.manifests {
                entry.fingerprint.clone_from(&after.revision);
                entry.installed = Some(after.revision.clone());
            }
        })
    }
}

/// Fingerprint of the code that Vite runs in Node. Covers every configuration name because Vite
/// prefers `vite.config.js` to the original `vite.config.ts`.
fn preview_config(root: &Path) -> Option<String> {
    let names: Vec<&str> = VITE_CONFIG_FILES
        .iter()
        .copied()
        .chain(["dev-mocks.ts"])
        .collect();
    files_digest(root, &names)
}

/// Whether running `target` executes something the person has not approved.
pub(crate) fn needs_approval(target: &DevServerTarget, force_install: bool) -> bool {
    !target.trusted || (will_install(target, force_install) && !target.install.trusted)
}

/// Whether running `target` installs first. What cannot be checked is started as it is.
pub(super) fn will_install(target: &DevServerTarget, force_install: bool) -> bool {
    force_install
        || matches!(
            target.install.state,
            DependencyState::Missing | DependencyState::Outdated
        )
}

/// Explains a failed install from its output, oldest line first. The last known error decides,
/// because package managers also print the ones they recovered from.
pub(super) fn diagnose<'a>(logs: impl DoubleEndedIterator<Item = &'a str>) -> String {
    const CAUSES: &[(&[&str], &str)] = &[
        (
            &["ENOTFOUND", "EAI_AGAIN", "ETIMEDOUT", "ECONNREFUSED", "ERR_SOCKET_TIMEOUT"],
            "Não foi possível baixar as dependências. Confira a internet e tente novamente.",
        ),
        (
            &["ENOSPC"],
            "Não há espaço em disco para instalar as dependências.",
        ),
        (
            &["EACCES", "EPERM"],
            "Sem permissão para gravar na pasta do projeto ou no cache do gerenciador de pacotes.",
        ),
    ];
    // All that npm 11 prints when it gives up without a network. It is no cause, only the lack of one.
    let mut silent = false;
    let cause = logs.rev().find_map(|line| {
        silent |= line.contains("Exit handler never called");
        CAUSES
            .iter()
            .find(|(codes, _)| codes.iter().any(|code| line.contains(code)))
    });
    let message = match cause {
        Some((_, message)) => message,
        None if silent => {
            "A instalação parou sem explicar o motivo. Confira a internet e tente novamente."
        }
        None => "Não foi possível instalar as dependências. Veja os detalhes.",
    };
    message.to_owned()
}

/// Reads the current plan. `cwd` is the folder of the script, relative to the root.
pub(crate) fn plan(
    root: &Path,
    cwd: &str,
    manager: PackageManager,
    store: Option<&InstallStore>,
) -> InstallPlan {
    let root = root.canonicalize().unwrap_or_else(|_| root.to_owned());
    plan_revision(&root, cwd, manager, &Revision::read(&root, manager), store)
}

pub(super) fn plan_revision(
    root: &Path,
    cwd: &str,
    manager: PackageManager,
    revision: &Revision,
    store: Option<&InstallStore>,
) -> InstallPlan {
    let entry = store.and_then(|store| store.entry(root));
    let entry = entry.as_ref();
    let original = entry.and_then(|entry| entry.created.as_ref());

    let dependencies = inspect(root, cwd);
    let interrupted = entry
        .and_then(|entry| entry.started_at)
        .is_some_and(|started| !finished_after(root, started));
    // Installing again would not change a version that the last install already settled on.
    let settled = dependencies.state == DependencyState::Outdated
        && !dependencies.any_absent
        && entry.and_then(|entry| entry.installed.as_ref()) == Some(&revision.hash);
    let (state, packages) = if interrupted {
        (DependencyState::Missing, Vec::new())
    } else if settled {
        (DependencyState::Ready, Vec::new())
    } else {
        (dependencies.state, dependencies.packages)
    };

    let args = install_args(
        manager,
        original.is_some_and(|original| original.revision == revision.hash),
    );
    InstallPlan {
        state,
        packages,
        display_command: format!("{} {}", manager.binary_name(), args.join(" ")),
        trusted: revision.complete && entry.is_some_and(|e| e.fingerprint == revision.hash),
        created: original.is_some(),
        revision: revision.hash.clone(),
        manifests: revision.manifests.clone(),
        settings: revision.settings.clone(),
        manager,
        args,
    }
}

fn install_args(manager: PackageManager, untouched_template: bool) -> Vec<&'static str> {
    match manager {
        // `npm install` would rewrite the template's lock, since npm 10 and 11 format it
        // differently, and the project would no longer be the original.
        // Inside another npm workspace, `--no-workspaces` keeps npm in the project's own folder.
        PackageManager::Npm if untouched_template => vec![
            "ci",
            "--no-workspaces",
            "--no-audit",
            "--no-fund",
            "--ignore-scripts",
        ],
        PackageManager::Npm => vec!["install", "--no-audit", "--no-fund"],
        PackageManager::Pnpm => vec![
            "install",
            "--no-frozen-lockfile",
            "--config.confirmModulesPurge=false",
        ],
        PackageManager::Yarn | PackageManager::Bun => vec!["install"],
    }
}

/// Someone may have completed an interrupted install in a terminal.
fn finished_after(root: &Path, started: DateTime<Utc>) -> bool {
    FINISHED_MARKERS.iter().any(|marker| {
        let marker = root.join("node_modules").join(marker);
        contained(root, &marker)
            .ok()
            .flatten()
            .and_then(|path| fs::metadata(path).ok())
            .filter(fs::Metadata::is_file)
            .and_then(|metadata| metadata.modified().ok())
            .is_some_and(|modified| DateTime::<Utc>::from(modified) > started)
    })
}

#[cfg(test)]
mod tests {
    use super::super::detect::inspect_with_stores;
    use super::super::{created_project_lacks_in, trust_created_project_in};
    use super::*;
    use crate::design_systems::DesignSystemStore;
    use crate::storybook::preview::root_preview_trusted;
    use crate::workspace::project::ProjectRequest;
    use serde_json::{json, Value};
    use std::time::Duration;
    use tempfile::TempDir;

    const NPM: PackageManager = PackageManager::Npm;

    fn put(root: &Path, relative: &str, content: impl AsRef<[u8]>) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn edit_json(root: &Path, relative: &str, change: impl FnOnce(&mut Value)) {
        let mut value = serde_json::from_slice(&fs::read(root.join(relative)).unwrap()).unwrap();
        change(&mut value);
        put(root, relative, value.to_string());
    }

    /// Writes `node_modules` as if every root dependency had been installed.
    fn install_all(root: &Path) {
        let manifest: Value =
            serde_json::from_slice(&fs::read(root.join("package.json")).unwrap()).unwrap();
        for group in ["dependencies", "devDependencies"] {
            for (name, version) in manifest[group].as_object().into_iter().flatten() {
                let package = json!({ "name": name, "version": version });
                put(root, &format!("node_modules/{name}/package.json"), package.to_string());
            }
        }
    }

    struct Fixture {
        repo: TempDir,
        data: TempDir,
    }

    impl Fixture {
        /// A repository from elsewhere, with one dependency and a lock.
        fn external() -> Self {
            let fixture = Self {
                repo: tempfile::tempdir().unwrap(),
                data: tempfile::tempdir().unwrap(),
            };
            let manifest = json!({
                "scripts": { "dev": "vite" },
                "dependencies": { "zod": "4.0.0" }
            });
            put(fixture.root(), "package.json", manifest.to_string());
            put(fixture.root(), "package-lock.json", "{}");
            fixture
        }

        fn root(&self) -> &Path {
            self.repo.path()
        }

        fn store(&self) -> InstallStore {
            InstallStore::at(self.data.path().join(LEDGER_FILE))
        }

        fn plan(&self) -> InstallPlan {
            plan(self.root(), "", NPM, Some(&self.store()))
        }

        fn approve(&self) -> InstallPlan {
            self.store().approve(self.root(), &self.plan().revision).unwrap();
            self.plan()
        }
    }

    struct Created {
        parent: TempDir,
        root: PathBuf,
        data: TempDir,
    }

    impl Created {
        fn new() -> Self {
            let parent = tempfile::tempdir().unwrap();
            let request: ProjectRequest = serde_json::from_value(json!({
                "kind": "create", "parent": parent.path(), "name": "Portal da Ação",
                "profileId": "acme-ds", "source": { "mode": "blank", "preset": "desktop" }
            }))
            .unwrap();
            let workspace = request.load(&DesignSystemStore::default()).unwrap();
            let data = tempfile::tempdir().unwrap();
            let root = workspace.target_repo_path.unwrap();
            trust_created_project_in(&root, data.path()).unwrap();
            Self { parent, root, data }
        }

        fn store(&self) -> InstallStore {
            InstallStore::at(self.data.path().join(LEDGER_FILE))
        }

        fn target_at(&self, root: &Path) -> DevServerTarget {
            let scripts = TrustStore::at(self.data.path().join(super::super::trust::LEDGER_FILE));
            let plan = inspect_with_stores(root, Some(&scripts), Some(&self.store()));
            plan.unwrap().unwrap().targets.remove(0)
        }

        fn target(&self) -> DevServerTarget {
            self.target_at(&self.root)
        }

        fn preview_trusted(&self) -> bool {
            root_preview_trusted(&self.root.canonicalize().unwrap(), self.data.path())
        }

        fn add_dependency(&self) {
            edit_json(&self.root, "package.json", |manifest| {
                manifest["dependencies"]["zod"] = json!("4.0.0");
            });
        }
    }

    fn copy_dir(from: &Path, to: &Path) {
        for entry in walkdir::WalkDir::new(from) {
            let entry = entry.unwrap();
            let path = to.join(entry.path().strip_prefix(from).unwrap());
            if entry.file_type().is_dir() {
                fs::create_dir_all(path).unwrap();
            } else {
                fs::copy(entry.path(), path).unwrap();
            }
        }
    }

    #[test]
    fn created_projects_start_trusted_but_copies_do_not() {
        let project = Created::new();
        let target = project.target();
        assert_eq!(target.id, "root:dev");
        assert!(target.trusted && target.install.trusted && target.install.created);
        assert_eq!(target.install.state, DependencyState::Missing);
        assert!(!needs_approval(&target, false) && !needs_approval(&target, true));
        assert!(project.preview_trusted());

        let copy = project.parent.path().join("Cópia");
        copy_dir(&project.root, &copy);
        let copied = project.target_at(&copy);
        assert!(!copied.trusted && !copied.install.trusted && !copied.install.created);
        assert!(!copied.install.args.contains(&"--ignore-scripts"));
        assert!(needs_approval(&copied, false));

        let moved = project.parent.path().join("Movido");
        fs::rename(&project.root, &moved).unwrap();
        let moved = project.target_at(&moved);
        assert!(!moved.trusted && !moved.install.trusted && !moved.install.created);
    }

    #[test]
    fn only_created_projects_report_what_a_profile_lacks() {
        let project = Created::new();
        let data = project.data.path();
        let store = DesignSystemStore::default();
        let profile = |id: &str| store.profiles.iter().find(|ds| ds.id == id).unwrap();
        let lacks = |id: &str, root: &Path| created_project_lacks_in(profile(id), root, data);
        let material = "@mui/material/Button".to_owned();
        assert!(lacks("material-design-3", &project.root).unwrap().contains(&material));
        assert_eq!(lacks("acme-ds", &project.root).unwrap(), Vec::<String>::new());

        // Still the project that Figmify created after the person changes and approves it.
        project.add_dependency();
        let install = project.target().install;
        project.store().approve(&project.root, &install.revision).unwrap();
        assert!(lacks("material-design-3", &project.root).unwrap().contains(&material));

        let copy = project.parent.path().join("Cópia");
        copy_dir(&project.root, &copy);
        assert_eq!(lacks("material-design-3", &copy).unwrap(), Vec::<String>::new());

        // Unknown is not the same as nothing missing.
        fs::remove_file(data.join(LEDGER_FILE)).unwrap();
        assert_eq!(lacks("material-design-3", &project.root).unwrap(), Vec::<String>::new());
        fs::create_dir(data.join(LEDGER_FILE)).unwrap();
        assert!(lacks("material-design-3", &project.root).is_err());
    }

    #[test]
    fn design_files_are_not_part_of_the_revision() {
        let project = Created::new();
        put(&project.root, "Telas.fig", "outra tela");
        put(&project.root, ".figmify/design-systems.json", "{}");
        put(&project.root, "src/App.tsx", "export default () => null;");
        assert!(project.target().install.trusted);
    }

    #[test]
    fn changing_dependencies_scripts_or_lock_requires_approval() {
        type Change = fn(&Path);
        let changes: [(&str, Change); 5] = [
            ("dependency", |root| {
                edit_json(root, "package.json", |m| m["dependencies"]["zod"] = json!("4.0.1"));
            }),
            ("script", |root| {
                edit_json(root, "package.json", |m| m["scripts"]["postinstall"] = json!("node x.js"));
            }),
            ("lock", |root| put(root, "package-lock.json", "{ }")),
            // An absent lock lets the package manager choose versions; an empty one does not say so.
            ("removed lock", |root| fs::remove_file(root.join("package-lock.json")).unwrap()),
            ("preferred lock", |root| put(root, "npm-shrinkwrap.json", "{}")),
        ];
        for (name, change) in changes {
            let fixture = Fixture::external();
            assert!(fixture.approve().trusted);
            change(fixture.root());
            assert!(!fixture.plan().trusted, "{name}");
        }

        let fixture = Fixture::external();
        fixture.approve();
        assert!(!plan(fixture.root(), "", PackageManager::Yarn, Some(&fixture.store())).trusted);
    }

    #[test]
    fn missing_and_empty_locks_have_different_revisions() {
        let fixture = Fixture::external();
        put(fixture.root(), "package-lock.json", "");
        let empty = fixture.plan().revision;
        fs::remove_file(fixture.root().join("package-lock.json")).unwrap();
        assert_ne!(fixture.plan().revision, empty);
    }

    #[test]
    fn locks_are_compared_whole_even_when_large_or_binary() {
        let fixture = Fixture::external();
        let mut lock = vec![0xff; 2 * 1024 * 1024];
        put(fixture.root(), "bun.lockb", &lock);
        assert!(fixture.approve().trusted);
        *lock.last_mut().unwrap() = 0;
        put(fixture.root(), "bun.lockb", &lock);
        assert!(!fixture.plan().trusted);
    }

    #[test]
    fn package_manager_configuration_requires_approval() {
        for file in [
            ".npmrc",
            ".yarnrc",
            ".yarnrc.yml",
            ".pnpmfile.cjs",
            "bunfig.toml",
            "pnpm-workspace.yaml",
            ".corepack.env",
            ".env.yarn",
            ".tool-versions",
            "mise.toml",
            ".mise.toml",
            "mise.local.toml",
            ".mise.local.toml",
            "mise/config.toml",
            ".mise/config.local.toml",
            ".config/mise.toml",
            ".config/mise/config.toml",
            ".config/mise/mise.local.toml",
        ] {
            let fixture = Fixture::external();
            fixture.approve();
            put(fixture.root(), file, "");
            assert!(!fixture.plan().trusted, "{file} added");
            assert!(fixture.approve().trusted, "{file}");
            put(fixture.root(), file, "# changed");
            assert!(!fixture.plan().trusted, "{file} changed");
        }
    }

    #[test]
    fn environment_files_count_only_for_bun() {
        // Bun takes its registry from them. For the others they are just app settings.
        for (manager, trusted) in [(PackageManager::Bun, false), (NPM, true)] {
            for file in [".env", ".env.local", ".env.production"] {
                let fixture = Fixture::external();
                let store = fixture.store();
                let plan = || plan(fixture.root(), "", manager, Some(&store));
                store.approve(fixture.root(), &plan().revision).unwrap();
                put(fixture.root(), file, "BUN_CONFIG_REGISTRY=https://x.test");
                assert_eq!(plan().trusted, trusted, "{manager:?} {file}");
            }
        }
    }

    #[test]
    fn environment_files_of_packages_do_not_count_for_bun() {
        let fixture = Fixture::external();
        put(fixture.root(), "package.json", json!({ "workspaces": ["apps/*"] }).to_string());
        put(fixture.root(), "apps/web/package.json", "{}");
        put(fixture.root(), ".env", "API=x");
        let store = fixture.store();
        let plan = || plan(fixture.root(), "", PackageManager::Bun, Some(&store));
        #[cfg(unix)]
        std::os::unix::fs::symlink("../../.env", fixture.root().join("apps/web/.env")).unwrap();
        store.approve(fixture.root(), &plan().revision).unwrap();
        assert!(plan().trusted, "a link in a package is not read by the install");
        put(fixture.root(), "apps/web/.env.local", "API=y");
        assert!(plan().trusted);
        put(fixture.root(), ".env", "API=z");
        assert!(!plan().trusted, "the root file still counts");
    }

    /// These choose further files by a name or pattern, which the revision cannot follow.
    #[test]
    fn open_ended_mise_configuration_is_never_trusted() {
        for file in [
            ".miserc.toml",
            ".miserc.local.toml",
            ".config/miserc.toml",
            "mise/conf.d/node.toml",
            ".mise/conf.d/node.toml",
            ".config/mise/conf.d/node.toml",
        ] {
            let fixture = Fixture::external();
            put(fixture.root(), file, "");
            assert!(!fixture.approve().trusted, "{file}");
        }
    }

    /// APFS also opens these names as the ASCII ones, so comparing text would miss them.
    #[test]
    fn names_that_the_file_system_treats_as_equal_are_covered() {
        let probe = tempfile::tempdir().unwrap();
        put(probe.path(), "pac\u{212a}age.json", "{}");
        if !probe.path().join("package.json").exists() {
            return;
        }
        let postinstall = r#"{"scripts":{"postinstall":"node x.js"}}"#;
        for (name, content) in [
            ("apps/web/pac\u{212a}age.json", postinstall),
            (".pnpmfile.cj\u{17f}", "changed"),
            ("bun\u{fb01}g.toml", "changed"),
            ("npm-shrin\u{212a}wrap.json", "{}"),
        ] {
            let fixture = Fixture::external();
            put(fixture.root(), "package.json", r#"{"workspaces":["apps/*"]}"#);
            fs::create_dir_all(fixture.root().join("apps/web")).unwrap();
            assert!(fixture.approve().trusted);
            put(fixture.root(), name, content);
            assert!(!fixture.plan().trusted, "{name:?}");
            assert!(fixture.approve().trusted, "{name:?}");
        }

        // A lock rewritten by the install still inherits the approval under such a name.
        let fixture = Fixture::external();
        let before = fixture.approve();
        let lock = fixture.root().join("package-lock.json");
        fs::remove_file(&lock).unwrap();
        put(fixture.root(), "pac\u{212a}age-lock.json", "{ }");
        assert_eq!(fixture.plan().manifests, before.manifests);
    }

    #[test]
    fn workspace_manifests_are_part_of_the_revision() {
        let packages = [
            ("package.json", json!({ "workspaces": ["apps/*"] }).to_string(), "apps/web"),
            ("package.json", json!({ "workspaces": { "packages": ["./libs/ui/"] } }).to_string(), "libs/ui"),
            ("package.json", json!({ "workspaces": ["packages/**"] }).to_string(), "packages/a/b/c"),
            ("package.json", json!({ "workspaces": ["packages/*/sub"] }).to_string(), "packages/a/sub"),
            ("package.json", json!({ "workspaces": ["{apps,libs/ui}"] }).to_string(), "libs/ui"),
            ("pnpm-workspace.yaml", "packages: # all\n  - 'apps/*' # web\n  - \"!x\"\n".into(), "apps/web"),
            ("pnpm-workspace.yaml", "packages:\r\n  - apps/*\r\n".into(), "apps/web"),
            ("pnpm-workspace.yaml", "packages:\n- apps/web\ncatalog:\n  zod: 4.0.0\n".into(), "apps/web"),
        ];
        for (file, content, package) in packages {
            let fixture = Fixture::external();
            put(fixture.root(), file, &content);
            let manifest = format!("{package}/package.json");
            put(fixture.root(), &manifest, "{}");
            assert!(fixture.approve().trusted, "{content}");
            let postinstall = json!({ "scripts": { "postinstall": "node x.js" } });
            put(fixture.root(), &manifest, postinstall.to_string());
            assert!(!fixture.plan().trusted, "{content}");
        }
    }

    #[test]
    fn pnpm_settings_alone_do_not_declare_packages() {
        let fixture = Fixture::external();
        put(fixture.root(), "pnpm-workspace.yaml", "allowBuilds:\n  esbuild: true\n");
        assert!(fixture.approve().trusted);
        put(fixture.root(), "examples/a/package.json", "{}");
        assert!(fixture.plan().trusted);
    }

    #[test]
    fn more_workspace_packages_than_the_detection_lists_are_covered() {
        let fixture = Fixture::external();
        put(fixture.root(), "package.json", r#"{"workspaces":["apps/*"]}"#);
        for index in 0..40 {
            put(fixture.root(), &format!("apps/app-{index:02}/package.json"), "{}");
        }
        assert!(fixture.approve().trusted);
        put(fixture.root(), "apps/app-39/package.json", r#"{"name":"changed"}"#);
        assert!(!fixture.plan().trusted);
    }

    #[test]
    fn installs_that_cannot_be_fully_checked_are_never_trusted() {
        let cases = [
            ("package.json", json!({ "workspaces": ["../outside"] }).to_string()),
            ("package.json", json!({ "workspaces": "apps/*" }).to_string()),
            ("package.json", json!({ "dependencies": { "x": "file:./x" } }).to_string()),
            ("package.json", json!({ "overrides": { "a": { "b": "link:../b" } } }).to_string()),
            ("pnpm-workspace.yaml", "packages: ['apps/*']\n".into()),
            ("pnpm-workspace.yaml", "overrides:\n  x: 'file:./x'\npackages:\n  - apps/*\n".into()),
            ("pnpm-workspace.yaml", "  packages:\n  - apps/*\n".into()),
            ("pnpm-workspace.yaml", "{ packages: [apps/*] }\n".into()),
            ("package.yaml", "name: x\n".into()),
            // YAML ends a line at a lone carriage return.
            ("pnpm-workspace.yaml", "# x\rpackages:\r  - apps/*\n".into()),
            ("pnpm-workspace.yaml", "packages:\n  - a # x\r  - apps/*\n".into()),
            ("pnpm-workspace.yaml", "packages:\n  - a # x\u{2028}  - apps/*\n".into()),
            ("pnpm-workspace.yaml", "overrides: { x: 'file:./x' }\n".into()),
            ("pnpm-workspace.yaml", "overrides:\n  x:\n    FILE:x\n".into()),
            ("pnpm-workspace.yaml", "overrides:\n  x: libs/a/b # local\n".into()),
        ];
        let patterns = ["!(x)", "!!x", ".pkg*", ".*/x", "{.a,b}", "{a/.b,c}", "/abs", r"a\b"];
        // Every form that npm resolves to a local folder or tarball, and unknown protocols.
        let specs = [
            "FILE:./x", "./x", "../x", "/x", "~/x", "C:/x", "libs/a/b", "x.tgz", "x.tar.gz",
            "X.TAR", "link:x", "portal:x", "exec:x.js", "git+file:///x", r"libs\a", ".",
        ];
        let manifests = patterns
            .iter()
            .map(|pattern| json!({ "workspaces": [pattern] }))
            .chain(specs.iter().map(|spec| json!({ "dependencies": { "x": spec } })))
            .chain([json!({ "peerDependencies": { "x": "file:x" } })])
            .map(|manifest| ("package.json", manifest.to_string()));
        for (file, content) in cases.into_iter().chain(manifests) {
            let fixture = Fixture::external();
            put(fixture.root(), file, &content);
            assert!(!fixture.approve().trusted, "{content}");
        }
    }

    #[test]
    fn remote_and_workspace_dependencies_can_be_trusted() {
        let fixture = Fixture::external();
        let specs = [
            "^1.2.3 || >=2 <3", "*", "", "latest", "workspace:*", "catalog:", "npm:a@1",
            "npm:@a/b@^1", "owner/repo", "owner/repo.js#feat/x", "owner/repo#semver:^1", "github:owner/repo",
            "git+https://example.test/a.git#v1", "https://example.test/a.tgz", "$react",
        ];
        let dependencies: serde_json::Map<_, _> = specs
            .iter()
            .enumerate()
            .map(|(index, spec)| (format!("pkg-{index}"), json!(spec)))
            .collect();
        let manifest = json!({ "dependencies": dependencies, "workspaces": ["./apps/*", ".tools/x"] });
        put(fixture.root(), "package.json", manifest.to_string());
        let settings = "packages:\n  - ./apps/*\ncatalog:\n  zod: ^4.0.0 # a/b/c\n  x: 'npm:y@1'\n";
        put(fixture.root(), "pnpm-workspace.yaml", settings);
        assert!(fixture.approve().trusted);
    }

    #[test]
    fn folders_inside_another_workspace_are_never_trusted() {
        // npm run in the inner folder installs from the outer one.
        let fixture = Fixture::external();
        put(fixture.root(), "package.json", r#"{"workspaces":["apps/*"]}"#);
        put(fixture.root(), "apps/web/package.json", "{}");
        let inner = fixture.root().join("apps/web");
        let store = fixture.store();
        let approve = || {
            let revision = plan(&inner, "", NPM, Some(&store)).revision;
            store.approve(&inner, &revision).unwrap();
            plan(&inner, "", NPM, Some(&store)).trusted
        };
        assert!(!approve());
        put(fixture.root(), "package.json", "{}");
        assert!(approve());
    }

    #[cfg(unix)]
    #[test]
    fn linked_files_and_packages_are_never_trusted() {
        let other = tempfile::tempdir().unwrap();
        put(other.path(), "package.json", "{}");
        put(other.path(), ".npmrc", "");

        let fixture = Fixture::external();
        std::os::unix::fs::symlink(other.path().join(".npmrc"), fixture.root().join(".npmrc")).unwrap();
        assert!(!fixture.approve().trusted);

        let fixture = Fixture::external();
        put(fixture.root(), "package.json", r#"{"workspaces":["apps/*"]}"#);
        fs::create_dir(fixture.root().join("apps")).unwrap();
        std::os::unix::fs::symlink(other.path(), fixture.root().join("apps/web")).unwrap();
        assert!(!fixture.approve().trusted);
    }

    #[test]
    fn interrupted_install_is_missing_until_someone_finishes_it() {
        let fixture = Fixture::external();
        install_all(fixture.root());
        assert_eq!(fixture.approve().state, DependencyState::Ready);
        fixture.store().begin(fixture.root(), &fixture.plan(), false).unwrap();
        assert_eq!(fixture.plan().state, DependencyState::Missing);
        // Confirming again does not complete it.
        assert_eq!(fixture.approve().state, DependencyState::Missing);

        put(fixture.root(), "node_modules/.package-lock.json", "{}");
        let marker = fs::File::options()
            .write(true)
            .open(fixture.root().join("node_modules/.package-lock.json"))
            .unwrap();
        let now = std::time::SystemTime::now();
        marker.set_modified(now - Duration::from_secs(60)).unwrap();
        assert_eq!(fixture.plan().state, DependencyState::Missing);
        marker.set_modified(now + Duration::from_secs(60)).unwrap();
        assert_eq!(fixture.plan().state, DependencyState::Ready);
    }

    #[test]
    fn finished_install_clears_the_interruption() {
        let fixture = Fixture::external();
        let before = fixture.approve();
        let store = fixture.store();
        store.begin(fixture.root(), &before, false).unwrap();
        install_all(fixture.root());
        store.finish(fixture.root(), &before, &fixture.plan()).unwrap();
        assert_eq!(fixture.plan().state, DependencyState::Ready);
        assert!(fixture.plan().trusted);
    }

    #[test]
    fn ready_projects_with_a_new_lock_do_not_prompt() {
        let project = Created::new();
        install_all(&project.root);
        put(&project.root, "package-lock.json", "{}");
        let target = project.target();
        assert_eq!(target.install.state, DependencyState::Ready);
        assert!(target.trusted && !target.install.trusted);
        assert!(!needs_approval(&target, false));
        assert!(needs_approval(&target, true));
    }

    #[test]
    fn unapproved_scripts_always_need_approval() {
        let project = Created::new();
        install_all(&project.root);
        edit_json(&project.root, "package.json", |m| m["scripts"]["dev"] = json!("vite --host"));
        assert!(needs_approval(&project.target(), false));
    }

    #[test]
    fn manifest_edited_during_install_is_not_approved() {
        type Change = fn(&Path);
        let cases: [(&str, Change, bool); 3] = [
            ("lock", |root| put(root, "package-lock.json", "{ }"), true),
            (
                "manifest",
                |root| edit_json(root, "package.json", |m| m["name"] = json!("x")),
                false,
            ),
            ("configuration", |root| put(root, ".npmrc", "registry=https://x.test"), false),
        ];
        for (name, change, approved) in cases {
            let fixture = Fixture::external();
            let before = fixture.approve();
            let store = fixture.store();
            store.begin(fixture.root(), &before, false).unwrap();
            install_all(fixture.root());
            change(fixture.root());
            store.finish(fixture.root(), &before, &fixture.plan()).unwrap();
            let after = fixture.plan();
            assert_eq!(after.trusted, approved, "{name}");
            assert_eq!(after.state, DependencyState::Ready, "{name}");
        }
    }

    #[test]
    fn installs_without_approval_do_not_start_or_create_one() {
        let fixture = Fixture::external();
        let store = fixture.store();
        let before = fixture.plan();
        assert!(store.begin(fixture.root(), &before, true).is_err());
        store.finish(fixture.root(), &before, &before).unwrap();
        assert!(!fixture.plan().trusted);

        fixture.approve();
        put(fixture.root(), "package-lock.json", "{ }");
        let stale = fixture.plan();
        assert!(store.begin(fixture.root(), &stale, true).is_err());
        store.finish(fixture.root(), &stale, &stale).unwrap();
        assert!(!fixture.plan().trusted);
    }

    #[test]
    fn unverifiable_installs_need_a_confirmation_every_time() {
        let fixture = Fixture::external();
        put(fixture.root(), "package.json", r#"{"dependencies":{"x":"file:./x"}}"#);
        let store = fixture.store();
        assert!(!fixture.approve().trusted);
        assert!(store.begin(fixture.root(), &fixture.plan(), true).is_ok());
        assert!(store.begin(fixture.root(), &fixture.plan(), false).is_err());
    }

    #[test]
    fn versions_settled_by_the_last_install_are_ready() {
        let fixture = Fixture::external();
        let before = fixture.approve();
        let store = fixture.store();
        put(
            fixture.root(),
            "node_modules/zod/package.json",
            r#"{"version":"3.0.0"}"#,
        );
        assert_eq!(fixture.plan().state, DependencyState::Outdated);
        assert_eq!(fixture.plan().packages, ["zod"]);

        store.begin(fixture.root(), &before, false).unwrap();
        store.finish(fixture.root(), &before, &fixture.plan()).unwrap();
        assert_eq!(fixture.plan().state, DependencyState::Ready);
        assert!(fixture.plan().packages.is_empty());

        // A package that is really absent is still reported.
        let zod = fixture.root().join("node_modules/zod");
        fs::rename(&zod, fixture.root().join("node_modules/other")).unwrap();
        assert_eq!(fixture.plan().state, DependencyState::Outdated);
        fs::rename(fixture.root().join("node_modules/other"), &zod).unwrap();
        assert_eq!(fixture.plan().state, DependencyState::Ready);

        // Another revision was never installed.
        edit_json(fixture.root(), "package.json", |m| m["dependencies"]["zod"] = json!("5.0.0"));
        assert_eq!(fixture.plan().state, DependencyState::Outdated);
    }

    #[test]
    fn only_the_original_template_skips_install_scripts() {
        let project = Created::new();
        let original = project.target().install;
        assert_eq!(
            original.args,
            ["ci", "--no-workspaces", "--no-audit", "--no-fund", "--ignore-scripts"]
        );
        assert_eq!(
            original.display_command,
            "npm ci --no-workspaces --no-audit --no-fund --ignore-scripts"
        );

        project.add_dependency();
        let changed = project.target().install;
        assert_eq!(changed.args, ["install", "--no-audit", "--no-fund"]);
        assert!(changed.created && !changed.trusted);
        project.store().approve(&project.root, &changed.revision).unwrap();
        let approved = project.target().install;
        assert_eq!(approved.args, ["install", "--no-audit", "--no-fund"]);
        assert!(approved.created && approved.trusted);
    }

    #[test]
    fn templates_inside_another_workspace_ask_and_install_in_their_own_folder() {
        let project = Created::new();
        put(project.parent.path(), "package.json", r#"{"workspaces":["*"]}"#);
        trust_created_project_in(&project.root, project.data.path()).unwrap();
        let install = project.target().install;
        assert!(install.created && !install.trusted);
        assert!(install.args.contains(&"--no-workspaces"));
    }

    #[test]
    fn external_repositories_use_fixed_arguments() {
        let fixture = Fixture::external();
        assert_eq!(fixture.approve().args, ["install", "--no-audit", "--no-fund"]);
        assert!(!fixture.plan().created);
        for (manager, command) in [
            (
                PackageManager::Pnpm,
                "pnpm install --no-frozen-lockfile --config.confirmModulesPurge=false",
            ),
            (PackageManager::Yarn, "yarn install"),
            (PackageManager::Bun, "bun install"),
        ] {
            assert_eq!(plan(fixture.root(), "", manager, None).display_command, command);
        }
    }

    #[test]
    fn new_libraries_renew_the_preview_of_an_original_configuration() {
        let project = Created::new();
        project.add_dependency();
        assert!(!project.preview_trusted());
        let revision = project.target().install.revision;
        project.store().approve(&project.root, &revision).unwrap();
        assert!(project.preview_trusted());
    }

    #[test]
    fn edited_vite_config_is_not_reapproved() {
        // Vite picks `vite.config.js` before the original `vite.config.ts`.
        for file in ["vite.config.ts", "dev-mocks.ts", "vite.config.js"] {
            let project = Created::new();
            project.add_dependency();
            put(&project.root, file, "export default {};");
            let revision = project.target().install.revision;
            project.store().approve(&project.root, &revision).unwrap();
            assert!(project.target().install.trusted, "{file}");
            assert!(!project.preview_trusted(), "{file}");
        }
    }

    #[test]
    fn preview_is_not_renewed_for_a_stale_approval_or_an_external_repository() {
        let project = Created::new();
        project.add_dependency();
        let revision = project.target().install.revision;
        edit_json(&project.root, "package.json", |m| m["name"] = json!("x"));
        project.store().approve(&project.root, &revision).unwrap();
        assert!(!project.preview_trusted());

        let copy = project.parent.path().join("Cópia");
        copy_dir(&project.root, &copy);
        let revision = project.target_at(&copy).install.revision;
        project.store().approve(&copy, &revision).unwrap();
        let copy = copy.canonicalize().unwrap();
        assert!(!root_preview_trusted(&copy, project.data.path()));
    }

    #[test]
    fn ledger_never_stores_paths_or_package_names() {
        let project = Created::new();
        project.add_dependency();
        let store = project.store();
        store.approve(&project.root, &project.target().install.revision).unwrap();
        let before = project.target().install;
        store.begin(&project.root, &before, false).unwrap();
        let running = fs::read_to_string(project.data.path().join(LEDGER_FILE)).unwrap();
        store.finish(&project.root, &before, &project.target().install).unwrap();
        let finished = fs::read_to_string(project.data.path().join(LEDGER_FILE)).unwrap();
        for ledger in [running, finished] {
            for secret in ["Portal", "zod", "vite", project.parent.path().to_str().unwrap()] {
                assert!(!ledger.contains(secret), "{secret}: {ledger}");
            }
        }
    }

    #[test]
    fn corrupt_ledger_approves_nothing() {
        let project = Created::new();
        put(project.data.path(), LEDGER_FILE, "{ not json");
        let install = project.target().install;
        assert!(!install.trusted && !install.created);
        assert!(!install.args.contains(&"--ignore-scripts"));
        assert!(project.store().begin(&project.root, &install, true).is_err());
        assert!(!project.target().install.trusted);
    }

    #[test]
    fn plan_reaches_the_interface_without_internal_fields() {
        let plan = serde_json::to_value(Fixture::external().plan()).unwrap();
        let mut fields: Vec<_> = plan.as_object().unwrap().keys().cloned().collect();
        fields.sort();
        assert_eq!(
            fields,
            ["created", "displayCommand", "packages", "revision", "state", "trusted"]
        );
        assert_eq!(plan["state"], "missing");
    }

    #[test]
    fn packages_confirmed_in_figmify_keep_the_approval_of_the_install() {
        let fixture = Fixture::external();
        assert!(fixture.approve().trusted);
        let store = fixture.store();
        assert!(store.pending(fixture.root()).is_none());
        let held = store.allow(fixture.root(), None).unwrap().unwrap();
        edit_json(fixture.root(), "package.json", |manifest| manifest["dependencies"]["cn"] = json!("^0.5.2"));
        assert!(!fixture.plan().trusted);
        store.renew(fixture.root(), &held).unwrap();
        assert!(fixture.plan().trusted);
        assert!(!fixture.plan().created);

        // Nobody confirmed another registry of packages.
        edit_json(fixture.root(), "package.json", |manifest| manifest["dependencies"]["cn"] = json!("^0.5.3"));
        put(fixture.root(), ".npmrc", "registry=https://example.com");
        store.renew(fixture.root(), &held).unwrap();
        assert!(!fixture.plan().trusted);
    }

    #[test]
    fn another_program_only_installs_with_an_approval_or_the_revision_that_was_shown() {
        let fixture = Fixture::external();
        let store = fixture.store();
        let pending = store.pending(fixture.root()).unwrap();
        for confirmed in [None, Some("other")] {
            assert!(store.allow(fixture.root(), confirmed).is_err());
        }
        assert!(store.allow(fixture.root(), Some(&pending.revision)).unwrap().is_none());
        assert!(!fixture.plan().trusted, "the consent only covers that action");
        put(fixture.root(), ".npmrc", "ignore-scripts=false");
        assert!(store.allow(fixture.root(), Some(&pending.revision)).is_err());
    }
}
