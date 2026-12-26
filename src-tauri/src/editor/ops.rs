//! Canonical `EditorOp` command schema and scene graph mutation engine.
//!
//! Every visual edit — canvas drag/resize, inspector tweak, keyboard shortcut,
//! Devin MCP write tool, or future Level-3 CRDT peer op — executes through these
//! structured operations so Undo/Redo, Auto Layout (`taffy`), and `.fig` Round-Trip
//! patching stay 100% consistent.

use crate::editor::layout::recompute_document_layouts;
use crate::error::{AppError, AppResult};
use crate::figma::parser::{
    is_instance_layer, AutoLayout, Effect, FigNode, InstanceRef, Paint, ParsedFigDocument, RgbaColor, TextStyle,
};
use crate::figma::prototype::{self, FlowStart, PrototypeLink};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodePositionDelta {
    pub node_id: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub absolute: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateNodeSpec {
    pub name: Option<String>,
    /// FRAME | RECTANGLE | ELLIPSE | TEXT | LINE | GROUP | INSTANCE | VECTOR
    pub node_type: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub corner_radius: f64,
    #[serde(default)]
    pub fills: Option<Vec<Paint>>,
    #[serde(default)]
    pub strokes: Option<Vec<Paint>>,
    #[serde(default)]
    pub stroke_weight: Option<f64>,
    #[serde(default)]
    pub effects: Option<Vec<Effect>>,
    #[serde(default)]
    pub auto_layout: Option<AutoLayout>,
    #[serde(default)]
    pub text: Option<TextStyle>,
    #[serde(default)]
    pub clips_content: Option<bool>,
    #[serde(default)]
    pub layout_positioning: Option<String>,
    pub grid: Option<Box<crate::figma::grid::Grid>>,
    pub live_control: Option<bool>,
    #[serde(default)]
    pub component_key: Option<String>,
    #[serde(default)]
    pub instance_ref: Option<InstanceRef>,
    #[serde(default)]
    pub bound_variables: Option<HashMap<String, String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextPatch {
    pub characters: Option<String>,
    pub font_family: Option<String>,
    pub font_style: Option<String>,
    pub font_weight: Option<u32>,
    pub font_size: Option<f64>,
    pub line_height: Option<f64>,
    pub letter_spacing: Option<f64>,
    pub text_align: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NodePatch {
    pub name: Option<String>,
    pub visible: Option<bool>,
    pub locked: Option<bool>,
    pub clips_content: Option<bool>,
    pub layout_positioning: Option<String>,
    pub grid: Option<Box<crate::figma::grid::Grid>>,
    pub live_control: Option<bool>,
    pub opacity: Option<f64>,
    pub rotation: Option<f64>,
    pub blend_mode: Option<String>,
    pub is_mask: Option<bool>,
    pub active_mode_id: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub corner_radius: Option<f64>,
    pub corner_radii: Option<[f64; 4]>,
    pub fills: Option<Vec<Paint>>,
    pub strokes: Option<Vec<Paint>>,
    pub stroke_weight: Option<f64>,
    pub effects: Option<Vec<Effect>>,
    pub auto_layout: Option<AutoLayout>,
    #[serde(default)]
    pub clear_auto_layout: bool,
    pub text: Option<TextPatch>,
    pub bound_variables: Option<HashMap<String, String>>,
    /// Replaces the prototype links of the layer.
    pub interactions: Option<Vec<PrototypeLink>>,
    pub flow_start: Option<FlowStart>,
    #[serde(default)]
    pub clear_flow_start: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariableUpdate {
    pub collection_name: String,
    pub variable_name: String,
    /// "COLOR" | "FLOAT" | "STRING"
    pub value_type: String,
    pub mode_values: HashMap<String, Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum EditorOp {
    /// Internal validated payloads only. Neither IPC nor agents may supply arbitrary scene trees.
    #[serde(skip)]
    ImportFrame {
        page_id: String,
        frame: Box<FigNode>,
        replace_id: Option<String>,
    },
    #[serde(skip)]
    RecordConversion {
        page_id: String,
        key: String,
        record: crate::figma::parser::Conversion,
    },
    CreateNode {
        #[serde(rename = "parentId")]
        parent_id: String,
        index: Option<usize>,
        spec: CreateNodeSpec,
    },
    UpdateNode {
        #[serde(rename = "nodeId")]
        node_id: String,
        patch: NodePatch,
    },
    MoveNodes {
        moves: Vec<NodePositionDelta>,
    },
    ResizeNode {
        #[serde(rename = "nodeId")]
        node_id: String,
        x: f64,
        y: f64,
        width: f64,
        height: f64,
    },
    DeleteNodes {
        #[serde(rename = "nodeIds")]
        node_ids: Vec<String>,
    },
    DuplicateNodes {
        #[serde(rename = "nodeIds")]
        node_ids: Vec<String>,
        #[serde(rename = "offsetX")]
        offset_x: Option<f64>,
        #[serde(rename = "offsetY")]
        offset_y: Option<f64>,
    },
    ReparentNode {
        #[serde(rename = "nodeId")]
        node_id: String,
        #[serde(rename = "newParentId")]
        new_parent_id: String,
        index: Option<usize>,
    },
    GroupNodes {
        #[serde(rename = "nodeIds")]
        node_ids: Vec<String>,
        name: Option<String>,
    },
    UngroupNode {
        #[serde(rename = "nodeId")]
        node_id: String,
    },
    ToggleAutoLayout {
        #[serde(rename = "nodeId")]
        node_id: String,
        enabled: bool,
        direction: Option<String>,
    },
    BindFillToken {
        #[serde(rename = "nodeId")]
        node_id: String,
        #[serde(rename = "tokenName")]
        token_name: Option<String>,
        color: Option<RgbaColor>,
    },
    InsertDsComponent {
        #[serde(rename = "parentId")]
        parent_id: String,
        #[serde(rename = "componentName")]
        component_name: String,
        #[serde(rename = "figmaName")]
        figma_name: String,
        #[serde(rename = "componentKey")]
        component_key: Option<String>,
        x: f64,
        y: f64,
        width: Option<f64>,
        height: Option<f64>,
        #[serde(rename = "primaryHex")]
        primary_hex: Option<String>,
        #[serde(rename = "labelText")]
        label_text: Option<String>,
        #[serde(rename = "tokenName")]
        token_name: Option<String>,
    },
    CreatePage {
        name: String,
    },
    RenamePage {
        #[serde(rename = "pageId")]
        page_id: String,
        name: String,
    },
    CreateComponent {
        #[serde(rename = "nodeId")]
        node_id: String,
        name: Option<String>,
    },
    CreateComponentSet {
        #[serde(rename = "nodeId")]
        node_id: String,
        name: Option<String>,
    },
    AddVariantToSet {
        #[serde(rename = "setId")]
        set_id: String,
        #[serde(rename = "variantProps")]
        variant_props: HashMap<String, String>,
    },
    DetachInstance {
        #[serde(rename = "nodeId")]
        node_id: String,
    },
    SetVariableMode {
        #[serde(rename = "nodeId")]
        node_id: String,
        #[serde(rename = "modeId")]
        mode_id: String,
    },
    SetCollectionMode {
        /// Disambiguate duplicate collection GUIDs in a reviewed workspace transaction.
        #[serde(skip)]
        library_id: Option<String>,
        #[serde(rename = "nodeId")]
        node_id: String,
        #[serde(rename = "collectionId")]
        collection_id: String,
        #[serde(rename = "modeId")]
        mode_id: String,
    },
    /// Generated from a validated kit definition. External callers cannot replace collections.
    #[serde(skip)]
    ExtendVariableCollection {
        collection: crate::figma::parser::VariableCollection,
    },
    UpdateDocumentVariables {
        updates: Vec<VariableUpdate>,
        #[serde(default, rename = "createMissing")]
        create_missing: bool,
    },
    SetInstanceProperty {
        #[serde(rename = "nodeId")]
        node_id: String,
        #[serde(rename = "propName")]
        prop_name: String,
        value: Value,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyOpsOutcome {
    pub created_node_ids: Vec<String>,
    pub mutated_node_ids: Vec<String>,
    pub deleted_node_ids: Vec<String>,
    pub primary_selected_id: Option<String>,
}

/// Allocate the next unique Figma-style `session:local` GUID inside `doc`.
pub fn allocate_next_guid(doc: &ParsedFigDocument) -> String {
    let mut max_local: u64 = 100;
    fn walk(n: &FigNode, max_local: &mut u64) {
        // Local tracks, links and layers share the same GUID sequence.
        let tracks = n.grid.iter().flat_map(|g| g.rows.iter().chain(&g.columns))
            .map(|t| &t.id).filter(|id| id.starts_with("1:"));
        for id in std::iter::once(&n.id).chain(n.interactions.iter().map(|link| &link.id)).chain(tracks) {
            if let Some((_, local_s)) = id.split_once(':') {
                if let Ok(local) = local_s.parse::<u64>() {
                    if local > *max_local {
                        *max_local = local;
                    }
                }
            }
        }
        for c in &n.children {
            walk(c, max_local);
        }
    }
    for p in &doc.pages {
        walk(p, &mut max_local);
    }
    format!("1:{}", max_local + 1)
}

/// Parse a `#RRGGBB` or `#RRGGBBAA` hex string into `RgbaColor`.
pub fn parse_hex_color(hex: &str) -> Option<RgbaColor> {
    let clean = hex.trim().trim_start_matches('#');
    if !clean.is_ascii() {
        return None;
    }
    if clean.len() == 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).ok()? as f64 / 255.0;
        let g = u8::from_str_radix(&clean[2..4], 16).ok()? as f64 / 255.0;
        let b = u8::from_str_radix(&clean[4..6], 16).ok()? as f64 / 255.0;
        Some(RgbaColor { r, g, b, a: 1.0 })
    } else if clean.len() == 8 {
        let r = u8::from_str_radix(&clean[0..2], 16).ok()? as f64 / 255.0;
        let g = u8::from_str_radix(&clean[2..4], 16).ok()? as f64 / 255.0;
        let b = u8::from_str_radix(&clean[4..6], 16).ok()? as f64 / 255.0;
        let a = u8::from_str_radix(&clean[6..8], 16).ok()? as f64 / 255.0;
        Some(RgbaColor { r, g, b, a })
    } else {
        None
    }
}

/// An instance of the file follows its component, so only the look of its layers can change.
/// Saving has nowhere to put a layer added, removed or moved there, and it would be lost.
fn check_instance_structure(doc: &ParsedFigDocument, op: &EditorOp) -> AppResult<()> {
    let follows = |id: &String| is_instance_layer(id) || find_node_ref(doc, id)
        .is_some_and(|node| node.node_type == "INSTANCE" && node.children.iter().any(|child| is_instance_layer(&child.id)));
    let inside = |id: &String| is_instance_layer(id);
    let blocked = match op {
        EditorOp::CreateNode { parent_id, .. } | EditorOp::InsertDsComponent { parent_id, .. } => follows(parent_id),
        EditorOp::ReparentNode { node_id, new_parent_id, .. } => inside(node_id) || follows(new_parent_id),
        EditorOp::DuplicateNodes { node_ids, .. } | EditorOp::GroupNodes { node_ids, .. } => node_ids.iter().any(inside),
        EditorOp::UngroupNode { node_id } => follows(node_id),
        EditorOp::CreateComponent { node_id, .. } | EditorOp::CreateComponentSet { node_id, .. }
        | EditorOp::DetachInstance { node_id } => inside(node_id),
        _ => false,
    };
    if blocked {
        return Err(AppError::InvalidInput(
            "As camadas de uma instância seguem o componente. Desvincule a instância para mudar a estrutura dela.".into(),
        ));
    }
    Ok(())
}

/// The layers of an instance become ordinary ones when it stops following the component.
pub(crate) fn own_instance_layers(doc: &mut ParsedFigDocument, node_id: &str) {
    let mut next = next_local_counter(doc);
    let Some(node) = find_node_mut(doc, node_id) else { return };
    for child in node.children.iter_mut().filter(|child| is_instance_layer(&child.id)) {
        reassign_guids_recursive(child, &mut next);
    }
}

/// Apply a list of `EditorOp`s to `doc`, recompute `taffy` Auto Layouts, and refresh `node_count`.
pub fn apply_ops_to_document(
    doc: &mut ParsedFigDocument,
    ops: &[EditorOp],
) -> AppResult<ApplyOpsOutcome> {
    apply_ops_with_libraries(doc, ops, &[])
}

pub(super) fn apply_ops_with_libraries(
    doc: &mut ParsedFigDocument,
    ops: &[EditorOp],
    libraries: &[ParsedFigDocument],
) -> AppResult<ApplyOpsOutcome> {
    let mut outcome = ApplyOpsOutcome::default();

    for op in ops {
        check_instance_structure(doc, op)?;
        match op {
            EditorOp::ImportFrame { page_id, frame, replace_id } => {
                let page = doc.pages.iter_mut().find(|n| n.id == *page_id && !n.locked)
                    .ok_or_else(|| AppError::InvalidInput("Escolha uma página editável.".into()))?;
                let mut root = *frame.clone();
                fn ids(node: &FigNode, out: &mut Vec<String>) {
                    out.push(node.id.clone());
                    for child in &node.children { ids(child, out); }
                }
                if let Some(id) = replace_id {
                    let old = page.children.iter_mut().find(|n| n.id == *id && !n.locked)
                        .ok_or_else(|| AppError::InvalidInput("A camada foi movida ou está bloqueada.".into()))?;
                    for child in &old.children { ids(child, &mut outcome.deleted_node_ids); }
                    root.id = old.id.clone();
                    root.x = old.x;
                    root.y = old.y;
                    root.component_key = old.component_key.clone();
                    root.interactions = old.interactions.clone();
                    root.flow_start = old.flow_start.clone();
                    for child in &root.children { ids(child, &mut outcome.created_node_ids); }
                    *old = root;
                } else {
                    ids(&root, &mut outcome.created_node_ids);
                    page.children.push(root);
                }
                let id = replace_id.as_ref().unwrap_or(&frame.id);
                if outcome.created_node_ids.len() + usize::from(replace_id.is_some()) > 128 {
                    return Err(AppError::InvalidInput("A importação excede 128 camadas.".into()));
                }
                outcome.mutated_node_ids.extend(outcome.created_node_ids.iter().cloned());
                outcome.mutated_node_ids.push(id.clone());
                outcome.primary_selected_id = Some(id.clone());
            }
            EditorOp::RecordConversion { page_id, key, record } => {
                let page = doc.pages.iter_mut().find(|n| n.id == *page_id && !n.locked)
                    .ok_or_else(|| AppError::InvalidInput("Escolha uma página editável.".into()))?;
                let records = page.conversions.get_or_insert_with(Default::default);
                records.insert(key.clone(), record.clone());
                if serde_json::to_vec(records).map_or(true, |s| s.len() > 512 * 1024) {
                    return Err(AppError::InvalidInput("Limite de conversões por página atingido.".into()));
                }
                outcome.mutated_node_ids.push(page_id.clone());
            }
            EditorOp::CreateNode {
                parent_id,
                index,
                spec,
            } => {
                if let Some(grid) = &spec.grid { grid.validate()?; }
                let new_id = allocate_next_guid(doc);
                let node = build_node_from_spec(new_id.clone(), doc.id.clone(), spec);
                insert_child_node(doc, parent_id, *index, node)?;
                outcome.created_node_ids.push(new_id.clone());
                outcome.mutated_node_ids.push(new_id.clone());
                outcome.primary_selected_id = Some(new_id);
            }

            EditorOp::UpdateNode { node_id, patch } => {
                if let Some(grid) = &patch.grid { grid.validate()?; }
                if patch.interactions.is_some() || patch.flow_start.is_some() {
                    prototype::update(doc, node_id, patch.interactions.as_deref(), patch.flow_start.as_ref())?;
                }
                let parent_has_al = parent_has_auto_layout(doc, node_id);
                let target = find_node_mut(doc, node_id).ok_or_else(|| {
                    AppError::NotFound(format!("Node '{}' not found", node_id))
                })?;
                apply_node_patch(target, patch);
                // If the user explicitly edited X/Y on a child inside an Auto Layout parent,
                // switch to ABSOLUTE positioning so taffy does not silently snap it back!
                if parent_has_al
                    && patch.layout_positioning.is_none()
                    && (patch.x.is_some() || patch.y.is_some())
                {
                    target.layout_positioning = "ABSOLUTE".into();
                }
                outcome.mutated_node_ids.push(node_id.clone());
                outcome.primary_selected_id = Some(node_id.clone());
            }

            EditorOp::MoveNodes { moves } => {
                for m in moves {
                    let parent_has_al = parent_has_auto_layout(doc, &m.node_id);
                    if let Some(target) = find_node_mut(doc, &m.node_id) {
                        if !target.locked {
                            target.x = round2(m.x);
                            target.y = round2(m.y);
                            if m.absolute == Some(true) || (parent_has_al && m.absolute.is_none()) {
                                target.layout_positioning = "ABSOLUTE".into();
                            }
                            outcome.mutated_node_ids.push(m.node_id.clone());
                            outcome.primary_selected_id = Some(m.node_id.clone());
                        }
                    }
                }
            }

            EditorOp::ResizeNode {
                node_id,
                x,
                y,
                width,
                height,
            } => {
                let target = find_node_mut(doc, node_id).ok_or_else(|| {
                    AppError::NotFound(format!("Node '{}' not found", node_id))
                })?;
                if !target.locked {
                    target.x = round2(*x);
                    target.y = round2(*y);
                    choose_width(target, *width);
                    target.height = round2(height.max(1.0));
                    // If user manually resized an Auto Layout container, switch axes to FIXED
                    if let Some(ref mut al) = target.auto_layout {
                        al.primary_sizing = "FIXED".into();
                        al.counter_sizing = "FIXED".into();
                    }
                    outcome.mutated_node_ids.push(node_id.clone());
                    outcome.primary_selected_id = Some(node_id.clone());
                }
            }

            EditorOp::DeleteNodes { node_ids } => {
                // As in Figma, a layer of an instance is hidden, because the component still has it.
                let (hidden, to_delete): (Vec<&str>, HashSet<&str>) = (
                    node_ids.iter().map(String::as_str).filter(|id| is_instance_layer(id)).collect(),
                    node_ids.iter().map(String::as_str).filter(|id| !is_instance_layer(id)).collect(),
                );
                for id in hidden {
                    if let Some(layer) = find_node_mut(doc, id) {
                        layer.visible = false;
                        outcome.mutated_node_ids.push(id.to_owned());
                    }
                }
                for page in &mut doc.pages {
                    remove_nodes_recursive(&mut page.children, &to_delete, &mut outcome.deleted_node_ids);
                }
            }

            EditorOp::DuplicateNodes {
                node_ids,
                offset_x,
                offset_y,
            } => {
                let dx = offset_x.unwrap_or(24.0);
                let dy = offset_y.unwrap_or(24.0);
                let mut next_local = next_local_counter(doc);
                let mut ids = HashMap::new();
                let first_copy = outcome.created_node_ids.len();

                for id in node_ids {
                    if let Some((parent_id, idx, cloned)) = find_and_clone_with_parent(doc, id) {
                        let mut dup = cloned;
                        renumber(&mut dup, &mut next_local, &mut ids);
                        // Two flows with the same name would be ambiguous.
                        dup.flow_start = None;
                        dup.name = format!("{} Copy", dup.name);
                        dup.x = round2(dup.x + dx);
                        dup.y = round2(dup.y + dy);
                        let dup_id = dup.id.clone();
                        insert_child_node(doc, &parent_id, Some(idx + 1), dup)?;
                        outcome.created_node_ids.push(dup_id.clone());
                        outcome.mutated_node_ids.push(dup_id.clone());
                        outcome.primary_selected_id = Some(dup_id);
                    }
                }
                // Screens copied together link to each other, so wait for every new ID.
                for id in &outcome.created_node_ids[first_copy..] {
                    if let Some(copy) = find_node_mut(doc, id) {
                        prototype::remap(copy, &ids, &mut next_local);
                    }
                }
            }

            EditorOp::ReparentNode {
                node_id,
                new_parent_id,
                index,
            } => {
                if node_id == new_parent_id {
                    return Err(AppError::InvalidInput("Cannot reparent a node into itself".into()));
                }
                // Guard against cycles (reparenting an ancestor into its own descendant)
                if let Some(node_ref) = find_node_ref(doc, node_id) {
                    if subtree_contains(node_ref, new_parent_id) {
                        return Err(AppError::InvalidInput(
                            "Cannot move a container inside one of its own descendants".into(),
                        ));
                    }
                }
                let extracted = extract_node(doc, node_id).ok_or_else(|| {
                    AppError::NotFound(format!("Node '{}' not found", node_id))
                })?;
                insert_child_node(doc, new_parent_id, *index, extracted)?;
                outcome.mutated_node_ids.push(node_id.clone());
                outcome.mutated_node_ids.push(new_parent_id.clone());
                outcome.primary_selected_id = Some(node_id.clone());
            }

            EditorOp::GroupNodes { node_ids, name } => {
                if node_ids.is_empty() {
                    continue;
                }
                let first_id = &node_ids[0];
                let Some((parent_id, first_idx, _)) = find_and_clone_with_parent(doc, first_id) else {
                    continue;
                };
                let mut members = Vec::new();
                for nid in node_ids {
                    if let Some(m) = extract_node(doc, nid) {
                        members.push(m);
                    }
                }
                if members.is_empty() {
                    continue;
                }
                let min_x = members.iter().map(|m| m.x).fold(f64::INFINITY, f64::min);
                let min_y = members.iter().map(|m| m.y).fold(f64::INFINITY, f64::min);
                let max_x = members
                    .iter()
                    .map(|m| m.x + m.width)
                    .fold(f64::NEG_INFINITY, f64::max);
                let max_y = members
                    .iter()
                    .map(|m| m.y + m.height)
                    .fold(f64::NEG_INFINITY, f64::max);
                for m in &mut members {
                    m.x = round2(m.x - min_x);
                    m.y = round2(m.y - min_y);
                }
                let group_id = allocate_next_guid(doc);
                let group_node = FigNode::new(crate::figma::parser::Layer {
                    id: group_id.clone(),
                    doc_id: doc.id.clone(),
                    name: name.clone().unwrap_or_else(|| "Group".into()),
                    node_type: "FRAME".into(),
                    visible: true,
                    locked: false,
                    clips_content: false,
                    grid: None,
                    live_control: None,
                    layout_positioning: "AUTO".into(),
                    opacity: 1.0,
                    rotation: 0.0,
                    blend_mode: "NORMAL".into(),
                    is_mask: false,
                    constraints: None,
                    x: round2(min_x),
                    y: round2(min_y),
                    width: round2((max_x - min_x).max(16.0)),
                    height: round2((max_y - min_y).max(16.0)),
                    corner_radius: 0.0,
                    corner_radii: None,
                    fills: vec![],
                    strokes: vec![],
                    stroke_weight: 0.0,
                    effects: vec![],
                    auto_layout: None,
                    text: None,
                    component_key: None,
                    is_component_set: false,
                    instance_ref: None,
                    bound_variables: HashMap::new(),
                    vector_paths: vec![],
                    vector_network: None,
                    active_mode_id: None,
                    active_modes: HashMap::new(),
                    variant_properties: HashMap::new(),
                    component_prop_defs: vec![],
                    component_prop_refs: HashMap::new(),
                    interactions: vec![],
                    flow_start: None,
                    color_styles: vec![],
                    mirror: None,
                    arc: None,
                    conversions: Default::default(),
                    children: members,
                });
                insert_child_node(doc, &parent_id, Some(first_idx), group_node)?;
                outcome.created_node_ids.push(group_id.clone());
                outcome.mutated_node_ids.push(group_id.clone());
                outcome.primary_selected_id = Some(group_id);
            }

            EditorOp::UngroupNode { node_id } => {
                let Some((parent_id, idx, _)) = find_and_clone_with_parent(doc, node_id) else {
                    continue;
                };
                let Some(group) = extract_node(doc, node_id) else {
                    continue;
                };
                if group.children.is_empty() {
                    insert_child_node(doc, &parent_id, Some(idx), group)?;
                    continue;
                }
                let gx = group.x;
                let gy = group.y;
                let mut offset = 0usize;
                for mut child in group.into_inner().children {
                    child.x = round2(child.x + gx);
                    child.y = round2(child.y + gy);
                    let cid = child.id.clone();
                    insert_child_node(doc, &parent_id, Some(idx + offset), child)?;
                    outcome.mutated_node_ids.push(cid.clone());
                    outcome.primary_selected_id = Some(cid);
                    offset += 1;
                }
                outcome.deleted_node_ids.push(node_id.clone());
            }

            EditorOp::ToggleAutoLayout {
                node_id,
                enabled,
                direction,
            } => {
                let target = find_node_mut(doc, node_id).ok_or_else(|| {
                    AppError::NotFound(format!("Node '{}' not found", node_id))
                })?;
                if *enabled {
                    let mode = direction.clone().unwrap_or_else(|| {
                        // Auto-detect orientation from existing children layout
                        if target.children.len() >= 2 {
                            let dx = (target.children[1].x - target.children[0].x).abs();
                            let dy = (target.children[1].y - target.children[0].y).abs();
                            if dx > dy {
                                "HORIZONTAL".into()
                            } else {
                                "VERTICAL".into()
                            }
                        } else {
                            "VERTICAL".into()
                        }
                    });
                    if target.auto_layout.is_none() {
                        target.auto_layout = Some(AutoLayout {
                            mode,
                            spacing: 12.0,
                            padding_top: 16.0,
                            padding_right: 16.0,
                            padding_bottom: 16.0,
                            padding_left: 16.0,
                            primary_align: "MIN".into(),
                            counter_align: "MIN".into(),
                            primary_sizing: "AUTO".into(),
                            counter_sizing: "FIXED".into(),
                            wrap: false,
                        });
                    } else if let Some(ref mut al) = target.auto_layout {
                        if let Some(dir) = direction {
                            al.mode = dir.clone();
                        }
                    }
                } else {
                    target.auto_layout = None;
                }
                outcome.mutated_node_ids.push(node_id.clone());
                outcome.primary_selected_id = Some(node_id.clone());
            }

            EditorOp::BindFillToken {
                node_id,
                token_name,
                color,
            } => {
                let target = find_node_mut(doc, node_id).ok_or_else(|| {
                    AppError::NotFound(format!("Node '{}' not found", node_id))
                })?;
                if target.fills.is_empty() {
                    target.fills.push(Paint {
                        paint_type: "SOLID".into(),
                        visible: true,
                        opacity: 1.0,
                        color: color.clone().or(Some(RgbaColor {
                            r: 0.39,
                            g: 0.4,
                            b: 0.95,
                            a: 1.0,
                        })),
                        image_hash: None,
                        bound_variable: token_name.clone(),
                        gradient_stops: vec![],
                        gradient_transform: None,
                        image_scale_mode: None,
                    });
                } else {
                    target.fills[0].visible = true;
                    target.fills[0].bound_variable = token_name.clone();
                    if let Some(c) = color {
                        target.fills[0].color = Some(c.clone());
                    }
                }
                if let Some(t) = token_name {
                    target.bound_variables.insert("fill".into(), t.clone());
                } else {
                    target.bound_variables.remove("fill");
                }
                outcome.mutated_node_ids.push(node_id.clone());
                outcome.primary_selected_id = Some(node_id.clone());
            }

            EditorOp::InsertDsComponent {
                parent_id,
                component_name,
                figma_name,
                component_key,
                x,
                y,
                width,
                height,
                primary_hex,
                label_text,
                token_name,
            } => {
                let mut next_local = next_local_counter(doc);
                let inst_id = format!("1:{}", next_local);
                next_local += 1;
                let label_id = format!("1:{}", next_local);

                let comp_lower = component_name.to_lowercase();
                let brand_color = primary_hex
                    .as_deref()
                    .and_then(parse_hex_color)
                    .unwrap_or(RgbaColor {
                        r: 0.39,
                        g: 0.4,
                        b: 0.95,
                        a: 1.0,
                    });

                let node = build_ds_component_instance(
                    inst_id.clone(),
                    label_id,
                    doc.id.clone(),
                    component_name,
                    figma_name,
                    component_key.clone(),
                    &comp_lower,
                    *x,
                    *y,
                    *width,
                    *height,
                    brand_color,
                    label_text.as_deref(),
                    token_name.clone(),
                );
                insert_child_node(doc, parent_id, None, node)?;
                outcome.created_node_ids.push(inst_id.clone());
                outcome.mutated_node_ids.push(inst_id.clone());
                outcome.primary_selected_id = Some(inst_id);
            }

            EditorOp::CreatePage { name } => {
                let page_id = allocate_next_guid(doc);
                let page = FigNode::new(crate::figma::parser::Layer {
                    id: page_id.clone(),
                    doc_id: doc.id.clone(),
                    name: name.clone(),
                    node_type: "CANVAS".into(),
                    visible: true,
                    locked: false,
                    clips_content: false,
                    grid: None,
                    live_control: None,
                    layout_positioning: "AUTO".into(),
                    opacity: 1.0,
                    rotation: 0.0,
                    blend_mode: "NORMAL".into(),
                    is_mask: false,
                    constraints: None,
                    x: 0.0,
                    y: 0.0,
                    width: 0.0,
                    height: 0.0,
                    corner_radius: 0.0,
                    corner_radii: None,
                    fills: vec![],
                    strokes: vec![],
                    stroke_weight: 0.0,
                    effects: vec![],
                    auto_layout: None,
                    text: None,
                    component_key: None,
                    is_component_set: false,
                    instance_ref: None,
                    bound_variables: HashMap::new(),
                    vector_paths: vec![],
                    vector_network: None,
                    active_mode_id: None,
                    active_modes: HashMap::new(),
                    variant_properties: HashMap::new(),
                    component_prop_defs: vec![],
                    component_prop_refs: HashMap::new(),
                    interactions: vec![],
                    flow_start: None,
                    color_styles: vec![],
                    mirror: None,
                    arc: None,
                    conversions: Default::default(),
                    children: vec![],
                });
                doc.pages.push(page);
                outcome.created_node_ids.push(page_id.clone());
                outcome.mutated_node_ids.push(page_id);
            }

            EditorOp::RenamePage { page_id, name } => {
                if let Some(p) = doc.pages.iter_mut().find(|p| p.id == *page_id) {
                    p.name = name.clone();
                    outcome.mutated_node_ids.push(page_id.clone());
                } else {
                    return Err(AppError::NotFound(format!("Page '{}' not found", page_id)));
                }
            }

            EditorOp::CreateComponent { node_id, name } => {
                own_instance_layers(doc, node_id);
                let cid = crate::editor::components::convert_node_to_component(
                    doc,
                    node_id,
                    name.as_deref(),
                )?;
                outcome.mutated_node_ids.push(cid.clone());
                outcome.primary_selected_id = Some(cid);
            }

            EditorOp::CreateComponentSet { node_id, name } => {
                own_instance_layers(doc, node_id);
                let set_id = crate::editor::components::create_component_set_from_node(
                    doc,
                    node_id,
                    name.as_deref(),
                )?;
                outcome.created_node_ids.push(set_id.clone());
                outcome.mutated_node_ids.push(set_id.clone());
                // The layer became the first variant.
                outcome.mutated_node_ids.push(node_id.clone());
                outcome.primary_selected_id = Some(set_id);
            }

            EditorOp::AddVariantToSet {
                set_id,
                variant_props,
            } => {
                let vid = crate::editor::components::add_variant_to_component_set(
                    doc,
                    set_id,
                    variant_props.clone(),
                )?;
                outcome.created_node_ids.push(vid.clone());
                outcome.mutated_node_ids.push(set_id.clone());
                outcome.mutated_node_ids.push(vid.clone());
                outcome.primary_selected_id = Some(vid);
            }

            EditorOp::DetachInstance { node_id } => {
                crate::editor::components::detach_instance(doc, node_id)?;
                own_instance_layers(doc, node_id);
                outcome.mutated_node_ids.push(node_id.clone());
                outcome.primary_selected_id = Some(node_id.clone());
            }

            EditorOp::SetVariableMode { node_id, mode_id } => {
                let doc_snapshot = vec![doc.clone()];
                let mutated = crate::editor::modes::apply_variable_mode_to_node(
                    &doc_snapshot,
                    doc,
                    node_id,
                    mode_id,
                    None,
                )?;
                outcome.mutated_node_ids.extend(mutated);
                outcome.primary_selected_id = Some(node_id.clone());
            }

            EditorOp::SetCollectionMode {
                library_id,
                node_id,
                collection_id,
                mode_id,
            } => {
                let mut doc_snapshot = vec![doc.clone()];
                if let Some(library) = libraries.iter().find(|d| {
                    library_id.as_ref().is_none_or(|id| id == &d.id)
                        && d.variable_collections.iter().any(|col| col.id == *collection_id)
                }) {
                    doc_snapshot.push(library.clone());
                }
                let mutated = crate::editor::modes::apply_collection_mode_to_node(
                    &doc_snapshot,
                    doc,
                    node_id,
                    collection_id,
                    mode_id,
                    None,
                )?;
                outcome.mutated_node_ids.extend(mutated);
                outcome.primary_selected_id = Some(node_id.clone());
            }

            EditorOp::ExtendVariableCollection { collection } => {
                if let Some(current) = doc.variable_collections.iter_mut().find(|c| c.id == collection.id) {
                    if current.name != collection.name || !collection.modes.starts_with(&current.modes) {
                        return Err(AppError::InvalidInput("A coleção de variáveis mudou.".into()));
                    }
                    current.modes.clone_from(&collection.modes);
                } else {
                    doc.variable_collections.push(collection.clone());
                }
                outcome.mutated_node_ids.push(collection.id.clone());
            }

            EditorOp::UpdateDocumentVariables {
                updates,
                create_missing,
            } => {
                let before = doc.variables.clone();
                let collections = doc.variable_collections.clone();
                let var_ids = apply_document_variable_updates(doc, updates, *create_missing)?;
                outcome.mutated_node_ids.extend(var_ids);
                let refreshed = crate::editor::modes::refresh_after_variable_change(
                    doc, &before, &collections, None,
                );
                outcome.mutated_node_ids.extend(refreshed);
            }

            EditorOp::SetInstanceProperty {
                node_id,
                prop_name,
                value,
            } => {
                let mut single = vec![doc.clone()];
                let mutated = crate::editor::components::set_instance_property(
                    &mut single,
                    0,
                    node_id,
                    prop_name,
                    value.clone(),
                )?;
                *doc = single.into_iter().next().unwrap();
                outcome.mutated_node_ids.extend(mutated);
                outcome.primary_selected_id = Some(node_id.clone());
            }
        }
    }

    // Recompute deterministic Auto Layout geometry across all affected containers
    recompute_document_layouts(doc);
    doc.node_count = count_all_nodes(doc);

    Ok(outcome)
}

/// Pick the higher contrast label for the selected profile's solid button fill.
pub(crate) fn dark_label_on(color: &RgbaColor) -> bool {
    let linear = |v: f64| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let luminance = 0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b);
    (luminance + 0.05) / 0.05 > 1.05 / (luminance + 0.05)
}

#[allow(clippy::too_many_arguments)]
fn build_ds_component_instance(
    inst_id: String,
    label_id: String,
    doc_id: String,
    component_name: &str,
    figma_name: &str,
    component_key: Option<String>,
    comp_lower: &str,
    x: f64,
    y: f64,
    width: Option<f64>,
    height: Option<f64>,
    brand_color: RgbaColor,
    label_text: Option<&str>,
    token_name: Option<String>,
) -> FigNode {
    let is_input = comp_lower.contains("input") || comp_lower.contains("textfield") || comp_lower.contains("field");
    let is_card = comp_lower.contains("card") || comp_lower.contains("panel") || comp_lower.contains("dialog");
    let is_badge = comp_lower.contains("badge") || comp_lower.contains("chip") || comp_lower.contains("tag");
    let is_button = comp_lower.contains("button") || comp_lower.contains("btn") || comp_lower.contains("cta");

    let (def_w, def_h, radius, bg, stroke_opt, text_color, font_size, font_weight, pad_h, pad_v, default_label): (f64, f64, f64, RgbaColor, Option<RgbaColor>, RgbaColor, f64, u32, f64, f64, &str) =
        if is_input {
            (
                280.0,
                42.0,
                8.0,
                RgbaColor { r: 0.09, g: 0.1, b: 0.14, a: 1.0 },
                Some(RgbaColor { r: 0.25, g: 0.28, b: 0.36, a: 1.0 }),
                RgbaColor { r: 0.62, g: 0.66, b: 0.74, a: 1.0 },
                14.0,
                400,
                14.0,
                10.0,
                "Digite aqui...",
            )
        } else if is_card {
            (
                320.0,
                160.0,
                14.0,
                RgbaColor { r: 0.1, g: 0.11, b: 0.16, a: 1.0 },
                Some(RgbaColor { r: 0.2, g: 0.23, b: 0.31, a: 1.0 }),
                RgbaColor { r: 0.94, g: 0.96, b: 0.98, a: 1.0 },
                15.0,
                600,
                20.0,
                18.0,
                component_name,
            )
        } else if is_badge {
            (
                108.0,
                26.0,
                999.0,
                RgbaColor {
                    r: brand_color.r,
                    g: brand_color.g,
                    b: brand_color.b,
                    a: 0.2,
                },
                Some(brand_color.clone()),
                RgbaColor { r: 0.96, g: 0.97, b: 0.99, a: 1.0 },
                12.0,
                600,
                12.0,
                4.0,
                "Ativo",
            )
        } else {
            // Default / Button styling
            let ink = if dark_label_on(&brand_color) { 0.0 } else { 1.0 };
            (
                168.0,
                42.0,
                10.0,
                brand_color.clone(),
                None,
                RgbaColor { r: ink, g: ink, b: ink, a: 1.0 },
                14.0,
                600,
                18.0,
                10.0,
                if is_button { "Continuar" } else { component_name },
            )
        };

    let text_str = label_text.unwrap_or(default_label).to_string();
    let w = width.unwrap_or(def_w);
    let h = height.unwrap_or(def_h);

    let child_text = FigNode::new(crate::figma::parser::Layer {
        id: label_id,
        doc_id: doc_id.clone(),
        name: "Label".into(),
        node_type: "TEXT".into(),
        visible: true,
        locked: false,
        clips_content: false,
        grid: None,
        live_control: None,
        layout_positioning: "AUTO".into(),
        opacity: 1.0,
        rotation: 0.0,
        blend_mode: "NORMAL".into(),
        is_mask: false,
        constraints: None,
        x: pad_h,
        y: pad_v,
        width: (w - pad_h * 2.0).max(24.0),
        height: (font_size * 1.4).ceil(),
        corner_radius: 0.0,
        corner_radii: None,
        fills: vec![Paint {
            paint_type: "SOLID".into(),
            visible: true,
            opacity: 1.0,
            color: Some(text_color),
            image_hash: None,
            bound_variable: None,
            gradient_stops: vec![],
            gradient_transform: None,
            image_scale_mode: None,
        }],
        strokes: vec![],
        stroke_weight: 0.0,
        effects: vec![],
        auto_layout: None,
        text: Some(TextStyle {
            characters: text_str.clone(),
            font_family: "Inter".into(),
            font_style: if font_weight >= 600 {
                "SemiBold".into()
            } else {
                "Regular".into()
            },
            font_weight,
            font_size,
            line_height: Some((font_size * 1.4).ceil()),
            line_height_ratio: None,
            letter_spacing: Some(0.0),
            letter_spacing_ratio: None,
            text_align: if is_input || is_card {
                "LEFT".into()
            } else {
                "CENTER".into()
            },
            styled_segments: vec![],
            shared_style: None, auto_width: false, max_lines: None,
        }),
        component_key: None,
        is_component_set: false,
        instance_ref: None,
        bound_variables: HashMap::new(),
        vector_paths: vec![],
        vector_network: None,
        active_mode_id: None,
        active_modes: HashMap::new(),
        variant_properties: HashMap::new(),
        component_prop_defs: vec![],
        component_prop_refs: HashMap::new(),
        interactions: vec![],
        flow_start: None,
        color_styles: vec![],
        mirror: None,
        arc: None,
        conversions: Default::default(),
        children: vec![],
    });

    let mut overrides = HashMap::new();
    overrides.insert("Label".into(), Value::String(text_str));

    let mut bound_variables = HashMap::new();
    if let Some(ref tk) = token_name {
        bound_variables.insert("fill".into(), tk.clone());
    }

    FigNode::new(crate::figma::parser::Layer {
        id: inst_id,
        doc_id,
        name: figma_name.to_string(),
        node_type: "INSTANCE".into(),
        visible: true,
        locked: false,
        clips_content: true,
        grid: None,
        live_control: None,
        layout_positioning: "AUTO".into(),
        opacity: 1.0,
        rotation: 0.0,
        blend_mode: "NORMAL".into(),
        is_mask: false,
        constraints: None,
        x: round2(x),
        y: round2(y),
        width: round2(w),
        height: round2(h),
        corner_radius: radius,
        corner_radii: None,
        fills: vec![Paint {
            paint_type: "SOLID".into(),
            visible: true,
            opacity: 1.0,
            color: Some(bg),
            image_hash: None,
            bound_variable: token_name,
            gradient_stops: vec![],
            gradient_transform: None,
            image_scale_mode: None,
        }],
        strokes: stroke_opt
            .map(|c| {
                vec![Paint {
                    paint_type: "SOLID".into(),
                    visible: true,
                    opacity: 1.0,
                    color: Some(c),
                    image_hash: None,
                    bound_variable: None,
                    gradient_stops: vec![],
                    gradient_transform: None,
                    image_scale_mode: None,
                }]
            })
            .unwrap_or_default(),
        stroke_weight: if is_input || is_card || is_badge { 1.0 } else { 0.0 },
        effects: vec![],
        auto_layout: Some(AutoLayout {
            mode: if is_card { "VERTICAL".into() } else { "HORIZONTAL".into() },
            spacing: 8.0,
            padding_top: pad_v,
            padding_right: pad_h,
            padding_bottom: pad_v,
            padding_left: pad_h,
            primary_align: if is_input || is_card { "MIN".into() } else { "CENTER".into() },
            counter_align: if is_card { "MIN".into() } else { "CENTER".into() },
            primary_sizing: "FIXED".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        }),
        text: None,
        component_key: component_key.clone(),
        is_component_set: false,
        instance_ref: Some(InstanceRef {
            symbol_id: None,
            component_key,
            component_name: Some(figma_name.to_string()),
            set_name: None,
            resolution: "code_connect_only".into(),
            source_doc_id: None,
            overrides,
            component_prop_values: HashMap::new(),
        }),
        bound_variables,
        vector_paths: vec![],
        vector_network: None,
        active_mode_id: None,
        active_modes: HashMap::new(),
        variant_properties: HashMap::new(),
        component_prop_defs: vec![],
        component_prop_refs: HashMap::new(),
        interactions: vec![],
        flow_start: None,
        color_styles: vec![],
        mirror: None,
        arc: None,
        conversions: Default::default(),
        children: vec![child_text],
    })
}

pub(crate) fn build_node_from_spec(id: String, doc_id: String, spec: &CreateNodeSpec) -> FigNode {
    let ntype = spec.node_type.to_uppercase();
    let default_name = match ntype.as_str() {
        "FRAME" => "Frame",
        "RECTANGLE" => "Rectangle",
        "ELLIPSE" => "Ellipse",
        "TEXT" => "Text",
        "LINE" => "Line",
        "GROUP" => "Group",
        "INSTANCE" => "Instance",
        _ => "Layer",
    };

    let fills = spec.fills.clone().unwrap_or_else(|| match ntype.as_str() {
        "FRAME" => vec![Paint {
            paint_type: "SOLID".into(),
            visible: true,
            opacity: 1.0,
            color: Some(RgbaColor {
                r: 0.09,
                g: 0.1,
                b: 0.14,
                a: 1.0,
            }),
            image_hash: None,
            bound_variable: None,
            gradient_stops: vec![],
            gradient_transform: None,
            image_scale_mode: None,
        }],
        "TEXT" => vec![Paint {
            paint_type: "SOLID".into(),
            visible: true,
            opacity: 1.0,
            color: Some(RgbaColor {
                r: 0.94,
                g: 0.96,
                b: 0.98,
                a: 1.0,
            }),
            image_hash: None,
            bound_variable: None,
            gradient_stops: vec![],
            gradient_transform: None,
            image_scale_mode: None,
        }],
        "LINE" => vec![],
        _ => vec![Paint {
            paint_type: "SOLID".into(),
            visible: true,
            opacity: 1.0,
            color: Some(RgbaColor {
                r: 0.39,
                g: 0.4,
                b: 0.95,
                a: 1.0,
            }),
            image_hash: None,
            bound_variable: None,
            gradient_stops: vec![],
            gradient_transform: None,
            image_scale_mode: None,
        }],
    });

    let strokes = spec.strokes.clone().unwrap_or_else(|| {
        if ntype == "LINE" {
            vec![Paint {
                paint_type: "SOLID".into(),
                visible: true,
                opacity: 1.0,
                color: Some(RgbaColor {
                    r: 0.58,
                    g: 0.64,
                    b: 0.72,
                    a: 1.0,
                }),
                image_hash: None,
                bound_variable: None,
                gradient_stops: vec![],
                gradient_transform: None,
                image_scale_mode: None,
            }]
        } else {
            vec![]
        }
    });

    let stroke_weight = spec
        .stroke_weight
        .unwrap_or_else(|| if ntype == "LINE" { 2.0 } else { 0.0 });

    let text = if ntype == "TEXT" {
        Some(spec.text.clone().unwrap_or(TextStyle {
            characters: "Double-click to edit".into(),
            font_family: "Inter".into(),
            font_style: "Regular".into(),
            font_weight: 400,
            font_size: 16.0,
            line_height: Some(22.0),
            line_height_ratio: None,
            letter_spacing: Some(0.0),
            letter_spacing_ratio: None,
            text_align: "LEFT".into(),
            styled_segments: vec![],
            shared_style: None, auto_width: false, max_lines: None,
        }))
    } else {
        spec.text.clone()
    };

    let corner_radius = if ntype == "ELLIPSE" && spec.corner_radius == 0.0 {
        9999.0
    } else {
        spec.corner_radius
    };

    FigNode::new(crate::figma::parser::Layer {
        id,
        doc_id,
        name: spec
            .name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| default_name.into()),
        node_type: ntype.clone(),
        visible: true,
        locked: false,
        clips_content: spec.clips_content.unwrap_or(ntype == "FRAME"),
        grid: spec.grid.clone(),
        live_control: spec.live_control,
        layout_positioning: spec
            .layout_positioning
            .clone()
            .unwrap_or_else(|| "AUTO".into()),
        opacity: 1.0,
        rotation: 0.0,
        blend_mode: "NORMAL".into(),
        is_mask: false,
        constraints: None,
        x: round2(spec.x),
        y: round2(spec.y),
        width: round2(spec.width.max(1.0)),
        height: round2(if ntype == "LINE" {
            spec.height.max(2.0)
        } else {
            spec.height.max(1.0)
        }),
        corner_radius,
        corner_radii: None,
        fills,
        strokes,
        stroke_weight,
        effects: spec.effects.clone().unwrap_or_default(),
        auto_layout: spec.auto_layout.clone(),
        text,
        component_key: spec.component_key.clone(),
        is_component_set: false,
        instance_ref: spec.instance_ref.clone(),
        bound_variables: spec.bound_variables.clone().unwrap_or_default(),
        vector_paths: vec![],
        vector_network: None,
        active_mode_id: None,
        active_modes: HashMap::new(),
        variant_properties: HashMap::new(),
        component_prop_defs: vec![],
        component_prop_refs: HashMap::new(),
        interactions: vec![],
        flow_start: None,
        color_styles: vec![],
        mirror: None,
        arc: None,
        conversions: Default::default(),
        children: vec![],
    })
}

/// A text whose box followed the words keeps the width that the person chose.
fn choose_width(node: &mut FigNode, width: f64) {
    let width = round2(width.max(1.0));
    let resized = (node.width - width).abs() > 0.01;
    if let Some(text) = node.text.as_mut().filter(|_| resized) {
        text.auto_width = false;
    }
    node.width = width;
}

fn apply_node_patch(node: &mut FigNode, patch: &NodePatch) {
    if let Some(ref name) = patch.name {
        node.name = name.clone();
    }
    if let Some(visible) = patch.visible {
        node.visible = visible;
    }
    if let Some(locked) = patch.locked {
        node.locked = locked;
    }
    if let Some(clips) = patch.clips_content {
        node.clips_content = clips;
    }
    if let Some(grid) = &patch.grid { node.grid = Some(grid.clone()); }
    if let Some(live) = patch.live_control { node.live_control = Some(live); }
    if let Some(ref lp) = patch.layout_positioning {
        node.layout_positioning = lp.clone();
    }
    if let Some(opacity) = patch.opacity {
        node.opacity = opacity.clamp(0.0, 1.0);
    }
    if let Some(rot) = patch.rotation {
        node.rotation = round2(rot);
    }
    if let Some(ref bm) = patch.blend_mode {
        node.blend_mode = bm.clone();
    }
    if let Some(mask) = patch.is_mask {
        node.is_mask = mask;
    }
    if let Some(ref mode_id) = patch.active_mode_id {
        node.active_mode_id = if mode_id.is_empty() {
            None
        } else {
            Some(mode_id.clone())
        };
    }
    if let Some(x) = patch.x {
        node.x = round2(x);
    }
    if let Some(y) = patch.y {
        node.y = round2(y);
    }
    if let Some(w) = patch.width {
        choose_width(node, w);
    }
    if let Some(h) = patch.height {
        node.height = round2(h.max(1.0));
    }
    if let Some(r) = patch.corner_radius {
        node.corner_radius = r.max(0.0);
        // One radius for all corners replaces the ones set separately.
        node.corner_radii = None;
    }
    if let Some(radii) = patch.corner_radii {
        node.corner_radii = Some(radii);
    }
    if let Some(ref fills) = patch.fills {
        node.fills = fills.clone();
    }
    if let Some(ref strokes) = patch.strokes {
        node.strokes = strokes.clone();
    }
    if let Some(sw) = patch.stroke_weight {
        node.stroke_weight = sw.max(0.0);
    }
    if let Some(ref effects) = patch.effects {
        node.effects = effects.clone();
    }
    if patch.clear_auto_layout {
        node.auto_layout = None;
    } else if let Some(ref al) = patch.auto_layout {
        node.auto_layout = Some(al.clone());
    }
    if let Some(ref tp) = patch.text {
        let ts = node.text.get_or_insert(TextStyle {
            characters: String::new(),
            font_family: "Inter".into(),
            font_style: "Regular".into(),
            font_weight: 400,
            font_size: 14.0,
            line_height: Some(20.0),
            line_height_ratio: None,
            letter_spacing: Some(0.0),
            letter_spacing_ratio: None,
            text_align: "LEFT".into(),
            styled_segments: vec![],
            shared_style: None, auto_width: false, max_lines: None,
        });
        let before = ts.clone();
        if let Some(ref c) = tp.characters {
            // The ranges of the styles describe the old text, and saving drops them too.
            if ts.characters != *c {
                ts.styled_segments.clear();
            }
            ts.characters = c.clone();
        }
        if let Some(ref ff) = tp.font_family {
            ts.font_family = ff.clone();
        }
        if let Some(ref fs) = tp.font_style {
            ts.font_style = fs.clone();
        }
        if let Some(fw) = tp.font_weight {
            ts.font_weight = fw;
        }
        if let Some(size) = tp.font_size {
            ts.font_size = size.max(6.0);
            if let Some(ratio) = ts.line_height_ratio {
                ts.line_height = Some(crate::figma::parser::scaled_line_height(ratio, ts.font_size));
            }
            if let Some(ratio) = ts.letter_spacing_ratio {
                ts.letter_spacing = Some(crate::figma::parser::scaled_line_height(ratio, ts.font_size));
            }
        }
        if let Some(lh) = tp.line_height {
            ts.line_height = Some(lh.max(6.0));
            ts.line_height_ratio = None;
        }
        if let Some(ls) = tp.letter_spacing {
            ts.letter_spacing = Some(ls);
            ts.letter_spacing_ratio = None;
        }
        // The other words and the alignment are not part of a shared style.
        let typography = |t: &TextStyle| {
            (t.font_family.clone(), t.font_style.clone(), t.font_weight, t.font_size, t.line_height, t.letter_spacing)
        };
        if typography(ts) != typography(&before) {
            ts.shared_style = None;
        }
        if let Some(ref ta) = tp.text_align {
            ts.text_align = ta.clone();
        }
    }
    if let Some(ref bv) = patch.bound_variables {
        node.bound_variables = bv.clone();
    }
    if patch.clear_flow_start {
        node.flow_start = None;
    }
}

pub fn find_node_mut<'a>(doc: &'a mut ParsedFigDocument, node_id: &str) -> Option<&'a mut FigNode> {
    // Resolve the path without taking mutable references to unrelated
    // branches: a mutable dereference would detach them from history.
    fn path(nodes: &[FigNode], target: &str, indices: &mut Vec<usize>) -> bool {
        for (i,node) in nodes.iter().enumerate() {
            indices.push(i);
            if node.id == target || path(&node.children,target,indices) {return true;}
            indices.pop();
        }
        false
    }
    let mut indices = Vec::new();
    if !path(&doc.pages, node_id, &mut indices) {return None;}
    let mut node = &mut doc.pages[indices[0]];
    for &i in &indices[1..] {node = &mut node.children[i];}
    Some(node)
}

fn parent_has_auto_layout(doc: &ParsedFigDocument, node_id: &str) -> bool {
    fn walk(parent: &FigNode, target: &str) -> Option<bool> {
        for child in &parent.children {
            if child.id == target {
                return Some(parent.auto_layout.is_some());
            }
            if let Some(found) = walk(child, target) {
                return Some(found);
            }
        }
        None
    }
    for page in &doc.pages {
        if let Some(has_al) = walk(page, node_id) {
            return has_al;
        }
    }
    false
}

fn find_node_ref<'a>(doc: &'a ParsedFigDocument, node_id: &str) -> Option<&'a FigNode> {
    fn walk<'a>(node: &'a FigNode, target: &str) -> Option<&'a FigNode> {
        if node.id == target {
            return Some(node);
        }
        for child in &node.children {
            if let Some(found) = walk(child, target) {
                return Some(found);
            }
        }
        None
    }
    for page in &doc.pages {
        if let Some(found) = walk(page, node_id) {
            return Some(found);
        }
    }
    None
}

fn subtree_contains(root: &FigNode, target_id: &str) -> bool {
    if root.id == target_id {
        return true;
    }
    root.children.iter().any(|c| subtree_contains(c, target_id))
}

fn insert_child_node(
    doc: &mut ParsedFigDocument,
    parent_id: &str,
    index: Option<usize>,
    child: FigNode,
) -> AppResult<()> {
    let parent = find_node_mut(doc, parent_id).ok_or_else(|| {
        AppError::NotFound(format!("Parent node '{}' not found", parent_id))
    })?;
    if let Some(idx) = index {
        let clamped = idx.min(parent.children.len());
        parent.children.insert(clamped, child);
    } else {
        parent.children.push(child);
    }
    Ok(())
}

fn remove_nodes_recursive(
    children: &mut Vec<FigNode>,
    to_delete: &HashSet<&str>,
    deleted: &mut Vec<String>,
) {
    children.retain_mut(|c| {
        if to_delete.contains(c.id.as_str()) {
            deleted.push(c.id.clone());
            false
        } else {
            remove_nodes_recursive(&mut c.children, to_delete, deleted);
            true
        }
    });
}

fn extract_node(doc: &mut ParsedFigDocument, node_id: &str) -> Option<FigNode> {
    fn walk(children: &mut Vec<FigNode>, target: &str) -> Option<FigNode> {
        if let Some(pos) = children.iter().position(|c| c.id == target) {
            return Some(children.remove(pos));
        }
        for child in children.iter_mut() {
            if let Some(found) = walk(&mut child.children, target) {
                return Some(found);
            }
        }
        None
    }
    for page in &mut doc.pages {
        if let Some(found) = walk(&mut page.children, node_id) {
            return Some(found);
        }
    }
    None
}

fn find_and_clone_with_parent(
    doc: &ParsedFigDocument,
    node_id: &str,
) -> Option<(String, usize, FigNode)> {
    fn walk(parent: &FigNode, target: &str) -> Option<(String, usize, FigNode)> {
        for (idx, child) in parent.children.iter().enumerate() {
            if child.id == target {
                return Some((parent.id.clone(), idx, child.clone()));
            }
            if let Some(found) = walk(child, target) {
                return Some(found);
            }
        }
        None
    }
    for page in &doc.pages {
        if let Some(found) = walk(page, node_id) {
            return Some(found);
        }
    }
    None
}

pub fn next_local_counter_pub(doc: &ParsedFigDocument) -> u64 {
    next_local_counter(doc)
}

pub fn reassign_guids_recursive_pub(node: &mut FigNode, next_local: &mut u64) {
    reassign_guids_recursive(node, next_local);
}

fn next_local_counter(doc: &ParsedFigDocument) -> u64 {
    let mut max_local = 100u64;
    fn walk(n: &FigNode, max_local: &mut u64) {
        // Local tracks, links and layers share the same GUID sequence.
        let tracks = n.grid.iter().flat_map(|g| g.rows.iter().chain(&g.columns))
            .map(|t| &t.id).filter(|id| id.starts_with("1:"));
        for id in std::iter::once(&n.id).chain(n.interactions.iter().map(|link| &link.id)).chain(tracks) {
            if let Some((_, local_s)) = id.split_once(':') {
                if let Ok(local) = local_s.parse::<u64>() {
                    if local > *max_local {
                        *max_local = local;
                    }
                }
            }
        }
        for c in &n.children {
            walk(c, max_local);
        }
    }
    for p in &doc.pages {
        walk(p, &mut max_local);
    }
    max_local + 1
}

fn reassign_guids_recursive(node: &mut FigNode, next_local: &mut u64) {
    let mut ids = HashMap::new();
    renumber(node, next_local, &mut ids);
    prototype::remap(node, &ids, next_local);
}

fn renumber(node: &mut FigNode, next_local: &mut u64, ids: &mut HashMap<String, String>) {
    let id = format!("1:{}", *next_local);
    ids.insert(std::mem::replace(&mut node.id, id.clone()), id);
    *next_local += 1;
    if let Some(grid) = node.grid.as_mut() {
        let mut tracks = HashMap::new();
        for track in grid.columns.iter_mut().chain(&mut grid.rows) {
            let id = format!("1:{}", *next_local);
            *next_local += 1;
            tracks.insert(std::mem::replace(&mut track.id, id.clone()), id);
        }
        for cell in node.children.iter_mut().filter_map(|child| child.grid.as_mut()) {
            for anchor in cell.column_anchor.iter_mut().chain(&mut cell.row_anchor) {
                if let Some(id) = tracks.get(anchor) { anchor.clone_from(id); }
            }
        }
    }
    for child in &mut node.children {
        renumber(child, next_local, ids);
    }
}

fn apply_document_variable_updates(
    doc: &mut ParsedFigDocument,
    updates: &[VariableUpdate],
    create_missing: bool,
) -> AppResult<Vec<String>> {
    use crate::figma::parser::{RawFigmaVariable, VariableCollection, VariableMode};

    let mut mutated = Vec::new();
    let mut next_local = next_local_counter(doc).max(500);
    for col in &doc.variable_collections {
        if let Some((_, local)) = col.id.split_once(':') {
            if let Ok(n) = local.parse::<u64>() {
                next_local = next_local.max(n + 1);
            }
        }
    }
    for var in &doc.variables {
        if let Some((_, local)) = var.id.split_once(':') {
            if let Ok(n) = local.parse::<u64>() {
                next_local = next_local.max(n + 1);
            }
        }
    }

    for update in updates {
        let col_idx = doc.variable_collections.iter().position(|c| c.id == update.collection_name)
            .or_else(|| doc.variable_collections.iter().position(|c| c.name.eq_ignore_ascii_case(&update.collection_name)));
        let col_idx = match col_idx {
            Some(idx) => idx,
            None if create_missing => {
                let col_id = format!("10:{}", next_local);
                next_local += 1;
                let mut mode_keys: Vec<String> = update.mode_values.keys().cloned().collect();
                mode_keys.sort();
                let modes: Vec<VariableMode> = if mode_keys.is_empty() {
                    vec![VariableMode {
                        mode_id: "default".into(),
                        name: "Default".into(),
                    }]
                } else {
                    mode_keys
                        .iter()
                        .map(|m| {
                            let mut chars = m.chars();
                            let label = match chars.next() {
                                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                                None => "Default".into(),
                            };
                            VariableMode {
                                mode_id: m.to_lowercase(),
                                name: label,
                            }
                        })
                        .collect()
                };
                let default_mode_id = modes
                    .iter()
                    .find(|m| m.mode_id == "dark" || m.mode_id == "vega")
                    .or_else(|| modes.first())
                    .map(|m| m.mode_id.clone())
                    .unwrap_or_else(|| "default".into());
                doc.variable_collections.push(VariableCollection {
                    id: col_id.clone(),
                    name: update.collection_name.clone(),
                    default_mode_id,
                    modes,
                });
                mutated.push(col_id);
                doc.variable_collections.len() - 1
            }
            None => continue,
        };

        // Ensure every incoming mode key maps onto an existing mode_id (by id or normalized name).
        let collection_id = doc.variable_collections[col_idx].id.clone();
        let collection_name = doc.variable_collections[col_idx].name.clone();
        let default_mode_id = doc.variable_collections[col_idx].default_mode_id.clone();
        let mut resolved_modes: HashMap<String, Value> = HashMap::new();
        for (raw_mode, raw_val) in &update.mode_values {
            let norm = raw_mode.trim().to_lowercase().replace(' ', "-");
            let target_mode_id = doc.variable_collections[col_idx]
                .modes
                .iter()
                .find(|m| {
                    m.mode_id.eq_ignore_ascii_case(raw_mode)
                        || m.name.trim().to_lowercase().replace(' ', "-") == norm
                })
                .map(|m| m.mode_id.clone())
                .or_else(|| {
                    if norm == "default" && !default_mode_id.is_empty() {
                        Some(default_mode_id.clone())
                    } else {
                        None
                    }
                });
            let mode_id = match target_mode_id {
                Some(mid) => mid,
                None if create_missing => {
                    let mid = norm.clone();
                    doc.variable_collections[col_idx].modes.push(VariableMode {
                        mode_id: mid.clone(),
                        name: raw_mode.clone(),
                    });
                    if !mutated.contains(&collection_id) {
                        mutated.push(collection_id.clone());
                    }
                    mid
                }
                None => raw_mode.clone(),
            };
            resolved_modes.insert(mode_id, raw_val.clone());
        }

        let existing_idx = super::modes::variable_index(
            &doc.variables, &doc.variable_collections[col_idx], &update.variable_name,
        );
        if let Some(idx) = existing_idx {
            let var = &mut doc.variables[idx];
            if var.collection_id.is_empty() {
                var.collection_id = collection_id;
            }
            if resolved_modes.contains_key(&default_mode_id) {
                var.alias_target = None;
            }
            for (mid, val) in resolved_modes {
                super::color_formulas::assign(var, mid, val)?;
            }
            if let Some(primary) = var
                .mode_values
                .get(&default_mode_id)
                .or_else(|| var.mode_values.values().next())
                .cloned()
            {
                var.value = primary;
            }
            if !mutated.contains(&var.id) {
                mutated.push(var.id.clone());
            }
        } else if create_missing {
            let var_id = format!("10:{}", next_local);
            next_local += 1;
            let primary = resolved_modes
                .get(&default_mode_id)
                .or_else(|| resolved_modes.values().next())
                .cloned()
                .unwrap_or(Value::Null);
            doc.variables.push(RawFigmaVariable {
                id: var_id.clone(),
                doc_id: doc.id.clone(),
                name: update.variable_name.clone(),
                collection_id,
                collection_name,
                value_type: update.value_type.clone(),
                value: primary,
                mode_values: HashMap::new(),
                color_formulas: Default::default(),
                alias_target: None,
            });
            let var = doc.variables.last_mut().unwrap();
            for (mid, val) in resolved_modes {
                super::color_formulas::assign(var, mid, val)?;
            }
            mutated.push(var_id);
        }
    }
    super::color_formulas::recompute(doc, &mut mutated)?;
    Ok(mutated)
}

pub fn count_all_nodes(doc: &ParsedFigDocument) -> usize {
    fn count_node(n: &FigNode) -> usize {
        1 + n.children.iter().map(count_node).sum::<usize>()
    }
    1 + doc.pages.iter().map(count_node).sum::<usize>()
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}
