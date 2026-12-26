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
use crate::workspace::sync::WorkspaceUpdate;
use crate::ManagedAppState;
use serde::Serialize;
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
const PAGE: u32 = 50;
/// What can be added to a screen. Themes, styles and fonts belong to the project, and the CLI refuses
/// a search with a type that it does not know.
const KINDS: [&str; 8] = ["ui", "component", "block", "page", "hook", "lib", "file", "item"];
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
    /// Style sheets of the items that the main one of the project does not import.
    pub unimported_styles: Vec<String>,
    /// Set when the packages need a confirmation that the project does not have yet.
    pub pending_install: Option<PendingInstall>,
    /// Covers the plan and the configuration of the project. Installing requires the same one.
    pub revision: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddOutcome {
    pub workspace: WorkspaceUpdate,
    pub created: Vec<String>,
    pub replaced: Vec<String>,
    pub kept: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryItem {
    /// Address accepted by `add`, such as `@shadcn/login-01`.
    pub id: String,
    pub kind: String,
    pub description: String,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub items: Vec<RegistryItem>,
    pub total: u64,
    /// Where the next page starts, when there is one.
    pub next: Option<u32>,
    /// Registries that did not answer. Only their names: the reason has the address.
    pub failed: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct ItemFile {
    pub path: String,
    pub content: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDetail {
    pub id: String,
    pub title: String,
    pub description: String,
    /// What the registry asks the person to do, as plain text.
    pub docs: String,
    pub files: Vec<ItemFile>,
    pub dependencies: Vec<String>,
    pub registry_dependencies: Vec<String>,
    /// Primitives in the packages or in the imports, in the names of `components.json`. Empty when
    /// the item does not say.
    pub bases: Vec<&'static str>,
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

const OFFICIAL: &str = "@shadcn";

struct Search {
    query: String,
    kind: Option<String>,
    offset: u32,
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

    /// Without a source, looks in every registry of the project.
    async fn search(&self, root: &Path, source: Option<&str>, search: &Search) -> AppResult<SearchPage> {
        if source.is_some_and(|source| !valid_source(source)) || search.query.chars().count() > 200 {
            return refuse("Escolha uma origem como @shadcn e uma busca de até 200 caracteres.");
        }
        let kinds = match search.kind.as_deref() {
            None => KINDS.join(","),
            Some(kind) if KINDS.contains(&kind) => kind.to_owned(),
            Some(_) => return refuse("Escolha um tipo de item da lista."),
        };
        let page = |source: Option<&str>| {
            let mut args = vec!["search".to_owned()];
            args.extend(source.map(str::to_owned));
            args.push(format!("--type={kinds}"));
            args.push(format!("--limit={PAGE}"));
            args.push(format!("--offset={}", search.offset));
            args.push("--json".into());
            if !search.query.trim().is_empty() {
                args.push(format!("--query={}", search.query.trim()));
            }
            async move { found_items(&self.run(root, &args, READ_LIMIT).await?, search.offset) }
        };
        let configured = registry::detect_shadcn_components_json(root).is_some_and(|c| !c.registries.is_empty());
        if source.is_some() || !configured {
            return page(Some(source.unwrap_or(OFFICIAL))).await;
        }
        // Named registries fail together. Without names the CLI reports each failure on its own, but
        // it leaves the official one out.
        let (official, others) = tokio::join!(page(Some(OFFICIAL)), page(None));
        let mut found = others?;
        match official {
            Ok(official) => {
                found.items.splice(0..0, official.items);
                found.total += official.total;
                found.next = found.next.or(official.next);
            }
            Err(_) => found.failed.insert(0, OFFICIAL.into()),
        }
        Ok(found)
    }

    /// Reads an item without adding it. Its code is only text here.
    async fn view(&self, root: &Path, id: &str) -> AppResult<ItemDetail> {
        if !valid_item(id) {
            return refuse("Escolha um item da lista.");
        }
        let out = self.run(root, &["view".to_owned(), id.to_owned()], READ_LIMIT).await?;
        item_detail(id, &out)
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
        // Left out of the revision: adding the import during a review does not ask for another one.
        plan.unimported_styles = unimported_styles(&root, &plan.files);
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

/// The CLI creates style sheets and does not import them. A later plan calls one that stayed behind
/// identical or existing, so the action alone does not tell whether something is left to do.
fn unimported_styles(root: &Path, files: &[PlannedFile]) -> Vec<String> {
    let main = registry::detect_shadcn_components_json(root)
        .and_then(|config| config.tailwind_css)
        .map(|name| project_path("", &name));
    let imported = main.as_deref().and_then(|main| {
        let css = std::fs::read_to_string(scoped_entry(root, main).ok()?).ok()?;
        Some(imports(main, &css))
    });
    files
        .iter()
        .filter(|file| file.path.ends_with(".css") && !file.path.ends_with(".module.css"))
        .filter(|file| main.as_ref() != Some(&file.path))
        .filter(|file| match &imported {
            Some(imported) => !imported.contains(&file.path),
            // Without a main style sheet to read, only a new one is surely left out.
            None => file.action == FileAction::Create,
        })
        .map(|file| file.path.clone())
        .collect()
}

/// The paths in the project that `css`, the content of `sheet`, imports.
fn imports(sheet: &str, css: &str) -> Vec<String> {
    // Comments and strings are matched too, so that neither an import in a comment counts nor a
    // glob such as `"../**/*.tsx"` starts one.
    static TOKEN: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r#"(?s)/\*.*?\*/|@import\s+(?:url\(\s*)?["']?([^"')\s;]+)|"[^"\n]*"|'[^'\n]*'"#)
            .unwrap()
    });
    let folder = sheet.rsplit_once('/').map_or("", |(folder, _)| folder);
    TOKEN
        .captures_iter(css)
        .filter_map(|found| {
            let target = found.get(1)?.as_str();
            // `@` is the usual alias of `src` in Vite projects, including the ones made here.
            Some(match target.strip_prefix("@/") {
                Some(rest) => project_path("src", rest),
                None if target.starts_with('/') => project_path("", target),
                None => project_path(folder, target),
            })
        })
        .collect()
}

/// `target` seen from `folder`, in the form of the paths that the CLI prints.
fn project_path(folder: &str, target: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in folder.split('/').chain(target.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

fn found_items(out: &str, offset: u32) -> AppResult<SearchPage> {
    let invalid = || AppError::InvalidInput("A CLI do shadcn devolveu uma busca em outro formato.".into());
    let root: serde_json::Value = serde_json::from_str(out).map_err(|_| invalid())?;
    let items = root["items"].as_array().ok_or_else(invalid)?;
    let failed = root["errors"].as_array().into_iter().flatten();
    Ok(SearchPage {
        total: root["pagination"]["total"].as_u64().ok_or_else(invalid)?,
        next: (root["pagination"]["hasMore"] == true).then_some(offset.saturating_add(PAGE)),
        failed: failed
            .filter_map(|error| error["registry"].as_str().filter(|name| registry::namespace(name)))
            .map(str::to_owned)
            .collect(),
        items: items
            .iter()
            .filter_map(|item| {
                let id = item["addCommandArgument"].as_str().filter(|id| valid_item(id))?;
                let kind = item["type"].as_str().unwrap_or_default().trim_start_matches("registry:");
                Some(RegistryItem {
                    id: id.into(),
                    kind: kind.chars().take(40).collect(),
                    description: short(&item["description"]),
                })
            })
            .collect(),
    })
}

fn short(value: &serde_json::Value) -> String {
    value.as_str().unwrap_or_default().chars().take(300).collect()
}

fn item_detail(id: &str, out: &str) -> AppResult<ItemDetail> {
    let invalid = || AppError::InvalidInput("A CLI do shadcn devolveu o item em outro formato.".into());
    let root: serde_json::Value = serde_json::from_str(out).map_err(|_| invalid())?;
    let item = root.get(0).filter(|item| item.is_object()).ok_or_else(invalid)?;
    let names = |field: &str| -> Vec<String> {
        let all = item[field].as_array().into_iter().flatten();
        all.filter_map(|name| Some(name.as_str()?.chars().take(200).collect())).collect()
    };
    let files: Vec<_> = item["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|file| {
            Some(ItemFile {
                path: file["path"].as_str()?.to_owned(),
                content: file["content"].as_str().unwrap_or_default().to_owned(),
            })
        })
        .collect();
    let dependencies = names("dependencies");
    Ok(ItemDetail {
        id: id.to_owned(),
        title: short(&item["title"]),
        description: short(&item["description"]),
        docs: item["docs"].as_str().unwrap_or_default().chars().take(4000).collect(),
        bases: bases(&dependencies, &files),
        files,
        dependencies,
        // The CLI also takes addresses here, and one of a private registry is not for the screen.
        registry_dependencies: names("registryDependencies")
            .into_iter()
            .map(|name| if valid_item(&name) { name } else { "(endereço externo)".into() })
            .collect(),
    })
}

fn bases(dependencies: &[String], files: &[ItemFile]) -> Vec<&'static str> {
    static IMPORT: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r#"(?m)(?:from|^\s*import|import\()\s*["']([^"'\s]+)["']"#).unwrap()
    });
    let imports = files.iter().flat_map(|file| IMPORT.captures_iter(&file.content));
    let packages: Vec<&str> = dependencies
        .iter()
        .map(String::as_str)
        .chain(imports.map(|found| found.get(1).expect("a package").as_str()))
        .collect();
    registry::package_bases(&packages)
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
    source: Option<String>,
    query: String,
    kind: Option<String>,
    offset: u32,
    state: State<'_, ManagedAppState>,
) -> AppResult<SearchPage> {
    let search = Search { query, kind, offset };
    Cli::system()?.search(&configured(&state)?, source.as_deref(), &search).await
}

#[tauri::command]
pub async fn view_shadcn_item(id: String, state: State<'_, ManagedAppState>) -> AppResult<ItemDetail> {
    Cli::system()?.view(&configured(&state)?, &id).await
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
) -> AppResult<WorkspaceUpdate> {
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
