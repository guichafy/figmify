//! Walks the path of someone who imports a `.fig` from the Figma Community: create the project, edit,
//! read what the agent receives and save. It measures instead of asserting quality, so the same
//! numbers can be compared before and after a change. Run it with `pnpm audit:template`.
use super::project::ProjectRequest;
use super::WorkspaceState;
use crate::acp::turn;
use crate::code_connect::shadcn_match::discover_shadcn_entries;
use crate::design_systems::DesignSystemStore;
use crate::editor::{
    library::{execute_in_workspace, undo_in_workspace},
    TransactionRequest,
};
use crate::figma::{
    image_recovery::{missing, references},
    parser::{parse_fig_file_with_archive, DocumentRole, FigNode, ParsedFigDocument},
    roundtrip::save_document_to_fig_file,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::time::Instant;

const PROFILE: &str = "shadcn-ui";

struct Clock(BTreeMap<&'static str, u128>);

impl Clock {
    fn time<T>(&mut self, step: &'static str, action: impl FnOnce() -> T) -> T {
        let start = Instant::now();
        let result = action();
        let ms = start.elapsed().as_millis();
        eprintln!("[audit] {step}: {ms} ms");
        self.0.insert(step, ms);
        result
    }
}

fn nodes(doc: &ParsedFigDocument) -> Vec<&FigNode> {
    let mut all = Vec::new();
    let mut pending: Vec<_> = doc.pages.iter().collect();
    while let Some(node) = pending.pop() {
        pending.extend(&node.children);
        all.push(node);
    }
    all
}

fn count(values: impl Iterator<Item = String>) -> BTreeMap<String, usize> {
    let mut total = BTreeMap::new();
    for value in values {
        *total.entry(value).or_default() += 1;
    }
    total
}

fn bytes(value: &impl serde::Serialize) -> usize {
    serde_json::to_vec(value).unwrap().len()
}

/// Where each image that the file does not contain is used, so a report can point at the layer.
fn missing_images(doc: &ParsedFigDocument) -> Vec<Value> {
    let absent = missing(doc);
    let mut found = Vec::new();
    for (place, roots) in [("page", doc.pages.as_slice()), ("library", doc.internal_sets.as_slice())] {
        for root in roots {
            let mut pending = vec![(root, true)];
            while let Some((node, shown)) = pending.pop() {
                let shown = shown && node.visible;
                pending.extend(node.children.iter().map(|child| (child, shown)));
                for paint in node.fills.iter().chain(&node.strokes) {
                    if let Some(hash) = paint.image_hash.as_ref().filter(|h| absent.contains(*h)) {
                        found.push(json!({
                            "hash": hash, "in": place, "root": root.name, "layer": node.name, "id": node.id,
                            "shown": shown && paint.visible && paint.opacity > 0.0,
                        }));
                    }
                }
            }
        }
    }
    found
}

/// Instances without a single layer, which appear on the Canvas and in the IR as blank boxes.
fn empty_instances(root: &FigNode) -> (usize, usize) {
    let (mut instances, mut empty) = (0, 0);
    let mut pending = vec![root];
    while let Some(node) = pending.pop() {
        pending.extend(&node.children);
        if node.instance_ref.is_some() {
            instances += 1;
            empty += usize::from(node.children.is_empty());
        }
    }
    (instances, empty)
}

fn internal_layers(doc: &ParsedFigDocument) -> usize {
    let mut total = 0;
    let mut pending: Vec<_> = doc.internal_sets.iter().collect();
    while let Some(node) = pending.pop() {
        pending.extend(&node.children);
        total += 1;
    }
    total
}

/// Compares the file with the copy saved without edits. Ids and order must match, because edits,
/// history and links use them. It reuses the copy, since one more read would raise the peak memory.
fn repeatability(first: &ParsedFigDocument, second: &ParsedFigDocument) -> Value {
    let (a, b) = (nodes(first), nodes(second));
    let ids: HashSet<_> = a.iter().map(|n| &n.id).collect();
    let order = |doc: &ParsedFigDocument| {
        doc.variables
            .iter()
            .map(|v| v.id.clone())
            .collect::<Vec<_>>()
    };
    json!({
        "layers": [a.len(), b.len()],
        "changedLayerIds": b.iter().filter(|n| !ids.contains(&n.id)).count(),
        "internalLayers": [internal_layers(first), internal_layers(second)],
        "sameVariableOrder": order(first) == order(second),
    })
}

fn guid(value: &Value) -> Option<(u64, u64)> {
    Some((value["sessionID"].as_u64()?, value["localID"].as_u64()?))
}

/// Count source features independently of the renderer. Keep the original JSON key for older reports.
fn source_features(raw: &Value) -> Value {
    let layers = raw["nodeChanges"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let styles: HashMap<_, _> = layers
        .iter()
        .filter(|n| n["styleType"] == "TEXT")
        .filter_map(|n| Some((guid(&n["guid"])?, n)))
        .collect();
    let total = |test: &dyn Fn(&Value) -> bool| layers.iter().filter(|n| test(n)).count();
    let number = |value: &Value, default: f64| value.as_f64().unwrap_or(default);
    json!({
        "mirrored": total(&|n| {
            let m = |key: &str| number(&n["transform"][key], 0.0);
            m("m00") * m("m11") - m("m01") * m("m10") < -0.001
        }),
        "arcs": total(&|n| {
            let arc = &n["arcData"];
            let sweep = number(&arc["endingAngle"], std::f64::consts::TAU) - number(&arc["startingAngle"], 0.0);
            n["type"] == "ELLIPSE" && !arc.is_null()
                && (number(&arc["innerRadius"], 0.0) > 0.0 || sweep.abs() < std::f64::consts::TAU - 0.01)
        }),
        // A shared text style wins over the size saved in the layer.
        "textStyleDiffers": total(&|n| {
            guid(&n["styleIdForText"]["guid"]).and_then(|id| styles.get(&id)).is_some_and(|style| {
                n["type"] == "TEXT" && (n["fontSize"] != style["fontSize"] || n["fontName"]["style"] != style["fontName"]["style"])
            })
        }),
        "severalFills": total(&|n| {
            n["fillPaints"].as_array().is_some_and(|p| p.iter().filter(|p| p["visible"] != false).count() > 1)
        }),
    })
}

/// Each screen as **Implementar** describes it to the agent.
fn screens(ws: &WorkspaceState, doc: &ParsedFigDocument) -> Vec<Value> {
    let tools = crate::mcp_server::code_tool_names();
    let mut found = Vec::new();
    for page in &doc.pages {
        for frame in &page.children {
            let start = Instant::now();
            let ir = turn::selection(ws, &doc.id, &frame.id).unwrap();
            let elapsed = start.elapsed().as_millis();
            let (layers_with_master, empty) = empty_instances(frame);
            let prompt = turn::prompt(
                crate::acp::turn::Mode::Code,
                "",
                "",
                Some((&doc.id, &ir)),
                &tools,
                "",
            );
            found.push(json!({
                "page": page.name, "frame": frame.name, "type": frame.node_type,
                "width": frame.width, "height": frame.height,
                "irMs": elapsed,
                "irNodes": ir.audit.total_nodes,
                "irJsonBytes": bytes(&ir),
                "markdownBytes": ir.llm_markdown.len(),
                "agentGetsWholeMarkdown": prompt.ends_with(&ir.llm_markdown),
                "agentGetsCompactIr": prompt.contains("\nIR compacta. Combine cada nó"),
                "agentGetsWholeStructure": !prompt.contains("[IR parcial"),
                "allInstances": layers_with_master,
                "emptyInstances": empty,
                "instances": ir.audit.total_instances,
                "mapped": ir.audit.mapped_instances,
                "coverage": ir.audit.coverage_percent,
                "unmapped": count(ir.audit.unmapped_components.iter().map(|c| c.figma_name.clone())),
                "boundTokens": ir.audit.bound_tokens_count,
                "hardcoded": ir.audit.hardcoded_values_count,
            }));
        }
    }
    found
}

#[test]
#[ignore = "FIGMIFY_FIG"]
fn community_template_journey() {
    let source = PathBuf::from(
        std::env::var_os("FIGMIFY_FIG")
            .expect("Defina FIGMIFY_FIG com o caminho de um .fig local."),
    );
    let temp = tempfile::tempdir().unwrap();
    let mut clock = Clock(BTreeMap::new());
    let request: ProjectRequest = serde_json::from_value(json!({
        "kind": "create", "parent": temp.path(), "name": "Projeto", "profileId": PROFILE,
        "source": {"mode": "figma", "path": source},
    }))
    .unwrap();
    let mut ws = clock
        .time("createProject", || {
            request.load(&DesignSystemStore::with_builtin_presets())
        })
        .expect("O projeto não foi criado.");
    let doc = ws
        .documents
        .iter()
        .find(|d| d.role == DocumentRole::Screen)
        .unwrap()
        .clone();
    let all = nodes(&doc);

    // What a command costs: opening the project sends all of it, and an edit only what changed.
    let first = clock.time("firstUpdate", || bytes(&ws.to_full_update()));
    // For looking into a layer, or for opening the real document in the interface.
    if let Some(path) = std::env::var_os("FIGMIFY_AUDIT_SNAPSHOT") {
        std::fs::write(path, serde_json::to_vec(&ws.to_snapshot()).unwrap()).unwrap();
    }
    let image_bytes: usize = doc.images.values().map(String::len).sum();
    let used = references(&doc);
    let used_bytes: usize = doc
        .images
        .iter()
        .filter(|(hash, _)| used.contains(*hash))
        .map(|(_, uri)| uri.len())
        .sum();

    let layer = all
        .iter()
        .find(|n| n.node_type == "TEXT" && !n.id.contains('/'))
        .or_else(|| all.iter().find(|n| n.node_type == "FRAME"))
        .expect("O arquivo não tem camadas.");
    let edit: TransactionRequest = serde_json::from_value(json!({
        "docId": doc.id, "label": "Mover camada",
        "ops": [{"op": "update_node", "nodeId": layer.id, "patch": {"x": layer.x + 1.0}}],
    }))
    .unwrap();
    let WorkspaceState {
        documents, history, ..
    } = &mut ws;
    let mut edit_bytes = 0;
    clock
        .time("editOneLayer", || {
            execute_in_workspace(documents, history, &edit)
        })
        .unwrap();
    clock
        .time("updateAfterEdit", || edit_bytes = bytes(&ws.to_update()));
    let WorkspaceState { documents, history, .. } = &mut ws;
    clock
        .time("undo", || undo_in_workspace(documents, history, &doc.id))
        .unwrap();

    let agent_snapshot = temp.path().join("agent.json");
    clock
        .time("agentSnapshotFile", || {
            crate::mcp_server::persist_read_only_snapshot(&ws, &agent_snapshot)
        })
        .unwrap();
    let agent_bytes = std::fs::metadata(&agent_snapshot).unwrap().len();
    crate::mcp_server::remove_snapshot(&agent_snapshot);

    let tokens = clock.time("tokens", || ws.design_tokens());
    let suggestions = clock.time("discoverCodeConnect", || {
        let ds = ws.active_ds();
        discover_shadcn_entries(
            &ws.documents,
            &ds.code_connect,
            &ws.component_catalog().local_components,
        )
    });
    let screens = clock.time("allScreensIr", || screens(&ws, &doc));

    // Saving without edits must not change the layers.
    let saved = temp.path().join("saved.fig");
    let none = HashSet::new();
    clock
        .time("save", || {
            save_document_to_fig_file(&doc, &saved, ws.raw_archives.get(&doc.id), &none, &none)
        })
        .unwrap();
    let (reopened, _) = clock
        .time("reopen", || {
            parse_fig_file_with_archive(&saved, DocumentRole::Screen)
        })
        .unwrap();

    let repeatability = repeatability(&doc, &reopened);
    let texts: Vec<_> = all.iter().filter_map(|n| n.text.as_ref()).collect();
    let report = json!({
        "source": {
            "file": source.file_name().unwrap().to_string_lossy(),
            "bytes": std::fs::metadata(&source).unwrap().len(),
            "release": !cfg!(debug_assertions),
        },
        "ms": clock.0,
        "payload": {
            "firstUpdateBytes": first,
            "editUpdateBytes": edit_bytes,
            "imageBytes": image_bytes,
            "agentSnapshotBytes": agent_bytes,
            "images": doc.images.len(),
            "imagesUsed": used.len(),
            "imagesUsedBytes": used_bytes,
            "imagesMissing": missing(&doc).len(),
            "missing": missing_images(&doc),
        },
        "document": {
            "nodes": doc.node_count,
            "closedInstances": doc.closed_instances,
            "repeatability": repeatability,
            "unsupported": source_features(&ws.raw_archives[&doc.id].raw_message),
            "pages": doc.pages.iter().map(|p| json!({
                "name": p.name, "items": p.children.len(),
                "first": p.children.first().map(|f| &f.name),
            })).collect::<Vec<_>>(),
            "types": count(all.iter().map(|n| n.node_type.clone())),
            "instanceResolution": count(all.iter().filter_map(|n| n.instance_ref.as_ref()).map(|i| i.resolution.clone())),
            "components": doc.components.len(),
            "variables": doc.variables.len(),
            "collections": doc.variable_collections.iter().map(|c| json!({
                "name": c.name, "modes": c.modes.iter().map(|m| &m.name).collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "styles": count(doc.styles.iter().map(|s| s.style_type.clone())),
            "fonts": count(texts.iter().map(|t| t.font_family.clone())),
            "paints": count(all.iter().flat_map(|n| n.fills.iter().chain(&n.strokes)).filter(|p| p.visible).map(|p| p.paint_type.clone())),
            "effects": count(all.iter().flat_map(|n| &n.effects).filter(|e| e.visible).map(|e| e.effect_type.clone())),
        },
        "tokens": {
            "total": tokens.tokens.len(),
            "inUse": tokens.tokens.iter().filter(|t| t.in_use).map(|t| &t.name).collect::<Vec<_>>(),
            "bySource": count(tokens.tokens.iter().map(|t| t.source_kind.clone())),
            "cssBytes": tokens.css_variables.len(),
            "sample": tokens.tokens.iter().take(12).map(|t| json!([t.name, t.css_var, t.value])).collect::<Vec<_>>(),
        },
        "codeConnect": {
            "suggested": suggestions.iter().map(|e| json!([e.figma_name_pattern, e.component_name])).collect::<Vec<_>>(),
            "componentNames": doc.components.iter().map(|c| &c.name).collect::<std::collections::BTreeSet<_>>(),
        },
        "screens": screens,
        "roundTrip": {
            "nodes": [doc.node_count, reopened.node_count],
            "images": [doc.images.len(), reopened.images.len()],
            "bytes": std::fs::metadata(&saved).unwrap().len(),
        },
    });
    let text = serde_json::to_string_pretty(&report).unwrap();
    match std::env::var_os("FIGMIFY_AUDIT_OUT") {
        Some(out) => std::fs::write(out, text).unwrap(),
        None => println!("{text}"),
    }
    assert_eq!(
        doc.node_count, reopened.node_count,
        "As camadas mudaram após salvar e reabrir."
    );
    assert_eq!(
        doc.images.len(),
        reopened.images.len(),
        "As imagens mudaram após salvar e reabrir."
    );
}
