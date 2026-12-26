//! Immutable, frame-scoped context. Resolve document-local aliases separately
//! on each side of a comparison; never compare ephemeral session document IDs.
use super::WorkspaceState;
use crate::{
    acp::files::{scoped_entry, write_scoped_bytes},
    error::{AppError, AppResult},
    figma::parser::{find_node, FigNode, ParsedFigDocument},
    ManagedAppState,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const MAX_BYTES: usize = 64 * 1024 * 1024;
#[derive(Serialize, Deserialize)]
struct Snapshot {
    version: u8,
    frame: String,
    root: Value,
    names: BTreeMap<String, String>,
    modes: BTreeMap<String, String>,
    collections: BTreeMap<String, String>,
}

fn capture(
    documents: &[ParsedFigDocument],
    doc: &ParsedFigDocument,
    node: &FigNode,
) -> AppResult<Snapshot> {
    let mut names = BTreeMap::new();
    let mut modes = BTreeMap::new();
    let mut collections = BTreeMap::new();
    // IDs are file-local, so prefer the selected document over library files.
    for source in documents.iter().filter(|d| d.id != doc.id).chain([doc]) {
        for var in &source.variables {
            names.insert(var.id.clone(), var.name.clone());
        }
        for style in &source.styles {
            names.insert(style.id.clone(), style.name.clone());
        }
        for col in &source.variable_collections {
            collections.insert(col.id.clone(), col.name.clone());
            for m in &col.modes {
                modes.insert(m.mode_id.clone(), m.name.clone());
            }
        }
    }
    Ok(Snapshot {
        version: 1,
        frame: node.id.clone(),
        root: serde_json::to_value(node)?,
        names,
        modes,
        collections,
    })
}

type Rows = BTreeMap<String, (String, Value)>;
fn flatten(snap: Snapshot) -> AppResult<Rows> {
    let mut rows = Rows::new();
    let mut stack = vec![(snap.root, String::new(), Value::Null, 0)];
    while let Some((mut raw, prefix, parent, index)) = stack.pop() {
        let invalid =
            || AppError::InvalidInput("Baseline inválido. Marque o frame novamente.".into());
        let id = raw["id"].as_str().ok_or_else(invalid)?.to_string();
        let name = raw["name"].as_str().ok_or_else(invalid)?;
        let path = if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix} / {name}")
        };
        let obj = raw.as_object_mut().ok_or_else(invalid)?;
        let Some(Value::Array(children)) = obj.remove("children") else {
            return Err(invalid());
        };
        for (i, child) in children.into_iter().enumerate() {
            stack.push((child, path.clone(), json!(id), i));
        }
        obj.remove("id");
        obj.remove("docId");
        obj.insert("parent".into(), parent);
        obj.insert("order".into(), json!(index));
        if let Some(inst) = obj.get_mut("instanceRef").and_then(Value::as_object_mut) {
            inst.remove("sourceDocId");
        }
        let resolve = |v: &mut Value, map: &BTreeMap<String, String>| {
            if let Some(name) = v.as_str().and_then(|k| map.get(k)) {
                *v = json!(name);
            }
        };
        if let Some(vars) = obj.get_mut("boundVariables").and_then(Value::as_object_mut) {
            for binding in vars.values_mut() {
                resolve(binding, &snap.names);
            }
        }
        for property in ["fills", "strokes"] {
            if let Some(paints) = obj.get_mut(property).and_then(Value::as_array_mut) {
                for paint in paints {
                    if let Some(v) = paint.get_mut("boundVariable") {
                        resolve(v, &snap.names);
                    }
                }
            }
        }
        if let Some(shared) = obj
            .get_mut("text")
            .and_then(|text| text.get_mut("sharedStyle"))
        {
            if let Some(name) = shared["name"]
                .as_str()
                .or_else(|| snap.names.get(shared["id"].as_str()?).map(String::as_str))
            {
                *shared = json!(name);
            }
        }
        if let Some(v) = obj.get_mut("activeModeId") {
            resolve(v, &snap.modes);
        }
        if let Some(modes) = obj.get_mut("activeModes").and_then(Value::as_object_mut) {
            for (col, mut mode) in std::mem::take(modes) {
                resolve(&mut mode, &snap.modes);
                modes.insert(snap.collections.get(&col).cloned().unwrap_or(col), mode);
            }
        }
        if rows.insert(id, (path, raw)).is_some() {
            return Err(invalid());
        }
    }
    Ok(rows)
}

fn fields(before: &Value, after: &Value, key: &str, out: &mut Vec<Value>) {
    // A JSON read may round a source f32 by one f64 ULP. Ignore only that
    // representation noise, including in nested paints and gradient stops.
    if let (Some(a), Some(b)) = (before.as_f64(), after.as_f64()) {
        if (a - b).abs() <= f64::EPSILON * a.abs().max(b.abs()) * 2. {
            return;
        }
    }
    if let (Some(a), Some(b)) = (before.as_array(), after.as_array()) {
        if a.len() == b.len() {
            for (i, (left, right)) in a.iter().zip(b).enumerate() {
                fields(left, right, &format!("{key}[{i}]"), out);
            }
            return;
        }
    }
    if before == after {
        return;
    }
    if let (Some(a), Some(b)) = (before.as_object(), after.as_object()) {
        for field in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
            let path = if key.is_empty() {
                field.clone()
            } else {
                format!("{key}.{field}")
            };
            fields(&before[field], &after[field], &path, out);
        }
    } else {
        out.push(json!({"field":key,"before":before,"after":after}));
    }
}

fn compare(before: Snapshot, after: Snapshot) -> AppResult<Value> {
    if before.version != after.version || before.frame != after.frame {
        return Err(AppError::InvalidInput(
            "Baseline de outra versão ou seleção.".into(),
        ));
    }
    let prev = flatten(before)?;
    let next = flatten(after)?;
    let mut added = vec![];
    let mut removed = vec![];
    let mut changed = vec![];
    for (id, (path, now)) in &next {
        if let Some((_, then)) = prev.get(id) {
            let mut changes = vec![];
            fields(then, now, "", &mut changes);
            if !changes.is_empty() {
                changed.push(json!({"id":id,"path":path,"fields":changes}));
            }
        } else {
            added.push(json!({"id":id,"path":path,"node":now}));
        }
    }
    for (id, (path, _)) in &prev {
        if !next.contains_key(id) {
            removed.push(json!({"id":id,"path":path}));
        }
    }
    Ok(json!({"added":added,"removed":removed,"changed":changed}))
}

fn target<'a>(
    ws: &'a WorkspaceState,
    doc_id: &str,
    node_id: &str,
) -> AppResult<(&'a Path, String, &'a ParsedFigDocument, &'a FigNode)> {
    let root = ws.target_repo_path.as_deref().ok_or_else(|| {
        AppError::InvalidInput("Abra um projeto para comparar alterações.".into())
    })?;
    let doc = ws
        .documents
        .iter()
        .find(|d| d.id == doc_id)
        .ok_or_else(|| AppError::NotFound("Documento removido.".into()))?;
    let node =
        find_node(doc, node_id).ok_or_else(|| AppError::NotFound("Seleção removida.".into()))?;
    let rel = match &doc.file_path {
        Some(path) => saved_path(root, Path::new(path), node_id),
        None => format!("{}/{}", pending_folder(doc_id), pending_name(node_id)),
    };
    Ok((root, rel, doc, node))
}

fn key(value: &str) -> String {
    Sha256::digest(value.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn saved_path(root: &Path, path: &Path, node_id: &str) -> String {
    let source = path.strip_prefix(root).unwrap_or(path);
    let hash = key(&format!("{}\0{node_id}", source.to_string_lossy()));
    format!(".figmify/baselines/{hash}.json")
}

fn pending_folder(doc_id: &str) -> String {
    format!(".figmify/baselines/pending-{}", key(doc_id))
}

fn pending_name(node_id: &str) -> String {
    format!("{}.json", key(node_id))
}

// Move the marked snapshots, including frames since removed, without recapturing the edited design.
pub(super) fn migrate(
    root: &Path,
    active: Option<&Path>,
    doc_id: &str,
    saved: &str,
) -> AppResult<()> {
    let path = Path::new(saved);
    // Only update an inactive project when the person saved the file there.
    if Some(root) != active && (!path.is_absolute() || scoped_entry(root, saved).is_err()) {
        return Err(AppError::InvalidInput(
            "O marco pertence a outro projeto.".into(),
        ));
    }
    let folder = pending_folder(doc_id);
    let scoped = |rel: &str| scoped_entry(root, rel).map_err(AppError::InvalidInput);
    let dir = scoped(&folder)?;
    if !dir.try_exists()? {
        return Ok(());
    }
    for item in fs::read_dir(&dir)? {
        let name = item?.file_name();
        let from = scoped(&format!("{folder}/{}", name.to_string_lossy()))?;
        let snapshot = read_snapshot(&from)?;
        if name != std::ffi::OsStr::new(&pending_name(&snapshot.frame)) || snapshot.version != 1 {
            return Err(AppError::InvalidInput("Baseline inválido.".into()));
        }
        let to = scoped(&saved_path(root, path, &snapshot.frame))?;
        fs::rename(from, to)?;
    }
    fs::remove_dir(dir)?;
    Ok(())
}

pub(crate) fn compare_files(
    before: &ParsedFigDocument,
    after: &ParsedFigDocument,
    node_id: &str,
) -> AppResult<Value> {
    let snapshot = |doc: &ParsedFigDocument| {
        let node = find_node(doc, node_id)
            .ok_or_else(|| AppError::NotFound("A camada deve existir nos dois arquivos.".into()))?;
        capture(std::slice::from_ref(doc), doc, node)
    };
    compare(snapshot(before)?, snapshot(after)?)
}

pub(crate) fn diff(ws: &WorkspaceState, doc_id: &str, node_id: &str) -> AppResult<Option<Value>> {
    let (root, rel, doc, node) = target(ws, doc_id, node_id)?;
    let file = scoped_entry(root, &rel).map_err(AppError::InvalidInput)?;
    if !file.try_exists()? {
        return Ok(None);
    }
    compare(read_snapshot(&file)?, capture(&ws.documents, doc, node)?).map(Some)
}

fn read_snapshot(file: &Path) -> AppResult<Snapshot> {
    if file.metadata()?.len() > MAX_BYTES as u64 {
        return Err(AppError::InvalidInput("Baseline excede 64 MiB.".into()));
    }
    Ok(serde_json::from_slice(&fs::read(file)?)?)
}

fn save(ws: &mut WorkspaceState, doc_id: &str, node_id: &str) -> AppResult<()> {
    let (root, rel, doc, node) = target(ws, doc_id, node_id)?;
    let bytes = serde_json::to_vec(&capture(&ws.documents, doc, node)?)?;
    if bytes.len() > MAX_BYTES {
        return Err(AppError::InvalidInput(
            "A seleção excede 64 MiB. Escolha um frame menor.".into(),
        ));
    }
    write_scoped_bytes(root, &rel, &bytes).map_err(AppError::InvalidInput)?;
    if doc.file_path.is_none() {
        let owner = root.to_owned();
        ws.pending_baseline_roots
            .entry(doc_id.to_owned())
            .or_default()
            .insert(owner);
    }
    Ok(())
}

#[tauri::command]
pub async fn save_design_baseline(
    state: tauri::State<'_, ManagedAppState>,
    doc_id: String,
    node_id: String,
) -> AppResult<()> {
    let _turn = state.reserve_turn()?;
    let ws = state.workspace.clone();
    tokio::task::spawn_blocking(move || save(&mut ws.lock(), &doc_id, &node_id))
        .await
        .map_err(|_| AppError::InvalidInput("Falha ao marcar baseline.".into()))?
}

#[tauri::command]
pub async fn compare_design_baseline(
    state: tauri::State<'_, ManagedAppState>,
    doc_id: String,
    node_id: String,
) -> AppResult<Option<Value>> {
    let ws = state.workspace.clone();
    tokio::task::spawn_blocking(move || diff(&ws.lock(), &doc_id, &node_id))
        .await
        .map_err(|_| AppError::InvalidInput("Falha ao comparar o frame.".into()))?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(root: Value) -> Snapshot {
        Snapshot {
            version: 1,
            frame: "1".into(),
            root,
            names: BTreeMap::from([
                ("a".into(), "Primary/500".into()),
                ("b".into(), "Primary/600".into()),
            ]),
            modes: BTreeMap::from([("1".into(), "Day".into()), ("2".into(), "Night".into())]),
            collections: BTreeMap::from([("c".into(), "Theme".into())]),
        }
    }
    #[test]
    fn baseline_tracks_add_remove_move_order_and_resolved_style_fields() {
        let prev = fake(json!({"id":"1","name":"Card","children":[
            {"id":"a","name":"Header","children":[{"id":"txt","name":"Title","text":{"characters":"a","sharedStyle":{"id":"1","name":"Caption"}},"boundVariables":{"fill":"a"},"activeModes":{"c":"1"},"children":[]}]},
            {"id":"b","name":"Body","children":[]},{"id":"gone","name":"gone","children":[]}
        ]}));
        let next = fake(json!({"id":"1","name":"Card","children":[
            {"id":"b","name":"Body","children":[{"id":"txt","name":"Title","text":{"characters":"b","sharedStyle":{"id":"2","name":"Heading"}},"boundVariables":{"fill":"b"},"activeModes":{"c":"2"},"children":[]}]},
            {"id":"a","name":"Header","children":[]},{"id":"new","name":"New","children":[]}
        ]}));
        let report = compare(prev, next).unwrap();
        assert_eq!(report["added"][0]["id"], "new");
        assert_eq!(report["removed"][0]["id"], "gone");
        let delta = &report["changed"];
        assert_eq!(delta[0]["fields"][0]["field"], "order");
        assert_eq!(delta[2]["path"], "Card / Body / Title");
        for (field, old, new) in [
            ("parent", "a", "b"),
            ("activeModes.Theme", "Day", "Night"),
            ("boundVariables.fill", "Primary/500", "Primary/600"),
            ("text.characters", "a", "b"),
            ("text.sharedStyle", "Caption", "Heading"),
        ] {
            assert!(delta[2]["fields"]
                .as_array()
                .unwrap()
                .contains(&json!({"field":field,"before":old,"after":new})));
        }
    }

    #[test]
    fn same_named_captures_keep_independent_baselines_through_first_save_and_reopen() {
        use crate::{
            editor::create_blank_document,
            figma::{
                parser::{parse_fig_file, DocumentRole},
                roundtrip::save_document_to_fig_file,
            },
        };
        let repo = tempfile::tempdir().unwrap();
        let mut ws = WorkspaceState::empty();
        ws.target_repo_path = Some(repo.path().to_owned());
        for name in ["First", "Second"] {
            let mut doc =
                create_blank_document("Captura local.fig".into(), DocumentRole::Screen, None);
            doc.pages[0].children[0].name = name.into();
            ws.documents.push(doc);
        }
        let id = ws.documents[0].pages[0].children[0].id.clone();
        for i in 0..ws.documents.len() {
            let doc = ws.documents[i].id.clone();
            assert!(diff(&ws, &doc, &id).unwrap().is_none());
            save(&mut ws, &doc, &id).unwrap();
        }
        let check = |ws: &WorkspaceState, i: usize, before: &str| {
            let delta = diff(ws, &ws.documents[i].id, &id).unwrap().unwrap();
            assert!(delta["changed"][0]["fields"]
                .as_array()
                .unwrap()
                .contains(&json!({"field":"name","before":before,"after":"Edited"})));
        };
        for (i, name) in ["First", "Second"].into_iter().enumerate() {
            ws.documents[i].pages[0].children[0].name = "Edited".into();
            check(&ws, i, name);
            let path = repo.path().join(format!("{name}.fig"));
            save_document_to_fig_file(
                &ws.documents[i],
                &path,
                None,
                &Default::default(),
                &Default::default(),
            )
            .unwrap();
            assert!(ws
                .mark_document_saved(i, path.to_string_lossy().into_owned())
                .is_none());
            check(&ws, i, name);
            ws.documents[i] = parse_fig_file(&path, DocumentRole::Screen).unwrap();
        }
        check(&ws, 0, "First");
        check(&ws, 1, "Second");
        assert_eq!(
            fs::read_dir(repo.path().join(".figmify/baselines"))
                .unwrap()
                .count(),
            2
        );
    }

    #[test]
    fn first_save_in_the_original_project_keeps_its_mark_while_an_experiment_is_active() {
        use crate::workspace::Repository;
        let origin = tempfile::tempdir().unwrap();
        let experiment = tempfile::tempdir().unwrap();
        let mut ws = WorkspaceState::initialize_with_sample();
        let open = |ws: &mut WorkspaceState, root: &Path| {
            Repository::load(root.to_owned()).unwrap().apply(ws);
        };
        open(&mut ws, origin.path());
        let doc = ws.documents[1].id.clone();
        let frame = ws.documents[1].pages[0].children[0].id.clone();
        let name = ws.documents[1].pages[0].children[0].name.clone();
        save(&mut ws, &doc, &frame).unwrap();
        open(&mut ws, experiment.path());
        assert!(diff(&ws, &doc, &frame).unwrap().is_none());
        ws.documents[1].pages[0].children[0].name = "Edited".into();
        let path = origin.path().join("Tela.fig");
        fs::write(&path, "saved").unwrap();
        assert!(ws
            .mark_document_saved(1, path.to_string_lossy().into_owned())
            .is_none());
        assert!(diff(&ws, &doc, &frame).unwrap().is_none());
        open(&mut ws, origin.path());
        let delta = diff(&ws, &doc, &frame).unwrap().unwrap();
        assert_eq!(
            delta["changed"][0]["fields"][0],
            json!({
                "field":"name", "before":name, "after":"Edited"
            })
        );
    }

    #[test]
    fn saving_in_the_experiment_leaves_the_inactive_source_untouched() {
        let origin = tempfile::tempdir().unwrap();
        let experiment = tempfile::tempdir().unwrap();
        let mut ws = WorkspaceState::initialize_with_sample();
        let doc = ws.documents[1].id.clone();
        let frame = ws.documents[1].pages[0].children[0].id.clone();
        ws.target_repo_path = Some(origin.path().to_owned());
        save(&mut ws, &doc, &frame).unwrap();
        let original = origin
            .path()
            .join(pending_folder(&doc))
            .join(pending_name(&frame));
        let contents = fs::read(&original).unwrap();
        ws.target_repo_path = Some(experiment.path().to_owned());
        ws.documents[1].pages[0].children[0].name = "Experiment".into();
        save(&mut ws, &doc, &frame).unwrap();
        let path = experiment.path().join("Test.fig");
        fs::write(&path, "saved").unwrap();
        assert!(ws
            .mark_document_saved(1, path.to_string_lossy().into_owned())
            .is_some());
        assert_eq!(fs::read(original).unwrap(), contents);
        assert_eq!(
            diff(&ws, &doc, &frame).unwrap().unwrap()["changed"],
            json!([])
        );
    }

    #[cfg(unix)]
    #[test]
    fn migration_rejects_linked_destinations_and_reports_a_warning_after_save() {
        let repo = tempfile::tempdir().unwrap();
        let root = repo.path();
        let mut ws = WorkspaceState::initialize_with_sample();
        ws.target_repo_path = Some(root.to_owned());
        let doc = ws.documents[1].id.clone();
        let id = ws.documents[1].pages[0].children[0].id.clone();
        save(&mut ws, &doc, &id).unwrap();
        let path = root.join("Tela.fig");
        fs::write(&path, "preserved").unwrap();
        std::os::unix::fs::symlink(&path, root.join(saved_path(root, &path, &id))).unwrap();
        let path_str = path.to_string_lossy().into_owned();
        assert!(ws.mark_document_saved(1, path_str.clone()).is_some());
        assert_eq!(ws.documents[1].file_path, Some(path_str));
        assert_eq!(fs::read(&path).unwrap(), b"preserved");
    }

    #[test]
    fn baseline_is_project_scoped_atomic_and_survives_new_session_ids() {
        let repo = tempfile::tempdir().unwrap();
        let mut ws = WorkspaceState::initialize_with_sample();
        ws.target_repo_path = Some(repo.path().to_owned());
        ws.documents[1].file_path =
            Some(repo.path().join("Tela.fig").to_string_lossy().into_owned());
        let doc = ws.documents[1].id.clone();
        let id = ws.documents[1].pages[0].children[0].id.clone();
        assert!(diff(&ws, &doc, &id).unwrap().is_none());
        let before = json!(ws.history.status_map());
        save(&mut ws, &doc, &id).unwrap();
        assert_eq!(before, json!(ws.history.status_map()));
        ws.documents[1].id = "reopened".into();
        let unchanged = diff(&ws, "reopened", &id).unwrap().unwrap();
        assert_eq!(unchanged, json!({"added":[],"removed":[],"changed":[]}));
        ws.documents[1].pages[0].children[0].x += 5.;
        assert_ne!(diff(&ws, "reopened", &id).unwrap().unwrap(), unchanged);
        save(&mut ws, "reopened", &id).unwrap();
        assert_eq!(diff(&ws, "reopened", &id).unwrap().unwrap(), unchanged);
        assert_eq!(
            fs::read_dir(repo.path().join(".figmify/baselines"))
                .unwrap()
                .count(),
            1
        );
        #[cfg(unix)]
        {
            let other = tempfile::tempdir().unwrap();
            std::os::unix::fs::symlink(repo.path(), other.path().join(".figmify")).unwrap();
            ws.target_repo_path = Some(other.path().to_owned());
            assert!(save(&mut ws, "reopened", &id).is_err());
            assert!(diff(&ws, "reopened", &id).is_err());
        }
    }
}
