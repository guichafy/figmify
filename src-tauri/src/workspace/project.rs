//! A project is a repository folder with its .fig files at the top level.
//! Stage the next workspace in isolation so failed switches leave the editor intact.
use super::{
    library::{self, Library},
    Repository, WorkspaceState,
};
use crate::design_systems::{DesignSystemProfile, DesignSystemStore};
use crate::editor::{
    compose::{frame_ops, Layer},
    create_blank_document,
    ops::apply_ops_to_document,
    templates::{frame_spec, Layout},
};
use crate::error::{AppError, AppResult};
use crate::figma::{
    image_recovery::supply_from_opened_fig,
    parser::{parse_fig_file_with_archive, resolve_cross_file_references, DocumentRole},
    roundtrip::serialize_document_to_fig_bytes,
    sample::{generate_sample_design_system_fig, generate_sample_screen_fig},
    showcase::{generate_showcase_app_fig, generate_showcase_ds_fig},
};
use serde::Deserialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum ProjectRequest {
    Open {
        path: PathBuf,
    },
    Create {
        parent: PathBuf,
        name: String,
        #[serde(rename = "profileId")]
        profile_id: String,
        source: Source,
    },
}

#[derive(Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub(crate) enum Source {
    Blank { preset: Preset },
    Template { template: Template },
    Figma { path: PathBuf },
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Preset {
    Desktop,
    Mobile,
    Tablet,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Template {
    Login,
    Dashboard,
    Checkout,
    Example,
    Custom(String),
}

pub(super) fn invalid(message: impl Into<String>) -> AppError {
    AppError::InvalidInput(message.into())
}

pub(crate) fn directory(path: &Path) -> AppResult<PathBuf> {
    let dir = path.canonicalize().map_err(|_| {
        invalid("Não foi possível acessar a pasta. Confira o caminho e as permissões.")
    })?;
    if dir.parent().is_none() || !dir.is_dir() {
        return Err(invalid(
            "Selecione uma pasta de projeto fora da raiz do disco.",
        ));
    }
    Ok(dir)
}

pub(crate) fn profile(store: &DesignSystemStore, id: &str) -> AppResult<DesignSystemProfile> {
    store
        .profiles
        .iter()
        .find(|p| p.id == id)
        .cloned()
        .ok_or_else(|| invalid("Escolha um Design System disponível."))
}

impl ProjectRequest {
    pub(crate) fn load(self, profiles: &DesignSystemStore) -> AppResult<WorkspaceState> {
        self.load_with(profiles, Library::local)
    }

    pub(super) fn load_with(
        self,
        profiles: &DesignSystemStore,
        library: impl FnOnce() -> AppResult<Library>,
    ) -> AppResult<WorkspaceState> {
        match self {
            Self::Open { path } => open(&directory(&path)?),
            Self::Create {
                parent,
                name,
                profile_id,
                source,
            } => create(
                &parent,
                &name,
                source.resolve(profiles, &profile_id, library)?,
            ),
        }
    }
}

fn is_fig(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("fig"))
}

fn open(dir: &Path) -> AppResult<WorkspaceState> {
    let mut ws = WorkspaceState::empty();
    Repository::load(dir.to_owned())?.apply(&mut ws);
    let mut files = Vec::new();
    for item in fs::read_dir(dir)? {
        let item = item?;
        if item.file_type()?.is_file()
            && is_fig(&item.path())
            && !item.file_name().to_string_lossy().starts_with('.')
        {
            files.push(item.path());
        }
    }
    files.sort();
    for path in files {
        let filename = path.file_name().unwrap().to_string_lossy();
        let role = if filename.to_ascii_lowercase().ends_with(".ds.fig") {
            DocumentRole::DesignSystem
        } else {
            DocumentRole::Screen
        };
        let (mut doc, archive) = parse_fig_file_with_archive(&path, role).map_err(|err| {
            invalid(format!(
                "Não foi possível abrir {filename}. Confira o arquivo .fig. {err}"
            ))
        })?;
        doc.name = filename.into_owned();
        for other in &mut ws.documents {
            supply_from_opened_fig(&mut doc, other);
            supply_from_opened_fig(other, &doc);
        }
        ws.raw_archives.insert(doc.id.clone(), archive);
        ws.documents.push(doc);
    }
    resolve_cross_file_references(&mut ws.documents);
    Ok(ws)
}

fn create(parent: &Path, name: &str, files: ProjectFiles) -> AppResult<WorkspaceState> {
    let name = name.trim();
    if name.is_empty()
        || name.starts_with('.')
        || name.ends_with('.')
        || name.contains(['/', '\\', ':'])
        || name.chars().any(char::is_control)
    {
        return Err(invalid(
            "Use um nome de pasta sem barras, dois-pontos ou ponto inicial ou final.",
        ));
    }
    let parent = directory(parent)?;
    let target = parent.join(name);
    // Never replace an existing project or follow a link at the destination.
    fs::create_dir(&target).map_err(|err| match err.kind() {
        std::io::ErrorKind::AlreadyExists => {
            invalid("Essa pasta já existe. Escolha outro nome ou abra o projeto existente.")
        }
        _ => invalid(format!("Não foi possível criar a pasta do projeto. {err}")),
    })?;
    let result = (|| {
        let ProjectFiles {
            ds,
            screen,
            library,
        } = files;
        let mut profiles = DesignSystemStore::with_builtin_presets();
        profiles.profiles.retain(|p| p.id != ds.id);
        profiles.active_id = ds.id.clone();
        profiles.profiles.push(ds);
        fs::write(target.join("Telas.fig"), screen)?;
        if let Some(bytes) = library {
            fs::write(target.join("Biblioteca.ds.fig"), bytes)?;
        }
        profiles.save_to_path(&target)?;
        open(&target)
    })();
    if result.is_err() {
        // Only remove files created above, never recursively delete the user's directory.
        for file in [
            "Telas.fig",
            "Biblioteca.ds.fig",
            ".figforge/design-systems.json",
        ] {
            let _ = fs::remove_file(target.join(file));
        }
        let _ = fs::remove_dir(target.join(".figforge"));
        let _ = fs::remove_dir(&target);
    }
    result
}

pub(crate) fn read_fig(path: &Path) -> AppResult<Vec<u8>> {
    if !is_fig(path) || !path.is_file() {
        return Err(invalid(
            "Escolha uma cópia local do Figma com extensão .fig.",
        ));
    }
    let bytes = fs::read(path).map_err(|err| {
        invalid(format!(
            "Não foi possível ler o arquivo .fig escolhido. {err}"
        ))
    })?;
    Ok(bytes)
}

struct ProjectFiles {
    ds: DesignSystemProfile,
    screen: Vec<u8>,
    library: Option<Vec<u8>>,
}

impl Source {
    fn resolve(
        self,
        profiles: &DesignSystemStore,
        profile_id: &str,
        library: impl FnOnce() -> AppResult<Library>,
    ) -> AppResult<ProjectFiles> {
        let configured = || profile(profiles, profile_id);
        let (ds, doc) = match self {
            Self::Figma { path } => {
                return Ok(ProjectFiles {
                    ds: configured()?,
                    screen: read_fig(&path)?,
                    library: None,
                })
            }
            Self::Blank { preset } => {
                let size = match preset {
                    Preset::Desktop => "desktop",
                    Preset::Mobile => "mobile",
                    Preset::Tablet => "tablet",
                };
                (
                    configured()?,
                    create_blank_document("Telas.fig".into(), DocumentRole::Screen, Some(size)),
                )
            }
            Self::Template { template } => {
                let (label, layout) = match template {
                    Template::Custom(id) => {
                        let (ds, screen) = library()?.load(&id, profile_id)?;
                        return Ok(ProjectFiles {
                            ds,
                            screen,
                            library: None,
                        });
                    }
                    Template::Login => ("Login", Layout::Login),
                    Template::Dashboard => ("Painel", Layout::Dashboard),
                    Template::Checkout => ("Checkout", Layout::Checkout),
                    Template::Example => {
                        let ds = configured()?;
                        let (screen, library) = match ds.id.as_str() {
                            "banco-laranja" => {
                                (generate_showcase_app_fig()?, generate_showcase_ds_fig()?)
                            }
                            "acme-ds" => (
                                generate_sample_screen_fig()?,
                                generate_sample_design_system_fig()?,
                            ),
                            _ => return Err(invalid("Escolha um template deste Design System.")),
                        };
                        return Ok(ProjectFiles {
                            ds,
                            screen,
                            library: Some(library),
                        });
                    }
                };
                let ds = configured()?;
                let mut doc = create_blank_document("Telas.fig".into(), DocumentRole::Screen, None);
                let spec = frame_spec(
                    label,
                    label,
                    &serde_json::to_value(&ds)?,
                    layout,
                    layout == Layout::Dashboard,
                );
                doc.pages[0].children.clear();
                let frame = Layer::parse(&spec).map_err(invalid)?;
                let (_, ops) =
                    frame_ops(&doc, &doc.pages[0], &ds, frame, &spec).map_err(invalid)?;
                apply_ops_to_document(&mut doc, &ops)?;
                (ds, doc)
            }
        };
        Ok(ProjectFiles {
            ds,
            screen: serialize_document_to_fig_bytes(
                &doc,
                None,
                &Default::default(),
                &Default::default(),
            )?,
            library: None,
        })
    }
}

pub(crate) fn preview(
    profiles: &DesignSystemStore,
    profile_id: &str,
    template: Template,
) -> AppResult<library::Preview> {
    let files = Source::Template { template }.resolve(profiles, profile_id, Library::local)?;
    library::preview(&files.screen)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn startup_and_opening_a_repository_do_not_load_examples() {
        let current = WorkspaceState::empty();
        assert!(current.target_repo_path.is_none() && current.documents.is_empty());
        let repo = tempfile::tempdir().unwrap();
        fs::write(repo.path().join("Panel.tsx"), "export function Panel() {}").unwrap();
        let request: ProjectRequest =
            serde_json::from_value(json!({"kind":"open", "path":repo.path()})).unwrap();
        let ws = request.load(&current.design_systems).unwrap();
        assert!(ws.documents.is_empty());
        assert!(ws.repo_scanned_components.iter().any(|c| c.name == "Panel"));
    }

    #[test]
    fn blank_projects_reopen_with_the_chosen_size_and_profile() {
        let parent = tempfile::tempdir().unwrap();
        let current = WorkspaceState::empty();
        for (preset, size) in [
            ("desktop", (1440., 900.)),
            ("mobile", (390., 844.)),
            ("tablet", (768., 1024.)),
        ] {
            let request: ProjectRequest = serde_json::from_value(json!({
                "kind":"create", "parent":parent.path(), "name":preset, "profileId":"material-design-3",
                "source":{"mode":"blank", "preset":preset}
            })).unwrap();
            let created = request.load(&current.design_systems).unwrap();
            let ws = open(created.target_repo_path.as_deref().unwrap()).unwrap();
            assert_eq!(ws.active_ds().id, "material-design-3");
            assert_eq!(ws.documents.len(), 1);
            let frame = &ws.documents[0].pages[0].children[0];
            assert_eq!((frame.width, frame.height), size);
            assert!(frame.children.is_empty());
            assert!(ws.history.by_doc.is_empty());
        }
    }

    #[test]
    fn templates_use_configured_profiles_and_keep_their_editable_layers() {
        let mut current = WorkspaceState::empty();
        let mut ds = current.active_ds().clone();
        ds.id = "custom".into();
        ds.name = "Minha marca".into();
        ds.brand_color = "#12AB78".into();
        ds.is_builtin = false;
        ds.code_connect.entries[0].component_name = "EquipeButton".into();
        current.design_systems.profiles.push(ds.clone());
        let parent = tempfile::tempdir().unwrap();
        for template in [Template::Login, Template::Dashboard, Template::Checkout] {
            let frame = preview(&current.design_systems, &ds.id, template.clone())
                .unwrap()
                .frame;
            let ws = ProjectRequest::Create {
                parent: parent.path().into(),
                name: frame.name.clone(),
                profile_id: ds.id.clone(),
                source: Source::Template { template },
            }
            .load(&current.design_systems)
            .unwrap();
            let result = &ws.documents[0].pages[0].children[0];
            assert_eq!(frame.name, result.name);
            assert_eq!(ws.active_ds().id, "custom");
            assert!(result.children.iter().any(|n| n
                .text
                .as_ref()
                .is_some_and(|t| t.characters == "Minha marca")));
            let paint = result.children[0].fills[0].color.as_ref().unwrap();
            assert_eq!((paint.g * 255.).round(), 171.);
            assert!(result.children.iter().any(|n| n.instance_ref.is_some()));
            assert!(ws.history.by_doc.is_empty());
        }
        assert!(preview(&current.design_systems, &ds.id, Template::Example).is_err());
    }

    #[test]
    fn light_brand_colors_produce_legible_button_labels() {
        let ds = profile(&DesignSystemStore::default(), "shadcn-ui").unwrap();
        let frame = preview(&DesignSystemStore::default(), &ds.id, Template::Login)
            .unwrap()
            .frame;
        let label = frame
            .children
            .iter()
            .flat_map(|n| &n.children)
            .find(|n| n.text.as_ref().is_some_and(|t| t.characters == "Entrar"))
            .unwrap();
        assert_eq!(label.fills[0].color.as_ref().unwrap().to_hex(), "#000000");
    }

    #[test]
    fn examples_open_only_in_their_own_profile_with_a_library() {
        let parent = tempfile::tempdir().unwrap();
        let current = WorkspaceState::empty();
        for id in ["acme-ds", "banco-laranja"] {
            let files = Source::Template {
                template: Template::Example,
            }
            .resolve(&current.design_systems, id, Library::local)
            .unwrap();
            let ws = create(parent.path(), id, files).unwrap();
            assert_eq!(ws.active_ds().id, id);
            assert_eq!(ws.documents.len(), 2);
            assert!(matches!(ws.documents[0].role, DocumentRole::DesignSystem));
            assert!(matches!(ws.documents[1].role, DocumentRole::Screen));
            assert_eq!(ws.raw_archives.len(), 2);
        }
    }

    #[test]
    fn imported_fig_is_an_independent_copy_and_failed_creation_is_non_destructive() {
        let parent = tempfile::tempdir().unwrap();
        let path = parent.path().join("origem.fig");
        let source = || {
            Source::Figma { path: path.clone() }
                .resolve(&DesignSystemStore::default(), "acme-ds", Library::local)
                .unwrap()
        };
        fs::write(&path, b"broken").unwrap();
        for name in ["../escape", "a/b", "..", " ", "Projeto"] {
            assert!(create(parent.path(), name, source()).is_err());
        }
        assert_eq!(fs::read_dir(parent.path()).unwrap().count(), 1);
        let original = generate_sample_screen_fig().unwrap();
        fs::write(&path, &original).unwrap();
        let ws = create(parent.path(), "Projeto", source()).unwrap();
        let destination = Path::new(ws.documents[0].file_path.as_ref().unwrap());
        assert_eq!(fs::read(destination).unwrap(), original);
        fs::write(destination, b"edited").unwrap();
        assert!(create(parent.path(), "Projeto", source()).is_err());
        assert_eq!(fs::read(destination).unwrap(), b"edited");
        assert_eq!(fs::read(path).unwrap(), original);
    }
}
