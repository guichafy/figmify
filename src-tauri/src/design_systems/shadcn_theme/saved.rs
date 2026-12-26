//! A project stores resolved values only. A favorite references a catalog entry,
//! while a copy stays usable even if that entry is changed or removed.
use super::*;
use crate::acp::files::write_scoped_bytes;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::{ErrorKind, Read};
use uuid::Uuid;

const FILE: &str = ".figmify/shadcn-themes.json";
const LIMIT: usize = 1024 * 1024;

fn invalid() -> AppError {
    AppError::InvalidInput(
        "Catálogo de temas inválido ou incompatível. Confira .figmify/shadcn-themes.json.".into(),
    )
}

fn conflict() -> AppError {
    AppError::InvalidInput("Os temas mudaram. Recarregue a lista antes de continuar.".into())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SavedValues {
    pub(super) style: String,
    pub(super) metrics: ThemeMetrics,
    pub(super) light_tokens: BTreeMap<String, String>,
    pub(super) dark_tokens: BTreeMap<String, String>,
    shadow: Option<u8>,
    icon_library: Option<String>,
}

impl SavedValues {
    pub(super) fn validate(&self) -> AppResult<()> {
        let palette = |colors: &BTreeMap<String, String>| {
            colors.len() == SHADCN_SEMANTIC_DEFAULTS.len()
                && SHADCN_SEMANTIC_DEFAULTS.iter().all(|(key, _, _)| {
                    colors.get(*key).is_some_and(|color| {
                        matches!(color.len(), 7 | 9)
                            && color.starts_with('#')
                            && color[1..]
                                .bytes()
                                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_lowercase())
                    })
                })
        };
        if !palette(&self.light_tokens)
            || !palette(&self.dark_tokens)
            || !SHADCN_STYLES.contains(&self.style.as_str())
            || !studio::supported_font(&self.metrics.font_sans)
            || self.shadow.is_some_and(|depth| depth > 8)
            || canonical_icon_library(self.icon_library.as_deref())
                .ok()
                .as_ref()
                != Some(&self.icon_library)
            || self
                .metrics
                .measurements()
                .iter()
                .any(|(_, px)| !(0.0..=4096.).contains(px))
            || self.metrics.validate_heights().is_err()
            || (self.style == "Lyra" && self.metrics.radii().iter().any(|(_, _, px)| *px != 0.))
        {
            return Err(invalid());
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Theme {
    id: String,
    name: String,
    values: SavedValues,
}

#[derive(Clone, Copy, Hash, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Origin {
    Figmify,
    Shadcn,
    Saved,
}

#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Favorite {
    origin: Origin,
    id: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ThemeFile {
    version: u8,
    themes: Vec<Theme>,
    favorites: Vec<Favorite>,
}

impl Default for ThemeFile {
    fn default() -> Self {
        Self {
            version: 1,
            themes: vec![],
            favorites: vec![],
        }
    }
}

pub(crate) struct SessionThemes {
    id: Uuid,
    file: ThemeFile,
}

impl Default for SessionThemes {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            file: ThemeFile::default(),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct SavedThemeCatalog {
    revision: String,
    temporary: bool,
    #[serde(flatten)]
    file: ThemeFile,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Operation {
    SaveCopy {
        name: String,
        values: Box<SavedValues>,
    },
    Rename {
        id: String,
        name: String,
    },
    Favorite {
        origin: Origin,
        id: String,
        value: bool,
    },
    Delete {
        id: String,
    },
}

impl ThemeFile {
    fn validate(&self) -> AppResult<()> {
        if self.version != 1 {
            return Err(invalid());
        }
        let mut ids = HashSet::new();
        let mut names = HashSet::new();
        for theme in &self.themes {
            if !Uuid::parse_str(&theme.id).is_ok_and(|id| id.to_string() == theme.id)
                || !ids.insert(&theme.id)
            {
                return Err(invalid());
            }
            let name = &theme.name;
            if name.trim().is_empty()
                || name.trim() != name
                || name.chars().count() > 64
                || !name
                    .chars()
                    .all(|c| c.is_alphanumeric() || " -_()".contains(c))
                || name.contains("--")
            {
                return Err(AppError::InvalidInput("Use até 64 caracteres com letras, números, espaços, hífen, sublinhado ou parênteses.".into()));
            }
            if !names.insert(name.to_lowercase()) {
                return Err(AppError::InvalidInput(
                    "Já existe um tema salvo com esse nome.".into(),
                ));
            }
            theme.values.validate()?;
        }
        let mut seen = HashSet::new();
        for entry in &self.favorites {
            let valid = match entry.origin {
                Origin::Figmify => matches!(entry.id.as_str(), "vega" | "nova" | "maia" | "lyra"),
                Origin::Shadcn => {
                    entry.id == "shadcn-default"
                        || presets::official().iter().any(|p| p.id == entry.id)
                }
                Origin::Saved => ids.contains(&entry.id),
            };
            if !valid || !seen.insert(entry) {
                return Err(invalid());
            }
        }
        Ok(())
    }

    fn edit(&mut self, operation: Operation) -> AppResult<()> {
        match operation {
            Operation::SaveCopy { name, mut values } => {
                // A copy must remain shadowless even after the library gains a shadow.
                values.shadow.get_or_insert(0);
                values.validate().map_err(|_| {
                    AppError::InvalidInput(
                        "Confira a fonte, as cores e as medidas antes de salvar a cópia.".into(),
                    )
                })?;
                self.themes.push(Theme {
                    id: Uuid::new_v4().to_string(),
                    name: name.trim().into(),
                    values: *values,
                });
            }
            Operation::Rename { id, name } => {
                self.themes
                    .iter_mut()
                    .find(|t| t.id == id)
                    .ok_or_else(conflict)?
                    .name = name.trim().into()
            }
            Operation::Favorite { origin, id, value } => {
                let key = Favorite { origin, id };
                self.favorites.retain(|f| *f != key);
                if value {
                    self.favorites.push(key);
                }
            }
            Operation::Delete { id } => {
                let index = self
                    .themes
                    .iter()
                    .position(|t| t.id == id)
                    .ok_or_else(conflict)?;
                self.themes.remove(index);
                self.favorites
                    .retain(|f| f.origin != Origin::Saved || f.id != id);
            }
        }
        self.validate()
    }
}

fn revision(ws: &WorkspaceState, bytes: &[u8]) -> String {
    let mut digest = Sha256::new();
    if let Some(path) = &ws.target_repo_path {
        digest.update(b"project:");
        digest.update(path.as_os_str().as_encoded_bytes());
    } else {
        digest.update(b"session:");
        digest.update(ws.session_themes.id.as_bytes());
    }
    digest.update([0]);
    digest.update(bytes);
    digest
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub(crate) fn list(ws: &WorkspaceState) -> AppResult<SavedThemeCatalog> {
    let repo = ws.target_repo_path.as_deref();
    let (file, bytes) = if let Some(root) = repo {
        let path = scoped_entry(root, FILE).map_err(|_| invalid())?;
        match std::fs::File::open(path) {
            Ok(handle) => {
                let mut bytes = Vec::new();
                handle
                    .take(LIMIT as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|_| invalid())?;
                if bytes.len() > LIMIT {
                    return Err(invalid());
                }
                let file: ThemeFile = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
                file.validate().map_err(|_| invalid())?;
                (file, bytes)
            }
            Err(err) if err.kind() == ErrorKind::NotFound => (ThemeFile::default(), vec![]),
            Err(_) => return Err(invalid()),
        }
    } else {
        (
            ws.session_themes.file.clone(),
            serde_json::to_vec_pretty(&ws.session_themes.file)?,
        )
    };
    Ok(SavedThemeCatalog {
        revision: revision(ws, &bytes),
        temporary: repo.is_none(),
        file,
    })
}

// Workspace lock covers the read/modify/write cycle. Recheck the exact bytes
// after preparing the replacement so external edits also invalidate the request.
pub(crate) fn update(
    ws: &mut WorkspaceState,
    expected: &str,
    operation: Operation,
) -> AppResult<SavedThemeCatalog> {
    let mut catalog = list(ws)?;
    if catalog.revision != expected {
        return Err(conflict());
    }
    catalog.file.edit(operation)?;
    let bytes = serde_json::to_vec_pretty(&catalog.file)?;
    if bytes.len() > LIMIT {
        return Err(AppError::InvalidInput(
            "O catálogo excederia 1 MiB. Exclua uma cópia antes de salvar outra.".into(),
        ));
    }
    let repo = ws.target_repo_path.as_deref();
    if let Some(root) = repo {
        if list(ws)?.revision != expected {
            return Err(conflict());
        }
        write_scoped_bytes(root, FILE, &bytes).map_err(|_| {
            AppError::InvalidInput("Não foi possível gravar .figmify/shadcn-themes.json.".into())
        })?;
    } else {
        ws.session_themes.file = catalog.file.clone();
    }
    catalog.revision = revision(ws, &bytes);
    Ok(catalog)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn save(ws: &WorkspaceState, name: &str) -> Operation {
        let preset = presets::decode_preset("b0").unwrap();
        let input = ShadcnThemeInput {
            style: preset.style,
            base_color: preset.base_color,
            accent_theme: preset.accent_theme,
            radius_source: preset.radius_source,
            font: preset.font,
            icon_library: preset.icon_library,
            shadow: Some(3),
            css: Some(":root { --chart-1: rgb(17 34 51); } .dark { --chart-1: #ABCDEFAA; }".into()),
            metric_overrides: Some(BTreeMap::from([("spacingGap".into(), 11.)])),
            ..Default::default()
        };
        let preview = preview_theme(ws, &input).unwrap();
        serde_json::from_value(json!({"type":"saveCopy","name":name,"values":{
            "style":preview.style,"metrics":preview.metrics,"lightTokens":preview.light_tokens,
            "darkTokens":preview.dark_tokens,"shadow":preview.shadow,"iconLibrary":preview.icon_library
        }}))
        .unwrap()
    }

    #[test]
    fn saved_themes_are_project_scoped() {
        let mut ws = WorkspaceState::empty();
        let session = list(&ws).unwrap();
        assert!(session.temporary);
        let copy = save(&ws, "Temporário");
        update(&mut ws, &session.revision, copy).unwrap();
        assert_eq!(list(&ws).unwrap().file.themes[0].name, "Temporário");
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        ws.target_repo_path = Some(a.path().into());
        let empty = list(&ws).unwrap();
        assert!(!empty.temporary && empty.file.themes.is_empty());
        assert!(!a.path().join(".figmify").exists());
        let copy = save(&ws, "   ");
        assert!(update(&mut ws, &empty.revision, copy).is_err());
        let mut library = crate::editor::create_blank_document(
            "Biblioteca.ds.fig".into(),
            DocumentRole::DesignSystem,
            None,
        );
        (library.variable_collections, library.variables) =
            crate::figma::shadcn_kit::variables::build_collections_and_variables(&library.id);
        ws.history.get_or_create(&library.id);
        ws.documents.push(library);
        let history = json!(ws.history.status_map());
        let before = theme_context(&ws, None, None).unwrap().source_revision;
        let copy = save(&ws, " Mar ");
        let catalog = update(&mut ws, &empty.revision, copy).unwrap();
        assert_eq!(json!(ws.history.status_map()), history);
        assert_eq!(
            theme_context(&ws, None, None).unwrap().source_revision,
            before
        );
        let duplicate = save(&ws, "mar");
        assert!(update(&mut ws, &catalog.revision, duplicate).is_err());
        let favorite = || {
            serde_json::from_value(
                json!({"type":"favorite","origin":"shadcn","id":"shadcn-default","value":true}),
            )
            .unwrap()
        };
        assert!(update(&mut ws, &empty.revision, favorite()).is_err());
        update(&mut ws, &catalog.revision, favorite()).unwrap();
        ws.target_repo_path = Some(b.path().into());
        assert!(list(&ws).unwrap().file.themes.is_empty());
        assert!(update(&mut ws, &empty.revision, favorite()).is_err());
        ws.target_repo_path = Some(a.path().into());
        ws.design_systems.set_active("shadcn-base-ui").unwrap();
        let reopened = list(&ws).unwrap();
        assert_eq!(reopened.file.favorites.len(), 1);
        let theme = &reopened.file.themes[0];
        assert_eq!(theme.name, "Mar");
        let input = ShadcnThemeInput {
            source_revision: Some(theme_context(&ws, None, None).unwrap().source_revision),
            edits: ["style", "font", "shadow", "saved", "replace"]
                .map(String::from)
                .into(),
            saved: Some(theme.values.clone()),
            style: Some(theme.values.style.clone()),
            font: Some(theme.values.metrics.font_sans.clone()),
            shadow: theme.values.shadow,
            ..Default::default()
        };
        let resolved = preview_theme(&ws, &input).unwrap();
        assert_eq!(resolved.style, "Nova");
        assert_eq!(resolved.base.as_deref(), Some("base"));
        assert_eq!(resolved.light_tokens["--primary"], "#171717");
        assert_eq!(resolved.light_tokens["--chart-1"], "#112233");
        assert_eq!(resolved.dark_tokens["--chart-1"], "#ABCDEFAA");
        assert_eq!(resolved.metrics.spacing_gap, 11.);
        assert_eq!(resolved.metrics.size_control_md, 32.);
        assert_eq!(resolved.metrics.font_sans, "Inter");
        assert_eq!(
            resolved.style_tokens["--shadow-md"],
            "0 6px 18px rgb(0 0 0 / 18%)"
        );
        let renamed = update(
            &mut ws,
            &reopened.revision,
            Operation::Rename {
                id: theme.id.clone(),
                name: "Azul".into(),
            },
        )
        .unwrap();
        assert_eq!(renamed.file.themes[0].id, theme.id);
        let starred = update(
            &mut ws,
            &renamed.revision,
            Operation::Favorite {
                origin: Origin::Saved,
                id: theme.id.clone(),
                value: true,
            },
        )
        .unwrap();
        assert_eq!(starred.file.favorites.len(), 2);
        let path = a.path().join(FILE);
        let bytes = fs::read_to_string(&path).unwrap();
        for excluded in [
            "rgb(",
            "sourceRevision",
            "syncToCode",
            "docId",
            "presetText",
            "css",
        ] {
            assert!(!bytes.contains(excluded));
        }
        let deleted = update(
            &mut ws,
            &starred.revision,
            Operation::Delete {
                id: theme.id.clone(),
            },
        )
        .unwrap();
        assert!(deleted.file.themes.is_empty());
        assert_eq!(deleted.file.favorites.len(), 1);
        fs::write(&path, format!("{bytes}\n")).unwrap();
        assert!(update(&mut ws, &starred.revision, favorite()).is_err());
        for invalid in [
            "{".to_owned(),
            bytes.replace("#112233", "url()"),
            bytes.replace("Inter", "Other"),
            bytes.replace("\"version\"", "\"private\":true,\"version\""),
        ] {
            fs::write(&path, &invalid).unwrap();
            assert!(list(&ws).is_err());
            assert!(update(&mut ws, &starred.revision, favorite()).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), invalid);
        }
    }

    #[test]
    fn late_updates_cannot_cross_temporary_sessions() {
        let first = WorkspaceState::empty();
        let second = &mut WorkspaceState::empty();
        let old = list(&first).unwrap();
        let fresh = list(second).unwrap();
        assert!(update(second, &old.revision, save(&first, "Atrasado")).is_err());
        assert!(list(second).unwrap().file.themes.is_empty());
        let valid = update(second, &fresh.revision, save(&first, "Atual")).unwrap();
        assert_eq!(valid.revision, list(second).unwrap().revision);
    }

    #[test]
    fn saved_shadowless_theme_removes_later_shadows_on_the_same_style() {
        let mut ws = WorkspaceState::empty();
        let repo = tempfile::tempdir().unwrap();
        ws.target_repo_path = Some(repo.path().into());
        let mut library = crate::editor::create_blank_document(
            "Biblioteca.ds.fig".into(),
            DocumentRole::DesignSystem,
            None,
        );
        (library.variable_collections, library.variables) =
            crate::figma::shadcn_kit::variables::build_collections_and_variables(&library.id);
        ws.documents.push(library);
        let revision = theme_context(&ws, None, None).unwrap().source_revision;
        let initial = ShadcnThemeInput {
            source_revision: Some(revision),
            ..Default::default()
        };
        let preview = preview_theme(&ws, &initial).unwrap();
        assert!(!preview.style_tokens.contains_key("--shadow-md"));
        let copy = serde_json::from_value(json!({"type":"saveCopy","name":"Plano","values":{
            "style":preview.style,"metrics":preview.metrics,"lightTokens":preview.light_tokens,
            "darkTokens":preview.dark_tokens,"shadow":preview.shadow,"iconLibrary":preview.icon_library
        }})).unwrap();
        let empty = list(&ws).unwrap();
        update(&mut ws, &empty.revision, copy).unwrap();
        let medium = ShadcnThemeInput {
            shadow: Some(3),
            edits: vec!["shadow".into()],
            ..initial
        };
        apply_theme_to_workspace(&mut ws, &medium, false).unwrap();
        let changed = theme_context(&ws, None, None).unwrap();
        assert_eq!(changed.shadow, Some(3));
        let file: Value =
            serde_json::from_slice(&fs::read(repo.path().join(FILE)).unwrap()).unwrap();
        assert_eq!(file["themes"][0]["values"]["shadow"], 0);
        let values = list(&ws).unwrap().file.themes.remove(0).values;
        let restored = ShadcnThemeInput {
            source_revision: Some(changed.source_revision),
            shadow: values.shadow,
            saved: Some(values),
            edits: vec!["saved".into(), "shadow".into(), "replace".into()],
            ..Default::default()
        };
        let proposal = preview_theme(&ws, &restored).unwrap();
        assert_eq!(proposal.style_tokens["--shadow-md"], "none");
        apply_reviewed_theme(&mut ws, &restored, &proposal.review_id).unwrap();
        assert_eq!(theme_context(&ws, None, None).unwrap().shadow, Some(0));
    }

    #[test]
    fn failed_catalog_write_does_not_publish_the_copy() {
        let repo = tempfile::tempdir().unwrap();
        let mut ws = WorkspaceState::empty();
        ws.target_repo_path = Some(repo.path().into());
        let catalog = list(&ws).unwrap();
        let copy = save(&ws, "Mar");
        fs::write(repo.path().join(".figmify"), "preservar").unwrap();
        assert!(update(&mut ws, &catalog.revision, copy).is_err());
        assert_eq!(
            fs::read_to_string(repo.path().join(".figmify")).unwrap(),
            "preservar"
        );
        fs::remove_file(repo.path().join(".figmify")).unwrap();
        assert!(list(&ws).unwrap().file.themes.is_empty());
    }
}
