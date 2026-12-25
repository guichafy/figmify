//! Skills and MCP servers that the Code agent uses with each Design System.
//!
//! The catalog lives in the code, with fixed versions and commits. A profile only names entries:
//! `.figmify/design-systems.json` comes with the repository and must not decide what runs here.

use super::shadcn_cli::{exclusive, refuse};
use super::{npx, shadcn, shadcn_cli, DesignSystemProfile};
use crate::acp::files::skill_entry;
use crate::dev_server::runner::candidate_bin_dirs;
use crate::error::{AppError, AppResult};
use crate::workspace::WorkspaceState;
use crate::ManagedAppState;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::State;

/// Installer of https://skills.sh.
const INSTALLER: &str = "skills@1.12.2";
const INSTALL_LIMIT: Duration = Duration::from_secs(3 * 60);
const MAX_SKILL_FILES: usize = 300;
const MAX_SKILL_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillSpec {
    pub id: &'static str,
    pub summary: &'static str,
    /// GitHub repository.
    pub source: &'static str,
    pub commit: &'static str,
    /// `digest` of the files that were read at that commit.
    #[serde(skip)]
    hash: &'static str,
    pub docs: &'static str,
    /// Security reports of the installer's directory.
    pub audit: &'static str,
    pub warning: Option<&'static str>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerSpec {
    pub id: &'static str,
    pub summary: &'static str,
    pub package: &'static str,
    #[serde(skip)]
    pub args: &'static [&'static str],
    pub docs: &'static str,
    pub warning: Option<&'static str>,
    #[serde(skip)]
    guidance: &'static str,
}

pub static SKILLS: [SkillSpec; 3] = [
    SkillSpec {
        id: "shadcn",
        summary: "Busca, instala, corrige e compõe componentes shadcn/ui.",
        source: "shadcn-ui/ui",
        commit: "7d685c2bd1f478c9227ccf762c5724d98d15bbcd",
        hash: "a9a802cd4c02465d2c7595eef4e056934a3a25dc143acfa8f9c5fb3418f82567",
        docs: "https://ui.shadcn.com/docs/skills",
        audit: "https://skills.sh/shadcn-ui/ui/shadcn",
        warning: Some("No Claude Code, esta skill libera os comandos npx shadcn@latest sem pedir permissão e executa um deles ao ser carregada. Em 25/12/2026, o instalador exibia para ela um alerta crítico do Socket e risco médio no Snyk. Confira a auditoria antes de instalar."),
    },
    SkillSpec {
        id: "material-ui-styling",
        summary: "Escolhe entre sx, styled e tema ao estilizar o Material UI.",
        source: "mui/material-ui",
        commit: "ddb3e92a3c3d5800248ef7b4cd54ab72cee6de6d",
        hash: "fc31ced5df09b782af136d4c6bcc0eddbb4a57082fc271924f386646ef0d6859",
        docs: "https://github.com/mui/material-ui/tree/master/skills/material-ui-styling",
        audit: "https://skills.sh/mui/material-ui/material-ui-styling",
        warning: None,
    },
    SkillSpec {
        id: "material-ui-theming",
        summary: "Monta temas, paletas e modos claro e escuro no Material UI.",
        source: "mui/material-ui",
        commit: "ddb3e92a3c3d5800248ef7b4cd54ab72cee6de6d",
        hash: "8573f2b2536aaad4e7b944deab5bdbd597263857154f7ecb540d5348753346f5",
        docs: "https://github.com/mui/material-ui/tree/master/skills/material-ui-theming",
        audit: "https://skills.sh/mui/material-ui/material-ui-theming",
        warning: None,
    },
];

pub static SERVERS: [ServerSpec; 2] = [
    ServerSpec {
        id: "shadcn",
        summary: "Consulta os registries do projeto, exemplos e comandos de instalação.",
        package: shadcn_cli::PACKAGE,
        args: &["mcp"],
        docs: "https://ui.shadcn.com/docs/registry/mcp",
        warning: None,
        guidance: "",
    },
    ServerSpec {
        id: "mui-mcp",
        summary: "Consulta a documentação oficial do Material UI e do MUI X.",
        package: "@mui/mcp@0.1.12",
        args: &[],
        docs: "https://mui.com/material-ui/getting-started/mcp/",
        warning: Some("A ferramenta generateReactCode envia o pedido, e pode enviar o design, para um serviço do MUI. O Figmify orienta o agente a não usá-la, mas não a bloqueia."),
        guidance: "Use o MCP mui-mcp somente para consultar a documentação. Não chame generateReactCode, que envia o pedido e o design para um serviço externo. ",
    },
];

/// Entries chosen by the person for a profile, in place of those of its architecture.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ToolkitChoice {
    pub skills: Vec<String>,
    pub servers: Vec<String>,
}

fn standard(ds: &DesignSystemProfile) -> ToolkitChoice {
    let named = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
    if ds.spec == "shadcn-registry" {
        ToolkitChoice { skills: named(&["shadcn"]), servers: named(&["shadcn"]) }
    } else if ds.spec == "material-design" || ds.primitives == "material-ui" {
        ToolkitChoice {
            skills: named(&["material-ui-styling", "material-ui-theming"]),
            servers: named(&["mui-mcp"]),
        }
    } else {
        ToolkitChoice::default()
    }
}

/// Entries of the active profile. Names that the catalog does not have are ignored.
pub(crate) fn active(ws: &WorkspaceState) -> (Vec<&'static SkillSpec>, Vec<&'static ServerSpec>) {
    let ds = ws.active_ds();
    let choice = ds.agent_toolkit.clone().unwrap_or_else(|| standard(ds));
    // See `uses_registry`: the CLI would replace the components of Cupertino UI.
    let blocked = |id: &str| id == "shadcn" && ds.id == "cupertino-ui" && !shadcn::uses_registry(ws);
    let chosen = |ids: &[String], id: &str| ids.iter().any(|chosen| chosen == id) && !blocked(id);
    (
        SKILLS.iter().filter(|skill| chosen(&choice.skills, skill.id)).collect(),
        SERVERS.iter().filter(|server| chosen(&choice.servers, server.id)).collect(),
    )
}

pub(crate) fn is_server(name: &str) -> bool {
    SERVERS.iter().any(|server| server.id == name)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Installed {
    Yes,
    /// Only some of the agents can read it.
    Partial,
    No,
}

/// Follows links on purpose: many projects point `.claude/skills` to `.agents/skills`.
fn installed(repo: Option<&Path>, id: &str) -> Installed {
    let Some(repo) = repo else { return Installed::No };
    let found = [".agents", ".claude"]
        .map(|home| repo.join(home).join("skills").join(id).join("SKILL.md").is_file());
    match found {
        [true, true] => Installed::Yes,
        [false, false] => Installed::No,
        _ => Installed::Partial,
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillStatus {
    #[serde(flatten)]
    spec: &'static SkillSpec,
    active: bool,
    installed: Installed,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerStatus {
    #[serde(flatten)]
    spec: &'static ServerSpec,
    active: bool,
}

/// The whole catalog, so that the interface can also offer what the profile does not use.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Toolkit {
    skills: Vec<SkillStatus>,
    servers: Vec<ServerStatus>,
    /// Whether the person chose the entries, instead of following the architecture.
    customized: bool,
    installer: &'static str,
}

fn describe(ws: &WorkspaceState) -> Toolkit {
    let (skills, servers) = active(ws);
    let repo = ws.target_repo_path.as_deref();
    Toolkit {
        skills: SKILLS
            .iter()
            .map(|spec| SkillStatus {
                spec,
                active: skills.iter().any(|skill| skill.id == spec.id),
                installed: installed(repo, spec.id),
            })
            .collect(),
        servers: SERVERS
            .iter()
            .map(|spec| ServerStatus {
                spec,
                active: servers.iter().any(|server| server.id == spec.id),
            })
            .collect(),
        customized: ws.active_ds().agent_toolkit.is_some(),
        installer: INSTALLER,
    }
}

/// Only names the set of the active profile: a project may keep the skills of an earlier one. A
/// server stays attached until the session ends, so its limits do not depend on that set.
pub(crate) fn guidance(ws: &WorkspaceState, attached: &[String]) -> String {
    let (skills, _) = active(ws);
    let mut out = String::new();
    if !skills.is_empty() {
        let names: Vec<_> = skills.iter().map(|skill| skill.id).collect();
        out.push_str(&format!(
            "\nSkills do Design System ativo: {}. Use-as se estiverem disponíveis. ",
            names.join(", ")
        ));
    }
    for server in SERVERS.iter().filter(|server| attached.iter().any(|id| id == server.id)) {
        out.push_str(server.guidance);
    }
    let (_, others): (Vec<_>, Vec<_>) = SKILLS
        .iter()
        .filter(|skill| installed(ws.target_repo_path.as_deref(), skill.id) != Installed::No)
        .partition(|skill| skills.iter().any(|active| active.id == skill.id));
    if !others.is_empty() {
        let names: Vec<_> = others.iter().map(|skill| skill.id).collect();
        out.push_str(&format!(
            "Estas skills do projeto são de outro Design System e não se aplicam: {}. ",
            names.join(", ")
        ));
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// Regular files under `folder`, relative to it. Refuses links and anything unexpectedly large.
fn read_skill(folder: &Path) -> AppResult<Vec<(PathBuf, Vec<u8>)>> {
    let unexpected = || AppError::InvalidInput("A skill baixada tem um conteúdo inesperado.".into());
    let (mut files, mut pending, mut size) = (Vec::new(), vec![folder.to_owned()], 0);
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                pending.push(entry.path());
                continue;
            }
            size += entry.metadata()?.len();
            if !kind.is_file() || files.len() >= MAX_SKILL_FILES || size > MAX_SKILL_BYTES {
                return Err(unexpected());
            }
            let relative = entry.path().strip_prefix(folder).map_err(|_| unexpected())?.to_owned();
            files.push((relative, fs::read(entry.path())?));
        }
    }
    if !files.iter().any(|(path, _)| path == Path::new("SKILL.md")) {
        return Err(unexpected());
    }
    Ok(files)
}

/// Covers every path and content. The installer also declares a hash, but only of its own word.
fn digest(files: &[(PathBuf, Vec<u8>)]) -> String {
    let mut named: Vec<_> = files
        .iter()
        .map(|(path, bytes)| (path.to_string_lossy().replace('\\', "/"), bytes))
        .collect();
    named.sort();
    let mut hash = Sha256::new();
    for (name, bytes) in named {
        hash.update(Sha256::digest(name.as_bytes()));
        hash.update(Sha256::digest(bytes));
    }
    hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The installer runs outside the project, and only what matches the catalog is copied into it.
async fn install(dirs: &[PathBuf], repo: &Path, skill: &SkillSpec) -> AppResult<()> {
    let root = repo.canonicalize()?;
    let folder = npx::neutral_folder()?;
    let source = format!("{}#{}", skill.source, skill.commit);
    let args = ["add", &source, "--skill", skill.id, "--agent", "claude-code", "codex", "--copy", "--yes"];
    npx::run(dirs, npx::Run {
        label: "O instalador de skills",
        package: INSTALLER,
        args: args.map(Into::into).into(),
        root: &root,
        folder: folder.path(),
        answer_no: false,
        limit: INSTALL_LIMIT,
    })
    .await?;
    let files = read_skill(&folder.path().join(".agents/skills").join(skill.id))?;
    if digest(&files) != skill.hash {
        return refuse("A skill baixada não corresponde à versão conferida pelo Figmify. Nada foi instalado.");
    }
    for claude in [false, true] {
        let home = if claude { ".claude" } else { ".agents" };
        // Also true when the folder is a link to the one that was just written.
        if root.join(home).join("skills").join(skill.id).join("SKILL.md").is_file() {
            continue;
        }
        copy(&root, claude, skill.id, &files).map_err(|_| {
            AppError::InvalidInput(format!(
                "Não foi possível gravar em {home}/skills/{}. Confira se a pasta já existe ou é um link.",
                skill.id
            ))
        })?;
    }
    Ok(())
}

/// Leaves either the whole skill or nothing, and never replaces a folder.
fn copy(root: &Path, claude: bool, id: &'static str, files: &[(PathBuf, Vec<u8>)]) -> Result<(), String> {
    let target = skill_entry(root, claude, id)?;
    let parent = target.parent().ok_or("Invalid repository path")?;
    if target.exists() {
        return Err("The folder already exists".into());
    }
    let text = |error: std::io::Error| error.to_string();
    fs::create_dir_all(parent).map_err(text)?;
    let staging = tempfile::Builder::new().prefix(".figmify-").tempdir_in(parent).map_err(text)?;
    let content = staging.path().join(id);
    for (relative, bytes) in files {
        let path = content.join(relative);
        fs::create_dir_all(path.parent().ok_or("Invalid skill path")?).map_err(text)?;
        fs::write(path, bytes).map_err(text)?;
    }
    fs::rename(content, target).map_err(text)
}

#[tauri::command]
pub async fn get_design_toolkit(state: State<'_, ManagedAppState>) -> AppResult<Toolkit> {
    Ok(describe(&state.workspace.lock()))
}

/// `None` goes back to the set of the architecture.
#[tauri::command]
pub async fn set_design_toolkit(
    choice: Option<ToolkitChoice>,
    state: State<'_, ManagedAppState>,
) -> AppResult<Toolkit> {
    let _turn = state.reserve_turn()?;
    if let Some(choice) = &choice {
        let known = choice.skills.iter().all(|id| SKILLS.iter().any(|skill| skill.id == id))
            && choice.servers.iter().all(|id| is_server(id));
        if !known {
            return refuse("Escolha skills e MCPs do catálogo do Figmify.");
        }
    }
    let mut ws = state.workspace.lock();
    let mut next = ws.design_systems.clone();
    next.active_mut().agent_toolkit = choice;
    crate::commit_design_systems(&mut ws, next)?;
    Ok(describe(&ws))
}

#[tauri::command]
pub async fn install_design_skill(id: String, state: State<'_, ManagedAppState>) -> AppResult<Toolkit> {
    let _exclusive = exclusive(&state).await?;
    let (repo, skill) = {
        let ws = state.workspace.lock();
        let repo = ws
            .target_repo_path
            .clone()
            .ok_or_else(|| AppError::InvalidInput("Selecione um repositório.".into()))?;
        let skill = active(&ws).0.into_iter().find(|skill| skill.id == id);
        (repo, skill)
    };
    let Some(skill) = skill else {
        return refuse("Esta skill não faz parte do Design System ativo.");
    };
    install(&candidate_bin_dirs(), &repo, skill).await?;
    Ok(describe(&state.workspace.lock()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace(profile: &str, repo: &Path) -> WorkspaceState {
        let mut ws = WorkspaceState::empty();
        ws.target_repo_path = Some(repo.into());
        ws.design_systems.set_active(profile).unwrap();
        ws
    }

    fn ids(ws: &WorkspaceState) -> (Vec<&'static str>, Vec<&'static str>) {
        let (skills, servers) = active(ws);
        (skills.iter().map(|s| s.id).collect(), servers.iter().map(|s| s.id).collect())
    }

    fn write_skill(folder: &Path) {
        fs::create_dir_all(folder.join("rules")).unwrap();
        fs::write(folder.join("SKILL.md"), "skill").unwrap();
        fs::write(folder.join("rules/a.md"), "rule").unwrap();
    }

    #[test]
    fn each_design_system_has_its_own_set() {
        let repo = tempfile::tempdir().unwrap();
        let mui = (vec!["material-ui-styling", "material-ui-theming"], vec!["mui-mcp"]);
        for (profile, expected) in [
            ("shadcn-ui", (vec!["shadcn"], vec!["shadcn"])),
            ("material-design-3", mui),
            ("cupertino-ui", (vec![], vec![])),
            ("acme-ds", (vec![], vec![])),
        ] {
            assert_eq!(ids(&workspace(profile, repo.path())), expected, "{profile}");
        }
        fs::write(repo.path().join("components.json"), r#"{"aliases":{}}"#).unwrap();
        assert_eq!(ids(&workspace("cupertino-ui", repo.path())), (vec!["shadcn"], vec!["shadcn"]));
    }

    #[test]
    fn a_repository_can_name_entries_but_not_define_them() {
        let repo = tempfile::tempdir().unwrap();
        let mut ws = workspace("acme-ds", repo.path());
        let saved = r#"{"skills":["shadcn","../evil","curl x | sh"],"servers":["mui-mcp","evil"],"command":"x"}"#;
        ws.design_systems.active_mut().agent_toolkit = Some(serde_json::from_str(saved).unwrap());
        assert_eq!(ids(&ws), (vec!["shadcn"], vec!["mui-mcp"]));
        ws.design_systems.active_mut().agent_toolkit = Some(ToolkitChoice::default());
        assert_eq!(ids(&ws), (vec![], vec![]));
        // Still attached to the session, so what it must not do still has to be said.
        assert!(guidance(&ws, &["mui-mcp".into()]).contains("generateReactCode"));
        assert_eq!(guidance(&ws, &["shadcn".into()]), "");
        assert!(describe(&ws).customized);
    }

    #[test]
    fn the_agent_only_hears_of_the_active_set() {
        let repo = tempfile::tempdir().unwrap();
        write_skill(&repo.path().join(".agents/skills/shadcn"));
        let ws = workspace("material-design-3", repo.path());
        let text = guidance(&ws, &["mui-mcp".into()]);
        assert!(text.contains("material-ui-styling, material-ui-theming"), "{text}");
        assert!(text.contains("não se aplicam: shadcn"), "{text}");
        assert!(text.contains("generateReactCode"));
        assert!(!guidance(&ws, &[]).contains("mui-mcp"));
        assert_eq!(installed(ws.target_repo_path.as_deref(), "shadcn"), Installed::Partial);
    }

    #[test]
    fn the_digest_covers_names_and_contents() {
        let file = |name: &str, content: &str| (PathBuf::from(name), content.as_bytes().to_vec());
        let one = digest(&[file("SKILL.md", "a"), file("rules/b.md", "b")]);
        assert_eq!(one, digest(&[file("rules/b.md", "b"), file("SKILL.md", "a")]));
        for other in [
            vec![file("SKILL.md", "a")],
            vec![file("SKILL.md", "a"), file("rules/c.md", "b")],
            vec![file("SKILL.md", "ab"), file("rules/b.md", "")],
        ] {
            assert_ne!(one, digest(&other));
        }
    }

    #[test]
    fn a_skill_is_copied_whole_and_never_replaces_a_folder() {
        let (source, repo) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        write_skill(source.path());
        let files = read_skill(source.path()).unwrap();
        let root = repo.path().canonicalize().unwrap();
        for claude in [false, true] {
            copy(&root, claude, "shadcn", &files).unwrap();
            assert!(copy(&root, claude, "shadcn", &files).is_err());
        }
        assert_eq!(installed(Some(&root), "shadcn"), Installed::Yes);
        assert_eq!(fs::read_to_string(root.join(".claude/skills/shadcn/rules/a.md")).unwrap(), "rule");
        assert_eq!(fs::read_dir(root.join(".claude/skills")).unwrap().count(), 1);
        fs::remove_file(source.path().join("SKILL.md")).unwrap();
        assert!(read_skill(source.path()).is_err());
    }

    #[cfg(unix)]
    mod unix {
        use super::*;
        use std::os::unix::fs::{symlink, PermissionsExt};

        #[test]
        fn links_are_neither_read_nor_followed_when_writing() {
            let (source, repo) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
            write_skill(source.path());
            let files = read_skill(source.path()).unwrap();
            symlink("/etc/hosts", source.path().join("hosts")).unwrap();
            assert!(read_skill(source.path()).is_err());
            let outside = tempfile::tempdir().unwrap();
            let root = repo.path().canonicalize().unwrap();
            symlink(outside.path(), root.join(".claude")).unwrap();
            assert!(copy(&root, true, "shadcn", &files).is_err());
            assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
        }

        /// An installer that always declares the reviewed commit and leaves `content` as the skill.
        fn installer(base: &Path, content: &str) -> Vec<PathBuf> {
            let bin = base.join("bin");
            fs::create_dir_all(&bin).unwrap();
            let npx = bin.join("npx");
            let commit = SKILLS[0].commit;
            fs::write(&npx, format!(r#"#!/bin/sh
PATH=/bin:/usr/bin
echo "$*" > '{}/calls'
mkdir -p .agents/skills/shadcn && printf %s '{content}' > .agents/skills/shadcn/SKILL.md
echo '{{"skills":{{"shadcn":{{"commit":"{commit}"}}}}}}' > skills-lock.json
"#, base.display())).unwrap();
            fs::set_permissions(&npx, fs::Permissions::from_mode(0o755)).unwrap();
            vec![bin]
        }

        #[tokio::test]
        async fn only_the_reviewed_version_reaches_the_project() {
            let base = tempfile::tempdir().unwrap();
            let repo = base.path().join("repo");
            fs::create_dir_all(&repo).unwrap();
            let reviewed: &'static str = digest(&[("SKILL.md".into(), b"skill".to_vec())]).leak();
            let skill = SkillSpec { hash: reviewed, ..SKILLS[0].clone() };
            let error = install(&installer(base.path(), "other"), &repo, &skill).await.unwrap_err();
            assert!(error.to_string().contains("Nada foi instalado"), "{error}");
            assert_eq!(fs::read_dir(&repo).unwrap().count(), 0);

            // One folder may be a link to the other.
            fs::create_dir_all(repo.join(".agents/skills")).unwrap();
            fs::create_dir_all(repo.join(".claude")).unwrap();
            symlink("../.agents/skills", repo.join(".claude/skills")).unwrap();
            install(&installer(base.path(), "skill"), &repo, &skill).await.unwrap();
            assert_eq!(installed(Some(&repo), "shadcn"), Installed::Yes);
            let call = fs::read_to_string(base.path().join("calls")).unwrap();
            assert_eq!(call.trim(), format!("--yes {INSTALLER} add shadcn-ui/ui#{} --skill shadcn --agent claude-code codex --copy --yes", SKILLS[0].commit));
        }
    }
}
