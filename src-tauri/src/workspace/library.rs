//! Personal templates are local snapshots. Never keep a reference to the
//! original file, an editor session, or a project's agent configuration.
use super::project::invalid;
use crate::design_systems::DesignSystemProfile;
use crate::error::{AppError, AppResult};
use crate::figma::parser::{parse_fig_bytes, DocumentRole, FigNode};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Serialize, Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Origin {
    Agent,
    Figma,
}

#[derive(Serialize, Deserialize)]
struct Record {
    name: String,
    origin: Origin,
    profile: DesignSystemProfile,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Summary {
    pub id: String,
    name: String,
    origin: Origin,
    profile_id: String,
    profile_name: String,
    brand_color: String,
}

impl Record {
    fn summary(self, id: String) -> Summary {
        Summary {
            id,
            name: self.name,
            origin: self.origin,
            profile_id: self.profile.id,
            profile_name: self.profile.name,
            brand_color: self.profile.brand_color,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Preview {
    pub frame: FigNode,
    images: HashMap<String, String>,
    page_count: usize,
}

pub(crate) fn preview(bytes: &[u8]) -> AppResult<Preview> {
    let doc =
        parse_fig_bytes(bytes, None, "Telas.fig".into(), DocumentRole::Screen).map_err(|error| {
            match error {
                AppError::FigTooLarge(_) => error,
                _ => invalid(
                    "Não foi possível ler o arquivo. Escolha uma cópia local válida do Figma (.fig).",
                ),
            }
        })?;
    let page_count = doc.pages.len();
    let frame = doc
        .pages
        .into_iter()
        .flat_map(|p| p.into_inner().children)
        .find(|n| n.visible && n.width > 0. && n.height > 0.)
        .ok_or_else(|| invalid("O template precisa ter ao menos uma camada visível."))?;
    // Only transfer images used by the preview. The full archive stays in Rust.
    let mut images = HashMap::new();
    let mut available = doc.images;
    let mut nodes = vec![&frame];
    while let Some(node) = nodes.pop() {
        nodes.extend(&node.children);
        for hash in node
            .fills
            .iter()
            .chain(&node.strokes)
            .filter_map(|p| p.image_hash.as_ref())
        {
            if let Some(uri) = available.remove(hash) {
                images.insert(hash.clone(), uri);
            }
        }
    }
    Ok(Preview {
        frame,
        images,
        page_count,
    })
}

pub(crate) struct Draft {
    pub id: String,
    pub profile: DesignSystemProfile,
    pub origin: Origin,
    pub bytes: Vec<u8>,
}

impl Draft {
    // An imported file retains its original design. Agent output, however, was
    // generated against a specific profile and cannot silently change systems.
    pub fn bind(&mut self, profile: DesignSystemProfile) -> AppResult<()> {
        if matches!(self.origin, Origin::Agent)
            && serde_json::to_value(&self.profile)? != serde_json::to_value(&profile)?
        {
            return Err(invalid(
                "O Design System mudou. Gere uma nova prévia antes de salvar.",
            ));
        }
        self.profile = profile;
        Ok(())
    }
}

pub(crate) struct Library(PathBuf);

impl Library {
    pub fn local() -> AppResult<Self> {
        let root =
            dirs::data_local_dir().ok_or_else(|| invalid("Pasta de dados locais indisponível."))?;
        Ok(Self(root.join("dev.figmify.app").join("templates-v1")))
    }

    fn record(&self, id: &str) -> AppResult<Record> {
        if !Uuid::parse_str(id).is_ok_and(|value| value.to_string() == id) {
            return Err(invalid("Identificador de template inválido."));
        }
        let dir = self.0.join(id);
        if !dir.symlink_metadata()?.is_dir()
            || !dir.join("Telas.fig").symlink_metadata()?.is_file()
            || !dir.join("template.json").symlink_metadata()?.is_file()
        {
            return Err(invalid("Template indisponível."));
        }
        let mut record: Record = serde_json::from_slice(&fs::read(dir.join("template.json"))?)?;
        // Template summaries can add profiles to the project picker. Retain
        // the user's screen without reintroducing a retired built-in profile.
        if record.profile.is_retired_preset() {
            record.profile = crate::design_systems::DesignSystemStore::default()
                .active()
                .clone();
        }
        Ok(record)
    }

    pub fn list(&self) -> AppResult<Vec<Summary>> {
        let mut entries = Vec::new();
        if self.0.try_exists()? {
            for entry in fs::read_dir(&self.0)? {
                let id = entry?.file_name().to_string_lossy().into_owned();
                // An incomplete or unreadable entry must not hide the other templates.
                if let Ok(record) = self.record(&id) {
                    entries.push(record.summary(id));
                }
            }
        }
        entries.sort_by_cached_key(|entry| entry.name.to_lowercase());
        Ok(entries)
    }

    pub fn save(&self, draft: &Draft, name: &str) -> AppResult<Summary> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
            return Err(invalid("Dê ao template um nome de até 80 caracteres."));
        }
        if self.list()?.iter().any(|item| {
            item.profile_id == draft.profile.id && item.name.to_lowercase() == name.to_lowercase()
        }) {
            return Err(invalid(
                "Já existe um template com esse nome neste Design System. Escolha outro nome.",
            ));
        }
        let record = Record {
            name: name.into(),
            profile: draft.profile.clone(),
            origin: draft.origin,
        };
        fs::create_dir_all(&self.0)?;
        let staging = tempfile::tempdir_in(&self.0)?;
        fs::write(staging.path().join("Telas.fig"), &draft.bytes)?;
        fs::write(
            staging.path().join("template.json"),
            serde_json::to_vec(&record)?,
        )?;
        let id = Uuid::new_v4().to_string();
        fs::rename(staging.path(), self.0.join(&id))?;
        Ok(record.summary(id))
    }

    pub fn profile(&self, id: &str, profile_id: &str) -> AppResult<DesignSystemProfile> {
        let record = self
            .record(id)
            .map_err(|_| invalid("Este template não está mais disponível."))?;
        if record.profile.id != profile_id {
            return Err(invalid("Escolha um template deste Design System."));
        }
        Ok(record.profile)
    }

    pub fn load(&self, id: &str, profile_id: &str) -> AppResult<(DesignSystemProfile, Vec<u8>)> {
        Ok((
            self.profile(id, profile_id)?,
            fs::read(self.0.join(id).join("Telas.fig"))?,
        ))
    }

    pub fn remove(&self, id: &str) -> AppResult<()> {
        self.record(id)?;
        let dir = self.0.join(id);
        fs::remove_file(dir.join("Telas.fig"))?;
        fs::remove_file(dir.join("template.json"))?;
        fs::remove_dir(dir)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design_systems::DesignSystemStore;
    use crate::figma::sample::generate_sample_screen_fig;
    use crate::workspace::project::{read_fig, ProjectRequest};
    use serde_json::json;

    #[test]
    fn saved_fig_and_profile_are_independent_of_source_workspace_and_projects() {
        let root = tempfile::tempdir().unwrap();
        let library = || Ok(Library(root.path().join("library")));
        let store = DesignSystemStore::default();
        let mut ds = store.active().clone();
        ds.id = "minha-marca".into();
        ds.is_builtin = false;
        ds.name = "Minha marca".into();
        ds.brand_color = "#1000AA".into();
        let file = root.path().join("base.fig");
        fs::write(&file, generate_sample_screen_fig().unwrap()).unwrap();
        let mut draft = Draft {
            id: "preview".into(),
            origin: Origin::Figma,
            profile: ds.clone(),
            bytes: read_fig(&file).unwrap(),
        };
        let frame = preview(&draft.bytes).unwrap().frame;
        fs::remove_file(&file).unwrap();
        let lib = library().unwrap();
        let item = lib.save(&draft, "  Cadastro  ").unwrap();
        assert_eq!(item.name, "Cadastro");
        assert!(lib.save(&draft, "cadastro").is_err());
        assert!(lib.save(&draft, " ").is_err());
        assert!(lib.load(&item.id, "shadcn-ui").is_err());
        assert!(lib.remove("../base.fig").is_err());
        draft.bind(store.active().clone()).unwrap();
        assert_eq!(lib.profile(&item.id, &ds.id).unwrap().name, ds.name);
        lib.save(&draft, "Cadastro").unwrap();
        assert_eq!(library().unwrap().list().unwrap().len(), 2);

        for name in ["Projeto A", "Projeto B"] {
            let request: ProjectRequest = serde_json::from_value(json!({
                "kind":"create", "parent":root.path(), "name":name, "profileId":ds.id,
                "source":{"mode":"template", "template":{"custom":item.id}}
            }))
            .unwrap();
            let ws = request.load_with(&store, library, &|_| ()).unwrap();
            assert_eq!(ws.active_ds().brand_color, ds.brand_color);
            assert_eq!(ws.active_ds().id, ds.id);
            assert_eq!(ws.documents[0].pages[0].children[0].name, frame.name);
            let destination = root.path().join(name).join("Telas.fig");
            assert_eq!(fs::read(&destination).unwrap(), draft.bytes);
            if name == "Projeto A" {
                fs::write(destination, b"changed").unwrap();
            }
        }
        lib.remove(&item.id).unwrap();
        assert!(lib.load(&item.id, &ds.id).is_err());
        assert_eq!(
            fs::read(root.path().join("Projeto B/Telas.fig")).unwrap(),
            draft.bytes
        );
        assert_eq!(lib.list().unwrap().len(), 1);
    }

    #[test]
    fn legacy_template_stays_available_without_restoring_the_retired_preset() {
        let root = tempfile::tempdir().unwrap();
        let lib = Library(root.path().into());
        let store = DesignSystemStore::default();
        let mut profile = store.active().clone();
        profile.id = "banco-laranja".into();
        let draft = Draft {
            id: "preview".into(),
            profile,
            origin: Origin::Figma,
            bytes: generate_sample_screen_fig().unwrap(),
        };
        let item = lib.save(&draft, "Tela antiga").unwrap();
        let metadata = root.path().join(&item.id).join("template.json");
        let original = fs::read(&metadata).unwrap();
        let summary = lib.list().unwrap().pop().unwrap();
        assert_eq!(summary.profile_id, store.active_id);
        let (profile, bytes) = lib.load(&item.id, &summary.profile_id).unwrap();
        assert_eq!(profile.id, store.active_id);
        assert_eq!(draft.bytes, bytes);
        assert_eq!(fs::read(metadata).unwrap(), original);
    }

    #[test]
    fn generated_content_cannot_be_saved_with_another_or_changed_profile() {
        let store = DesignSystemStore::default();
        let mut draft = Draft {
            id: "preview".into(),
            profile: store.active().clone(),
            origin: Origin::Agent,
            bytes: vec![],
        };
        let mut changed = store.active().clone();
        changed.brand_color = "#3CD000".into();
        let mut other = store.active().clone();
        other.id = "outro".into();
        assert!(draft.bind(other).is_err());
        assert!(draft.bind(changed).is_err());
        draft.bind(store.active().clone()).unwrap();
    }

    #[test]
    fn invalid_figs_are_rejected_before_saving_and_bad_entries_are_skipped() {
        let root = tempfile::tempdir().unwrap();
        let lib = Library(root.path().into());
        let file = root.path().join("arquivo.txt");
        fs::write(&file, b"bad").unwrap();
        assert!(read_fig(&file).is_err());
        assert!(preview(b"not a fig").is_err());
        fs::create_dir(root.path().join(Uuid::new_v4().to_string())).unwrap();
        assert!(lib.list().unwrap().is_empty());
    }
}
