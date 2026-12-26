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
    let source = doc
        .file_path
        .as_deref()
        .map(Path::new)
        .map(|path| path.strip_prefix(root).unwrap_or(path))
        .unwrap_or(Path::new(&doc.name));
    let key = Sha256::digest(format!("{}\0{}", source.to_string_lossy(), node.id).as_bytes());
    let key: String = key.iter().map(|b| format!("{b:02x}")).collect();
    Ok((root, format!(".figmify/baselines/{key}.json"), doc, node))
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
    if file.metadata()?.len() > MAX_BYTES as u64 {
        return Err(AppError::InvalidInput("Baseline excede 64 MiB.".into()));
    }
    let before: Snapshot = serde_json::from_slice(&fs::read(file)?)?;
    compare(before, capture(&ws.documents, doc, node)?).map(Some)
}

fn save(ws: &WorkspaceState, doc_id: &str, node_id: &str) -> AppResult<()> {
    let (root, rel, doc, node) = target(ws, doc_id, node_id)?;
    let bytes = serde_json::to_vec(&capture(&ws.documents, doc, node)?)?;
    if bytes.len() > MAX_BYTES {
        return Err(AppError::InvalidInput(
            "A seleção excede 64 MiB. Escolha um frame menor.".into(),
        ));
    }
    write_scoped_bytes(root, &rel, &bytes).map_err(AppError::InvalidInput)?;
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
    tokio::task::spawn_blocking(move || save(&ws.lock(), &doc_id, &node_id))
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
    fn baseline_is_project_scoped_atomic_and_survives_new_session_ids() {
        let repo = tempfile::tempdir().unwrap();
        let mut ws = WorkspaceState::initialize_with_sample();
        ws.target_repo_path = Some(repo.path().to_owned());
        let doc = ws.documents[1].id.clone();
        let id = ws.documents[1].pages[0].children[0].id.clone();
        assert!(diff(&ws, &doc, &id).unwrap().is_none());
        let before = json!(ws.history.status_map());
        save(&ws, &doc, &id).unwrap();
        assert_eq!(before, json!(ws.history.status_map()));
        ws.documents[1].id = "reopened".into();
        let unchanged = diff(&ws, "reopened", &id).unwrap().unwrap();
        assert_eq!(unchanged, json!({"added":[],"removed":[],"changed":[]}));
        ws.documents[1].pages[0].children[0].x += 5.;
        assert_ne!(diff(&ws, "reopened", &id).unwrap().unwrap(), unchanged);
        save(&ws, "reopened", &id).unwrap();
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
            assert!(save(&ws, "reopened", &id).is_err());
            assert!(diff(&ws, "reopened", &id).is_err());
        }
    }
}
