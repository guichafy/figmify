//! What the window already has, so that a command answers only with what changed.
//!
//! Each answer names the revision it starts from. The window applies it to that revision or, when an
//! answer was lost, asks for the whole project again (`get_workspace_state`).

use super::{WorkspaceSnapshot, WorkspaceState};
use crate::figma::parser::{FigNode, ParsedFigDocument};
use crate::figma::prototype::visit_swap_targets;
use crate::figma::vectors::VectorPathData;
use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};

/// Shared by every project of the session: opening another one must never look like the next revision.
static REVISION: AtomicU64 = AtomicU64::new(1);

/// The last state sent to the window.
#[derive(Debug, Default)]
pub struct Sent {
    revision: Option<u64>,
    documents: Vec<SentDocument>,
    sections: Map<String, Value>,
}

#[derive(Debug)]
struct SentDocument {
    document: ParsedFigDocument,
    image_hashes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceUpdate {
    revision: u64,
    /// The revision this update applies to. `None` when it carries the whole project.
    base: Option<u64>,
    documents: Vec<DocumentUpdate>,
    /// The other parts of the project, only when they changed.
    sections: Map<String, Value>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct DocumentUpdate {
    id: String,
    fields: Map<String, Value>,
    /// The bytes go through the image protocol, only for the images on screen.
    #[serde(skip_serializing_if = "Option::is_none")]
    image_hashes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pages: Option<LayersUpdate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    internal_sets: Option<LayersUpdate>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LayersUpdate {
    /// Position each layer had in the previous list, when the list itself changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<Vec<Option<usize>>>,
    /// Position in the new list and what changed there.
    changed: Vec<(usize, LayerUpdate)>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
enum LayerUpdate {
    Added(Box<FigNode>),
    #[serde(rename_all = "camelCase")]
    Changed {
        /// Every field except the children.
        #[serde(skip_serializing_if = "Option::is_none")]
        own: Option<Value>,
        #[serde(skip_serializing_if = "Option::is_none")]
        children: Option<LayersUpdate>,
    },
}

impl FigNode {
    /// The layer without what is inside it. Exhaustive, so a new field cannot be left out of the updates.
    pub(crate) fn shell(&self) -> FigNode {
        let crate::figma::parser::Layer {
            id, doc_id, name, node_type, visible, locked, clips_content, layout_positioning, opacity,
            rotation, blend_mode, is_mask, constraints, x, y, width, height, corner_radius, corner_radii,
            fills, strokes, stroke_weight, effects, auto_layout, text, component_key, is_component_set,
            instance_ref, bound_variables, vector_paths, vector_network, active_mode_id, active_modes,
            variant_properties, component_prop_defs, component_prop_refs, interactions, flow_start, arc, mirror, grid, color_styles, live_control, conversions,
            children: _,
        } = &**self;
        FigNode::new(crate::figma::parser::Layer {
            id: id.clone(), doc_id: doc_id.clone(), name: name.clone(), node_type: node_type.clone(),
            visible: *visible, locked: *locked, clips_content: *clips_content,
            layout_positioning: layout_positioning.clone(), opacity: *opacity, rotation: *rotation,
            blend_mode: blend_mode.clone(), is_mask: *is_mask, constraints: constraints.clone(),
            x: *x, y: *y, width: *width, height: *height,
            corner_radius: *corner_radius, corner_radii: *corner_radii,
            fills: fills.clone(), strokes: strokes.clone(), stroke_weight: *stroke_weight,
            effects: effects.clone(), auto_layout: auto_layout.clone(), text: text.clone(),
            component_key: component_key.clone(), is_component_set: *is_component_set,
            instance_ref: instance_ref.clone(), bound_variables: bound_variables.clone(),
            vector_paths: vector_paths.clone(), vector_network: vector_network.clone(),
            active_mode_id: active_mode_id.clone(), active_modes: active_modes.clone(),
            variant_properties: variant_properties.clone(),
            component_prop_defs: component_prop_defs.clone(),
            component_prop_refs: component_prop_refs.clone(),
            interactions: interactions.clone(), flow_start: flow_start.clone(), arc: arc.clone(), mirror: *mirror, grid: grid.clone(), live_control: *live_control, conversions: conversions.clone(),
            color_styles: color_styles.clone(),
            children: Vec::new(),
        })
    }
}

impl ParsedFigDocument {
    /// The document without layers and images, which are compared apart.
    pub(crate) fn without_content(&self) -> ParsedFigDocument {
        ParsedFigDocument {
            id: self.id.clone(),
            name: self.name.clone(),
            file_path: self.file_path.clone(),
            role: self.role.clone(),
            figma_version: self.figma_version,
            magic: self.magic.clone(),
            node_count: self.node_count,
            pages: Default::default(),
            internal_sets: Vec::new(),
            components: self.components.clone(),
            variables: self.variables.clone(),
            styles: self.styles.clone(),
            variable_collections: self.variable_collections.clone(),
            closed_instances: self.closed_instances,
            images: HashMap::new(),
            thumbnail_data_uri: self.thumbnail_data_uri.clone(),
        }
    }
}

fn json(value: &impl Serialize) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

fn update_layer(old: &mut FigNode, new: &FigNode) -> Option<LayerUpdate> {
    if old == new {
        return None;
    }
    let mut children = std::mem::take(&mut old.children);
    let shell = new.shell();
    let own = (*old != shell).then(|| {
        let mut fields = json(&shell);
        // The window keeps the children it has.
        if let Some(fields) = fields.as_object_mut() {
            fields.remove("children");
        }
        fields
    });
    let inside = update_layers(&mut children, &new.children);
    *old = new.clone();
    Some(LayerUpdate::Changed { own, children: inside })
}

fn update_layers(old: &mut Vec<FigNode>, new: &[FigNode]) -> Option<LayersUpdate> {
    let same_list = old.len() == new.len() && old.iter().zip(new).all(|(a, b)| a.id == b.id);
    let mut positions: HashMap<&str, VecDeque<usize>> = HashMap::new();
    if !same_list {
        for (at, node) in old.iter().enumerate() {
            positions.entry(&node.id).or_default().push_back(at);
        }
    }
    let from: Vec<Option<usize>> = new
        .iter()
        .enumerate()
        .map(|(at, node)| {
            if same_list { Some(at) } else { positions.get_mut(node.id.as_str())?.pop_front() }
        })
        .collect();
    drop(positions);

    let mut previous: Vec<Option<FigNode>> = std::mem::take(old).into_iter().map(Some).collect();
    let mut changed = Vec::new();
    for (at, (node, before)) in new.iter().zip(&from).enumerate() {
        match before.and_then(|before| previous[before].take()) {
            Some(mut kept) => {
                if let Some(update) = update_layer(&mut kept, node) {
                    changed.push((at, update));
                }
                old.push(kept);
            }
            None => {
                changed.push((at, LayerUpdate::Added(Box::new(node.clone()))));
                old.push(node.clone());
            }
        }
    }
    (!same_list || !changed.is_empty()).then(|| LayersUpdate {
        from: (!same_list).then_some(from),
        changed,
    })
}

fn visit<'a>(nodes: impl IntoIterator<Item = &'a FigNode>, see: &mut impl FnMut(&'a FigNode)) {
    for node in nodes {
        see(node);
        visit(&node.children, see);
    }
}

/// The part of the internal library that the window shows: whole sets when a prototype swaps their
/// variants, only the names of the variants for the other sets in use.
fn library_in_use(doc: &ParsedFigDocument) -> Vec<FigNode> {
    let mut set_of: HashMap<&str, usize> = HashMap::new();
    for (at, root) in doc.internal_sets.iter().enumerate() {
        visit([root], &mut |node| {
            if node.node_type == "SYMBOL" {
                set_of.entry(&node.id).or_insert(at);
            }
        });
    }
    if set_of.is_empty() {
        return Vec::new();
    }
    let mut used = HashSet::new();
    let mut whole = HashSet::new();
    let mut pending: Vec<&FigNode> = doc.pages.iter().collect();
    while !pending.is_empty() {
        let mut found = Vec::new();
        visit(pending.drain(..), &mut |node| {
            if let Some(set) = node.instance_ref.as_ref().and_then(|i| set_of.get(i.symbol_id.as_deref()?)) {
                used.insert(*set);
            }
            for link in &node.interactions {
                visit_swap_targets(link, &mut |id| {
                    if let Some(set) = set_of.get(id) {
                        if whole.insert(*set) {
                            found.push(&doc.internal_sets[*set]);
                        }
                    }
                });
            }
        });
        pending = found;
    }
    doc.internal_sets
        .iter()
        .enumerate()
        .filter(|(at, set)| whole.contains(at) || (used.contains(at) && set.is_component_set))
        .map(|(at, set)| {
            if whole.contains(&at) {
                return set.clone();
            }
            let mut names = set.shell();
            names.children = set.children.iter().map(FigNode::shell).collect();
            names
        })
        .collect()
}

fn update_document(sent: Option<SentDocument>, doc: &ParsedFigDocument) -> (SentDocument, DocumentUpdate) {
    let first = sent.is_none();
    let mut kept = sent.unwrap_or_else(|| SentDocument {
        document: doc.without_content(),
        image_hashes: Vec::new(),
    });
    let mut fields = Map::new();
    macro_rules! send {
        ($($field:ident: $name:literal),+ $(,)?) => {
            // Exhaustive, so a new field cannot be left out of the updates.
            let ParsedFigDocument { id: _, pages: _, internal_sets: _, images: _, $($field: _),+ } = doc;
            $(if first || kept.document.$field != doc.$field {
                fields.insert($name.into(), json(&doc.$field));
                kept.document.$field = doc.$field.clone();
            })+
        };
    }
    send!(
        name: "name", file_path: "filePath", role: "role", figma_version: "figmaVersion", magic: "magic",
        node_count: "nodeCount", components: "components", variables: "variables", styles: "styles",
        variable_collections: "variableCollections", closed_instances: "closedInstances",
        thumbnail_data_uri: "thumbnailDataUri",
    );
    let mut image_hashes: Vec<String> = doc.images.keys().cloned().collect();
    image_hashes.sort_unstable();
    let new_images = first || kept.image_hashes != image_hashes;
    if new_images {
        kept.image_hashes.clone_from(&image_hashes);
    }
    let pages = if kept.document.pages.shared_with(&doc.pages) {
        None
    } else {
        let patch = update_layers(&mut kept.document.pages, &doc.pages);
        kept.document.pages = doc.pages.clone();
        patch
    };
    let update = DocumentUpdate {
        id: doc.id.clone(),
        fields,
        image_hashes: new_images.then_some(image_hashes),
        pages,
        internal_sets: update_layers(&mut kept.document.internal_sets, &library_in_use(doc)),
    };
    (kept, update)
}

impl WorkspaceState {
    /// What changed since the last answer. The first one carries the whole project.
    pub fn to_update(&self) -> WorkspaceUpdate {
        let mut sent = self.sent.lock();
        let mut known: HashMap<String, SentDocument> = std::mem::take(&mut sent.documents)
            .into_iter()
            .map(|kept| (kept.document.id.clone(), kept))
            .collect();
        let mut documents = Vec::new();
        for doc in &self.documents {
            let (kept, update) = update_document(known.remove(&doc.id), doc);
            sent.documents.push(kept);
            documents.push(update);
        }
        let mut sections = Map::new();
        if let Value::Object(all) = json(&self.to_snapshot_of(Vec::new())) {
            for (name, value) in all.into_iter().filter(|(name, _)| name != "documents") {
                if sent.sections.get(&name) != Some(&value) {
                    sent.sections.insert(name.clone(), value.clone());
                    sections.insert(name, value);
                }
            }
        }
        let revision = REVISION.fetch_add(1, Ordering::Relaxed);
        let base = sent.revision.replace(revision);
        WorkspaceUpdate { revision, base, documents, sections }
    }

    /// The whole project, for a window that has nothing yet or that lost an answer.
    pub fn to_full_update(&self) -> WorkspaceUpdate {
        *self.sent.lock() = Sent::default();
        self.to_update()
    }

    /// Everything at once, as tests and the template audit compare it.
    pub fn to_snapshot(&self) -> WorkspaceSnapshot {
        self.to_snapshot_of(self.documents.clone())
    }
}

/// The components of the open files that an instance can swap to, each one with its drawing and without
/// layers. With `preferred`, only those.
pub(crate) fn swap_options(documents: &[ParsedFigDocument], preferred: &[String]) -> Vec<FigNode> {
    fn drawing(node: &FigNode, paths: &mut Vec<VectorPathData>) {
        if !node.vector_paths.is_empty() {
            return paths.extend(node.vector_paths.iter().cloned());
        }
        node.children.iter().for_each(|child| drawing(child, paths));
    }
    let mut options = Vec::new();
    for doc in documents {
        visit(&doc.internal_sets, &mut |node| {
            let key = node.component_key.as_deref();
            let wanted = preferred.is_empty() || preferred.iter().any(|p| *p == node.id || Some(p.as_str()) == key);
            if node.node_type != "SYMBOL" || !wanted {
                return;
            }
            let mut paths = Vec::new();
            drawing(node, &mut paths);
            if !preferred.is_empty() || !paths.is_empty() {
                options.push(FigNode::new(crate::figma::parser::Layer { vector_paths: paths, ..node.shell().into_inner() }));
            }
        });
    }
    options
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::library::{execute_in_workspace, undo_in_workspace};

    /// The same rules as `src/lib/workspaceSync.ts`.
    fn apply_layers(old: &[Value], update: Option<&Value>) -> Vec<Value> {
        let Some(update) = update.filter(|u| !u.is_null()) else { return old.to_vec() };
        let mut list: Vec<Value> = match update.get("from") {
            Some(from) => from.as_array().unwrap().iter()
                .map(|at| at.as_u64().map_or(Value::Null, |at| old[at as usize].clone())).collect(),
            None => old.to_vec(),
        };
        for change in update["changed"].as_array().unwrap() {
            let at = change[0].as_u64().unwrap() as usize;
            if let Some(added) = change[1].get("added") {
                list[at] = added.clone();
                continue;
            }
            let changed = &change[1]["changed"];
            let children = apply_layers(list[at]["children"].as_array().unwrap(), changed.get("children"));
            if let Some(own) = changed.get("own") {
                list[at] = own.clone();
            }
            list[at]["children"] = children.into();
        }
        list
    }

    fn receive(window: &mut Option<(u64, Vec<Value>)>, update: &WorkspaceUpdate) {
        let update = json(update);
        let (revision, pages) = window.take().unwrap_or_default();
        assert_eq!(update["base"].as_u64().unwrap_or(0), revision);
        let docs = update["documents"].as_array().unwrap();
        let next = docs.iter().enumerate().map(|(at, doc)| {
            let old = pages.get(at).and_then(Value::as_array).cloned().unwrap_or_default();
            apply_layers(&old, doc.get("pages")).into()
        }).collect();
        *window = Some((update["revision"].as_u64().unwrap(), next));
    }

    #[test]
    fn edits_send_only_what_changed_and_rebuild_the_same_document() {
        let mut ws = WorkspaceState::initialize_with_sample();
        let mut window = None;
        let first = ws.to_update();
        let everything = json(&first).to_string().len();
        receive(&mut window, &first);
        let doc = ws.documents.iter().position(|d| d.pages[0].children.len() > 0 && d.pages[0].children[0].children.len() > 1).unwrap();
        let doc_id = ws.documents[doc].id.clone();
        let frame = ws.documents[doc].pages[0].children[0].clone();
        let layer = &frame.children[0];
        let requests = [
            serde_json::json!([{"op": "update_node", "nodeId": layer.id, "patch": {"x": layer.x + 7.0}}]),
            serde_json::json!([{"op": "duplicate_nodes", "nodeIds": [layer.id], "offsetX": 10.0, "offsetY": 10.0}]),
            serde_json::json!([{"op": "delete_nodes", "nodeIds": [frame.children[1].id]}]),
        ];
        for ops in requests {
            let request = serde_json::from_value(serde_json::json!({"docId": doc_id, "label": "Teste", "ops": ops})).unwrap();
            let WorkspaceState { documents, history, .. } = &mut ws;
            execute_in_workspace(documents, history, &request).unwrap();
            let update = ws.to_update();
            let size = json(&update).to_string().len();
            assert!(size < everything / 4, "{size} of {everything}");
            assert!(json(&update)["documents"].as_array().unwrap().iter().all(|d| d.get("imageHashes").is_none()));
            receive(&mut window, &update);
            assert_eq!(window.as_ref().unwrap().1[doc], json(&ws.documents[doc].pages));
        }
        for _ in 0..3 {
            let WorkspaceState { documents, history, .. } = &mut ws;
            undo_in_workspace(documents, history, &doc_id).unwrap();
            receive(&mut window, &ws.to_update());
            assert_eq!(window.as_ref().unwrap().1[doc], json(&ws.documents[doc].pages));
        }
        // Nothing changed: no layers and no sections.
        let idle = json(&ws.to_update());
        assert!(idle["sections"].as_object().unwrap().is_empty(), "{idle}");
        assert!(idle["documents"].as_array().unwrap().iter().all(|d| d["fields"].as_object().unwrap().is_empty() && d.get("pages").is_none()));
        // A window that lost an answer receives everything again.
        assert!(json(&ws.to_full_update())["base"].is_null());
    }

    #[test]
    fn layers_with_repeated_ids_or_another_order_are_rebuilt() {
        let mut node = WorkspaceState::initialize_with_sample().documents[0].pages[0].clone();
        node.children.clear();
        let named = |id: &str, name: &str| FigNode::new(crate::figma::parser::Layer { id: id.into(), name: name.into(), ..node.clone().into_inner() });
        let mut sent = vec![named("a", "1"), named("b", "2"), named("a", "3")];
        let mut window: Vec<Value> = sent.iter().map(json).collect();
        for next in [
            vec![named("a", "3"), named("a", "1"), named("c", "4"), named("b", "2")],
            vec![named("b", "2")],
            vec![],
            vec![named("a", "1"), named("a", "1")],
        ] {
            let update = json(&update_layers(&mut sent, &next));
            window = apply_layers(&window, Some(&update));
            assert_eq!(window, next.iter().map(json).collect::<Vec<_>>());
            assert_eq!(sent, next);
        }
    }

    #[test]
    fn the_library_travels_only_as_far_as_the_window_needs() {
        use crate::figma::prototype::{read_links, SWAP};
        use serde_json::json;

        let mut doc = WorkspaceState::initialize_with_sample().documents.remove(0);
        let mut base = doc.pages[0].clone();
        base.children.clear();
        let symbol = |id: &str| FigNode::new(crate::figma::parser::Layer {
            id: id.into(), node_type: "SYMBOL".into(), children: vec![base.clone()], ..base.clone().into_inner()
        });
        let set = |id: &str, variants: &[&str]| FigNode::new(crate::figma::parser::Layer {
            id: id.into(), is_component_set: true, children: variants.iter().map(|v| symbol(v)).collect(), ..base.clone().into_inner()
        });
        doc.internal_sets = vec![set("used", &["u1", "u2"]), set("played", &["1:1", "1:2"]), set("other", &["1:3"])];
        let instance = |of: &str| -> FigNode {
            let mut node = base.clone();
            node.instance_ref = Some(serde_json::from_value(serde_json::json!({
                "symbolId": of, "componentKey": null, "componentName": null, "resolution": "local",
                "sourceDocId": null, "overrides": {},
            })).unwrap());
            node
        };
        let swap = json!({ "connectionType": "INTERNAL_NODE", "navigationType": SWAP, "transitionNodeID": { "sessionID": 1, "localID": 2 } });
        let set_value = json!({ "connectionType": "SET_VARIABLE", "targetVariableID": { "sessionID": 1, "localID": 4 },
            "targetVariableValue": { "boolValue": true } });
        let navigate = json!({ "connectionType": "INTERNAL_NODE", "navigationType": "NAVIGATE", "transitionNodeID": { "sessionID": 1, "localID": 3 } });
        let branch = json!({ "connectionType": "CONDITIONAL", "conditionalActions": [
            { "condition": { "boolValue": false }, "actions": [navigate] }, { "actions": [swap] },
        ] });
        for actions in [
            json!([swap]),
            json!([set_value, swap]),
            json!([branch]),
            json!([set_value, { "connectionType": "CONDITIONAL", "conditionalActions": [{ "actions": [branch] }] }]),
        ] {
            let mut played = instance("1:1");
            played.interactions = read_links(&json!({ "prototypeInteractions": [{ "actions": actions }] }));
            doc.pages[0].children = vec![instance("u1"), played];
            let sets = library_in_use(&doc);
            assert_eq!(sets.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["used", "played"]);
            assert!(sets[0].children.iter().all(|v| v.children.is_empty()));
            assert_eq!(sets[1], doc.internal_sets[1], "{actions}");
        }
    }
}

#[cfg(test)]
mod benchmark {
    use super::*;
    use crate::editor::{
        create_blank_document,
        library::{execute_in_workspace, redo_in_workspace, undo_in_workspace},
    };
    use crate::figma::parser::DocumentRole;

    #[test]
    fn persistent_history_shares_untouched_branches_and_tracks_wire_bytes_at_10k() {
        let mut ws = WorkspaceState::empty();
        let mut doc = create_blank_document("Bench".into(), DocumentRole::Screen, None);
        let base = doc.pages[0].children[0].clone();
        let grid = &mut doc.pages[0].children[0];
        for r in 0..100 {
            let mut row = base.clone();
            row.id = format!("row{r}");
            for col in 0..100 {
                let mut cell = base.clone();
                cell.id = format!("n{r}-{col}");
                row.children.push(cell);
            }
            grid.children.push(row);
        }
        let mut untouched = base;
        untouched.id = "another-page".into();
        doc.pages.push(untouched);
        let doc_id = doc.id.clone();
        let initial = doc.pages.clone();
        ws.documents.push(doc);
        let first = ws.to_update();
        let full = serde_json::to_vec(&first).unwrap().len();
        let mut previous = first.revision;
        let mut max_wire = 0;
        let start = std::time::Instant::now();
        for i in 0..150 {
            let WorkspaceState {
                documents, history, ..
            } = &mut ws;
            if i < 50 {
                let request=serde_json::from_value(serde_json::json!({
                    "docId":doc_id,"label":"edit","ops":[{"op":"update_node","nodeId":format!("n{i}-30"),"patch":{"x":100+i}}]
                })).unwrap();
                execute_in_workspace(documents, history, &request).unwrap();
            } else if i < 100 {
                undo_in_workspace(documents, history, &doc_id).unwrap();
            } else {
                redo_in_workspace(documents, history, &doc_id).unwrap();
            }
            assert!(initial[1].shared_with(&documents[0].pages[1]));
            if i == 99 {
                assert!(initial.shared_with(&documents[0].pages));
                assert!(history.by_doc[&doc_id].mutated_node_ids.is_empty());
            }
            let patch = ws.to_update();
            max_wire = max_wire.max(serde_json::to_vec(&patch).unwrap().len());
            assert_eq!(patch.base, Some(previous));
            assert!(patch.revision > previous);
            previous = patch.revision;
        }
        let history = &ws.history.by_doc[&doc_id];
        assert_eq!(history.mutated_node_ids.len(), 50);
        assert!(history.deleted_node_ids.is_empty());
        let mut allocations = HashSet::new();
        fn visit(node: &FigNode, seen: &mut HashSet<usize>) {
            if seen.insert(&**node as *const _ as usize) {
                for child in &node.children {
                    visit(child, seen);
                }
            }
        }
        for entry in &history.undo_stack {
            for page in entry.before_pages.iter().chain(entry.after_pages.iter()) {
                visit(page, &mut allocations);
            }
        }
        eprintln!("10k: 50 edits + 50 undo + 50 redo in {:?}, full {full}, biggest patch {max_wire} bytes, {} retained layers",start.elapsed(),allocations.len());
        assert_eq!(allocations.len(), 10103 + 4 * 50);
        assert!(max_wire * 100 < full);
    }
}
