//! The only place that starts the shadcn CLI. The version and every argument are fixed here, and the
//! interface only sends item names: it never sends commands, flags or paths.
//!
//! An exit code of 0 proves nothing. `add --yes` still asks before it replaces a file and, without
//! an answer, stops halfway and reports success, after installing the packages. So each action
//! answers for the person and then looks for the files that it should have left.

use super::own_registry::{self, OwnRegistry};
use super::{npx, registry};
use crate::acp::files::scoped_entry;
use crate::dev_server::runner::{candidate_bin_dirs, strip_ansi};
use crate::dev_server::{chooses_packages, InstallStore, PendingInstall};
use crate::error::{AppError, AppResult};
use crate::workspace::WorkspaceSnapshot;
use crate::ManagedAppState;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::Duration;
use tauri::State;

/// Also used by the MCP server and by the app of the created projects.
pub const PACKAGE: &str = "shadcn@4.24.1";

const READ_LIMIT: Duration = Duration::from_secs(60);
const CHANGE_LIMIT: Duration = Duration::from_secs(5 * 60);
const MAX_ITEMS: usize = 20;
const CHANGED: &str = "O projeto ou o registry mudou depois da revisão. Revise os itens novamente.";

pub(super) fn refuse<T>(message: impl Into<String>) -> AppResult<T> {
    Err(AppError::InvalidInput(message.into()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FileAction {
    Create,
    Overwrite,
    /// The project already has the same content.
    Skip,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlannedFile {
    pub path: String,
    pub action: FileAction,
}

/// What `add` would do, read from the CLI's own dry run.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddPlan {
    pub command: String,
    pub files: Vec<PlannedFile>,
    pub dependencies: Vec<String>,
    /// CSS variables, environment variables and fonts, in the words of the CLI.
    pub other: Vec<String>,
    /// Set when the packages need a confirmation that the project does not have yet.
    pub pending_install: Option<PendingInstall>,
    /// Covers the plan and the configuration of the project. Installing requires the same one.
    pub revision: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddOutcome {
    pub workspace: WorkspaceSnapshot,
    pub created: Vec<String>,
    pub replaced: Vec<String>,
    pub kept: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryItem {
    /// Address accepted by `add`, such as `@shadcn/login-01`.
    pub id: String,
    pub kind: String,
    pub description: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShadcnProject {
    pub package: &'static str,
    pub init_command: String,
    pub build_command: String,
    /// Why `init` cannot run here, when it cannot.
    pub init_blocked: Option<String>,
    pub pending_install: Option<PendingInstall>,
    pub registry: Option<OwnRegistry>,
}

/// `button`, `@origin/button` or `owner/repository/button`. The CLI would also take addresses and
/// local files, which the person could not recognize in a list.
fn valid_item(item: &str) -> bool {
    static ITEM: LazyLock<regex::Regex> = LazyLock::new(|| {
        let name = r"[A-Za-z0-9][A-Za-z0-9._-]*";
        regex::Regex::new(&format!(r"^(?:@{name}/{name}|{name}/{name}/{name}|{name})$")).unwrap()
    });
    item.len() <= 200 && !item.contains("..") && !item.ends_with(".json") && ITEM.is_match(item)
}

fn valid_source(source: &str) -> bool {
    registry::namespace(source) || valid_item(&format!("{source}/item")) && source.contains('/')
}

fn add_args(items: &[String], overwrite: bool) -> Vec<String> {
    let mut args = vec!["add".to_owned()];
    args.extend(items.iter().cloned());
    args.push("--yes".into());
    if overwrite {
        args.push("--overwrite".into());
    }
    args
}

fn init_args(primitives: &str) -> Vec<String> {
    let base = match primitives {
        "base-ui" => "base",
        "react-aria" => "aria",
        _ => "radix",
    };
    // Without a base the CLI installs Base UI, whatever the profile says.
    ["init", "--yes", "--base", base, "--preset", "nova", "--no-monorepo"].map(Into::into).into()
}

fn build_args() -> Vec<String> {
    ["build", "--output", "./public/r"].map(Into::into).into()
}

fn command(args: &[String]) -> String {
    format!("npx {PACKAGE} {}", args.join(" "))
}

struct Cli {
    dirs: Vec<PathBuf>,
    installs: InstallStore,
}

impl Cli {
    fn system() -> AppResult<Self> {
        Ok(Self { dirs: candidate_bin_dirs(), installs: InstallStore::local()? })
    }

    async fn run(&self, root: &Path, args: &[String], limit: Duration) -> AppResult<String> {
        let root = root.canonicalize()?;
        let folder = npx::neutral_folder()?;
        let mut all: Vec<OsString> = args.iter().map(Into::into).collect();
        all.extend(["--cwd".into(), root.clone().into()]);
        npx::run(&self.dirs, npx::Run {
            label: "A CLI do shadcn",
            package: PACKAGE,
            args: all,
            root: &root,
            folder: folder.path(),
            answer_no: args.first().is_some_and(|action| action == "add"),
            limit,
        })
        .await
    }

    async fn search(&self, root: &Path, source: &str, query: &str) -> AppResult<Vec<RegistryItem>> {
        if !valid_source(source) || query.chars().count() > 200 {
            return refuse("Escolha uma origem como @shadcn e uma busca de até 200 caracteres.");
        }
        let mut args = vec!["search".to_owned(), source.to_owned(), "--limit=30".into(), "--json".into()];
        if !query.trim().is_empty() {
            args.push(format!("--query={}", query.trim()));
        }
        let out = self.run(root, &args, READ_LIMIT).await?;
        found_items(&out)
    }

    async fn plan(&self, root: &Path, items: &[String]) -> AppResult<AddPlan> {
        if items.is_empty() || items.len() > MAX_ITEMS || !items.iter().all(|item| valid_item(item)) {
            return refuse("Informe itens como button, @equipe/button ou dono/repositorio/button.");
        }
        let mut args = add_args(items, false);
        args.push("--dry-run".into());
        let out = self.run(root, &args, READ_LIMIT).await?;
        let mut plan = parse_plan(&out)?;
        for file in &plan.files {
            // The CLI follows links and would write to `.git` or `.claude` if an item asked for it.
            if scoped_entry(root, &file.path).is_err() {
                return refuse(format!("O item grava em um caminho protegido ou fora do projeto: {}", file.path));
            }
        }
        plan.command = command(&add_args(items, false));
        let mut hash = Sha256::new();
        hash.update(serde_json::to_vec(&(items, &plan.files, &plan.dependencies, &plan.other))?);
        for name in ["components.json", "package.json"] {
            let content = scoped_entry(root, name).ok().and_then(|path| std::fs::read(path).ok());
            hash.update(serde_json::to_vec(&content.map(|bytes| Sha256::digest(bytes).to_vec()))?);
        }
        if !plan.dependencies.is_empty() {
            plan.pending_install = self.installs.pending(root);
        }
        plan.revision = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
        Ok(plan)
    }

    /// The caller keeps the agent and the installs away from the project meanwhile. The CLI runs the
    /// package manager in the project, so `confirmed` follows the rule of any other install.
    async fn add(
        &self,
        root: &Path,
        items: &[String],
        overwrite: bool,
        revision: &str,
        confirmed: Option<&str>,
    ) -> AppResult<AddPlan> {
        let plan = self.plan(root, items).await?;
        if plan.revision != revision {
            return refuse(CHANGED);
        }
        let held = if plan.dependencies.is_empty() { None } else { self.installs.allow(root, confirmed)? };
        self.run(root, &add_args(items, overwrite), CHANGE_LIMIT).await?;
        let missing: Vec<&str> = plan
            .files
            .iter()
            .map(|file| file.path.as_str())
            .filter(|path| !root.join(path).is_file())
            .chain(missing_packages(root, &plan.dependencies))
            .collect();
        if !missing.is_empty() {
            return refuse(format!(
                "A CLI terminou sem concluir a instalação. Faltam: {}. Confira as mudanças no projeto antes de tentar novamente.",
                missing.join(", ")
            ));
        }
        // An item that brings its own manifest or lock chose packages that nobody reviewed.
        if let Some(held) = held.filter(|_| !plan.files.iter().any(|file| chooses_packages(&file.path))) {
            // On failure the next run asks for its own confirmation, as usual.
            let _ = self.installs.renew(root, &held);
        }
        Ok(plan)
    }

    async fn init(&self, root: &Path, primitives: &str, confirmed: Option<&str>) -> AppResult<()> {
        if let Some(blocked) = init_blocked(root) {
            return refuse(blocked);
        }
        let held = self.installs.allow(root, confirmed)?;
        self.run(root, &init_args(primitives), CHANGE_LIMIT).await?;
        if registry::read_config(root).is_none() {
            return refuse("A CLI terminou sem criar o components.json. Confira as mudanças no projeto.");
        }
        if let Some(held) = held {
            let _ = self.installs.renew(root, &held);
        }
        Ok(())
    }

    async fn build(&self, root: &Path) -> AppResult<OwnRegistry> {
        if own_registry::inspect(root).is_none() {
            return refuse("Crie um registry.json na raiz do projeto.");
        }
        if scoped_entry(root, own_registry::INDEX).is_err() {
            return refuse("A pasta public/r não pode ser um link.");
        }
        self.run(root, &build_args(), READ_LIMIT).await?;
        own_registry::inspect(root)
            .filter(|found| found.built)
            .ok_or_else(|| AppError::InvalidInput("A CLI terminou sem gerar public/r/registry.json.".into()))
    }
}

/// Outside of a project `init` offers to create one, in a menu that nobody would see.
fn init_blocked(root: &Path) -> Option<String> {
    let exists = |name: &str| scoped_entry(root, name).is_ok_and(|path| path.is_file());
    if root.join("components.json").exists() {
        Some("O projeto já tem um components.json.".into())
    } else if !exists("package.json") {
        Some("O projeto não tem um package.json na raiz.".into())
    } else {
        None
    }
}

fn missing_packages<'a>(root: &Path, planned: &'a [String]) -> impl Iterator<Item = &'a str> {
    let manifest = scoped_entry(root, "package.json")
        .ok()
        .and_then(|path| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .unwrap_or_default();
    planned.iter().map(String::as_str).filter(move |spec| {
        // A scoped name starts with the same sign that separates the version.
        let version = spec.char_indices().skip(1).find(|(_, c)| *c == '@').map(|(index, _)| index);
        let name = &spec[..version.unwrap_or(spec.len())];
        !["dependencies", "devDependencies", "peerDependencies"]
            .iter()
            .any(|field| manifest[field].get(name).is_some())
    })
}

fn found_items(out: &str) -> AppResult<Vec<RegistryItem>> {
    let invalid = || AppError::InvalidInput("A CLI do shadcn devolveu uma busca em outro formato.".into());
    let root: serde_json::Value = serde_json::from_str(out).map_err(|_| invalid())?;
    let items = root["items"].as_array().ok_or_else(invalid)?;
    Ok(items
        .iter()
        .filter_map(|item| {
            let id = item["addCommandArgument"].as_str().filter(|id| valid_item(id))?;
            let kind = item["type"].as_str().unwrap_or_default().trim_start_matches("registry:");
            // Catalog and theme entries are not something to add to a screen.
            if matches!(kind, "style" | "base" | "theme" | "font") {
                return None;
            }
            let description = item["description"].as_str().unwrap_or_default();
            Some(RegistryItem {
                id: id.into(),
                kind: kind.chars().take(40).collect(),
                description: description.chars().take(300).collect(),
            })
        })
        .collect())
}

fn parse_plan(out: &str) -> AppResult<AddPlan> {
    let mut plan = AddPlan::default();
    let mut section = String::new();
    let mut complete = false;
    for raw in out.lines() {
        let raw = strip_ansi(raw);
        let line = raw.trim();
        if let Some(title) = line.strip_prefix('├') {
            section = title.trim().to_owned();
            continue;
        }
        complete |= line.starts_with('└');
        let Some(entry) = line.strip_prefix('│').map(str::trim).filter(|entry| !entry.is_empty()) else {
            continue;
        };
        // The last section is followed by a summary, separated by an empty line.
        let marked = entry.strip_prefix(['+', '~', '=']).map(str::trim);
        if section.starts_with("Files") {
            let Some((path, action)) = marked.and_then(|entry| entry.rsplit_once("  ")) else {
                continue;
            };
            let action = match action.trim() {
                "create" => FileAction::Create,
                "overwrite" => FileAction::Overwrite,
                action if action.starts_with("skip") => FileAction::Skip,
                _ => return refuse("A CLI do shadcn devolveu uma simulação em outro formato."),
            };
            plan.files.push(PlannedFile { path: path.trim().to_owned(), action });
        } else if section.starts_with("Dependencies") || section.starts_with("Dev Dependencies") {
            plan.dependencies.extend(marked.map(str::to_owned));
        } else if !section.is_empty() {
            plan.other.extend(marked.map(str::to_owned));
        }
    }
    // The header announces how many files there are, so a line that was not understood is noticed.
    static ANNOUNCED: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"├\s*Files \((\d+)\)").unwrap());
    let text = strip_lines(out);
    let announced = ANNOUNCED.captures(&text).map_or(0, |found| found[1].parse().unwrap_or(usize::MAX));
    if !complete || announced != plan.files.len() {
        return refuse("A CLI do shadcn devolveu uma simulação em outro formato.");
    }
    Ok(plan)
}

fn strip_lines(out: &str) -> String {
    out.lines().map(strip_ansi).collect::<Vec<_>>().join("\n")
}

/// The project of a profile that uses shadcn registries, and the primitives of that profile.
fn project(state: &ManagedAppState) -> AppResult<(PathBuf, String)> {
    let ws = state.workspace.lock();
    let repo = ws
        .target_repo_path
        .clone()
        .ok_or_else(|| AppError::InvalidInput("Selecione um repositório.".into()))?;
    if !super::shadcn::uses_registry(&ws) {
        return refuse("Ative um Design System baseado em shadcn/ui.");
    }
    Ok((repo, ws.active_ds().primitives.clone()))
}

fn configured(state: &ManagedAppState) -> AppResult<PathBuf> {
    let (repo, _) = project(state)?;
    if registry::detect_shadcn_components_json(&repo).is_none() {
        return refuse("Inicialize o shadcn/ui no projeto antes de usar os registries.");
    }
    Ok(repo)
}

/// Whoever changes files and packages holds both: neither the agent nor an install may run.
pub(super) async fn exclusive(state: &ManagedAppState) -> AppResult<(tokio::sync::MutexGuard<'_, ()>, tokio::sync::MutexGuard<'_, ()>)> {
    let turn = state.reserve_turn()?;
    let node_modules = state
        .node_modules
        .try_lock()
        .map_err(|_| AppError::InvalidInput("Aguarde a instalação das dependências.".into()))?;
    Ok((turn, node_modules))
}

#[tauri::command]
pub async fn inspect_shadcn_project(state: State<'_, ManagedAppState>) -> AppResult<ShadcnProject> {
    let (repo, primitives) = project(&state)?;
    let installs = InstallStore::local()?;
    tokio::task::spawn_blocking(move || ShadcnProject {
        package: PACKAGE,
        init_command: command(&init_args(&primitives)),
        build_command: command(&build_args()),
        init_blocked: init_blocked(&repo),
        pending_install: installs.pending(&repo),
        registry: own_registry::inspect(&repo),
    })
    .await
    .map_err(|_| AppError::InvalidInput("Erro ao ler o projeto.".into()))
}

#[tauri::command]
pub async fn search_shadcn_items(
    source: String,
    query: String,
    state: State<'_, ManagedAppState>,
) -> AppResult<Vec<RegistryItem>> {
    Cli::system()?.search(&configured(&state)?, source.trim(), &query).await
}

#[tauri::command]
pub async fn plan_shadcn_add(
    items: Vec<String>,
    state: State<'_, ManagedAppState>,
) -> AppResult<AddPlan> {
    Cli::system()?.plan(&configured(&state)?, &items).await
}

#[tauri::command]
pub async fn add_shadcn_items(
    items: Vec<String>,
    overwrite: bool,
    revision: String,
    confirmed_install: Option<String>,
    state: State<'_, ManagedAppState>,
) -> AppResult<AddOutcome> {
    let _exclusive = exclusive(&state).await?;
    let repo = configured(&state)?;
    let plan = Cli::system()?
        .add(&repo, &items, overwrite, &revision, confirmed_install.as_deref())
        .await?;
    let with = |action: FileAction| {
        let files = plan.files.iter().filter(|file| file.action == action);
        files.map(|file| file.path.clone()).collect::<Vec<_>>()
    };
    let existing = with(FileAction::Overwrite);
    let (replaced, kept) = if overwrite { (existing, Vec::new()) } else { (Vec::new(), existing) };
    Ok(AddOutcome {
        workspace: super::shadcn::rescan(&state, repo).await?,
        created: with(FileAction::Create),
        replaced,
        kept,
    })
}

#[tauri::command]
pub async fn init_shadcn_project(
    confirmed_install: Option<String>,
    state: State<'_, ManagedAppState>,
) -> AppResult<WorkspaceSnapshot> {
    let _exclusive = exclusive(&state).await?;
    let (repo, primitives) = project(&state)?;
    Cli::system()?.init(&repo, &primitives, confirmed_install.as_deref()).await?;
    super::shadcn::rescan(&state, repo).await
}

#[tauri::command]
pub async fn build_shadcn_registry(state: State<'_, ManagedAppState>) -> AppResult<OwnRegistry> {
    let _exclusive = exclusive(&state).await?;
    let (repo, _) = project(&state)?;
    Cli::system()?.build(&repo).await
}

#[cfg(test)]
mod tests;
