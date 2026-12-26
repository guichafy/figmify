//! Scene Graph & Transaction Engine (Engine 1 + Engine 2 of the 3-Level Evolutionary Architecture).

pub mod color_formulas;
pub mod components;
pub(crate) mod compose;
pub(crate) mod templates;
pub mod history;
pub mod images;
pub mod layout;
pub mod library;
pub mod modes;
pub mod ops;

use crate::editor::history::{EditorHistoryStore, HistoryStatus};
use crate::editor::ops::{count_all_nodes, ApplyOpsOutcome, EditorOp};
use crate::error::{AppError, AppResult};
use crate::figma::parser::{DocumentRole, FigNode, Paint, ParsedFigDocument, RgbaColor};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionRequest {
    pub doc_id: String,
    pub label: String,
    #[serde(default = "default_source")]
    pub source: String,
    #[serde(default)]
    pub coalesce_key: Option<String>,
    pub ops: Vec<EditorOp>,
}

fn default_source() -> String {
    "user".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TransactionResponse {
    pub outcome: ApplyOpsOutcome,
    pub history: HistoryStatus,
}

// A broad propagation (such as a variable mode change) can visit nodes through
// mutable references without changing their values. Reuse these branches too.
fn retain_unchanged(before: &[FigNode], after: &mut [FigNode]) {
    for (old, new) in before.iter().zip(after) {
        if old.shared_with(new) || old.id != new.id {
            continue;
        }
        if old == new {
            *new = old.clone();
        } else {
            retain_unchanged(&old.children, &mut new.children);
        }
    }
}

/// Execute a transactional batch of `EditorOp`s against `doc`, recording an Undo/Redo entry.
pub fn execute_transaction(
    doc: &mut ParsedFigDocument,
    history_store: &mut EditorHistoryStore,
    req: &TransactionRequest,
) -> AppResult<TransactionResponse> {
    execute_with_libraries(doc, history_store, req, &[])
}

fn execute_with_libraries(
    doc: &mut ParsedFigDocument,
    history_store: &mut EditorHistoryStore,
    req: &TransactionRequest,
    libraries: &[ParsedFigDocument],
) -> AppResult<TransactionResponse> {
    if req.ops.is_empty() {
        let status = history_store.get_or_create(&doc.id).status();
        return Ok(TransactionResponse {
            outcome: ApplyOpsOutcome::default(),
            history: status,
        });
    }

    let before_pages = doc.pages.clone();
    let before_variables = doc.variables.clone();
    let before_collections = doc.variable_collections.clone();
    let outcome = match ops::apply_ops_with_libraries(doc, &req.ops, libraries) {
        Ok(outcome) => outcome,
        Err(error) => {
            // An operation may have changed the document before another one failed.
            doc.pages = before_pages;
            doc.variables = before_variables;
            doc.variable_collections = before_collections;
            return Err(error);
        }
    };
    let mut changed_ids = outcome.mutated_node_ids.clone();
    changed_ids.extend(components::follow_edited_components(&before_pages, doc, &outcome));
    if !doc.pages.shared_with(&before_pages) {
        retain_unchanged(&before_pages, &mut doc.pages);
    }
    let after_pages = doc.pages.clone();
    let vars_changed = doc.variables != before_variables || doc.variable_collections != before_collections;

    let edit_state = history_store.get_or_create(&doc.id);
    if vars_changed {
        edit_state.record_with_variables(
            req.label.clone(),
            req.source.clone(),
            req.coalesce_key.clone(),
            before_pages,
            after_pages,
            before_variables,
            doc.variables.clone(),
            before_collections,
            doc.variable_collections.clone(),
            &changed_ids,
            &outcome.deleted_node_ids,
        );
    } else {
        edit_state.record(
            req.label.clone(),
            req.source.clone(),
            req.coalesce_key.clone(),
            before_pages,
            after_pages,
            &changed_ids,
            &outcome.deleted_node_ids,
        );
    }

    Ok(TransactionResponse {
        outcome,
        history: edit_state.status(),
    })
}

/// Undo the most recent transaction on `doc`.
pub fn undo_document(
    doc: &mut ParsedFigDocument,
    history_store: &mut EditorHistoryStore,
) -> AppResult<HistoryStatus> {
    let edit_state = history_store.get_or_create(&doc.id);
    if !edit_state.undo(doc) {
        return Err(AppError::InvalidInput("Nothing to undo".into()));
    }
    doc.node_count = count_all_nodes(doc);
    Ok(edit_state.status())
}

/// Redo the most recently undone transaction on `doc`.
pub fn redo_document(
    doc: &mut ParsedFigDocument,
    history_store: &mut EditorHistoryStore,
) -> AppResult<HistoryStatus> {
    let edit_state = history_store.get_or_create(&doc.id);
    if !edit_state.redo(doc) {
        return Err(AppError::InvalidInput("Nothing to redo".into()));
    }
    doc.node_count = count_all_nodes(doc);
    Ok(edit_state.status())
}

/// Create a brand-new blank editable `.fig` document with a Page 1 and starter Desktop/Mobile artboard.
pub fn create_blank_document(
    name: String,
    role: DocumentRole,
    preset: Option<&str>,
) -> ParsedFigDocument {
    let doc_id = Uuid::new_v4().to_string();
    let (frame_name, frame_w, frame_h) = match preset.unwrap_or("desktop") {
        "mobile" => ("Mobile / 390×844", 390.0, 844.0),
        "tablet" => ("Tablet / 768×1024", 768.0, 1024.0),
        "component" => ("Component Sheet", 960.0, 640.0),
        _ => ("Desktop / 1440×900", 1440.0, 900.0),
    };

    let starter_frame = FigNode::new(crate::figma::parser::Layer {
        id: "1:10".into(),
        doc_id: doc_id.clone(),
        name: frame_name.into(),
        node_type: "FRAME".into(),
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
        x: 0.0,
        y: 0.0,
        width: frame_w,
        height: frame_h,
        corner_radius: 16.0,
        corner_radii: None,
        fills: vec![Paint {
            paint_type: "SOLID".into(),
            visible: true,
            opacity: 1.0,
            color: Some(RgbaColor {
                r: 0.06,
                g: 0.07,
                b: 0.1,
                a: 1.0,
            }),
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

    let page = FigNode::new(crate::figma::parser::Layer {
        id: "0:1".into(),
        doc_id: doc_id.clone(),
        name: "Page 1".into(),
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
        children: vec![starter_frame],
    });

    ParsedFigDocument {
        id: doc_id,
        name: if name.ends_with(".fig") {
            name
        } else {
            format!("{}.fig", name)
        },
        file_path: None,
        role,
        figma_version: 20,
        magic: "fig-kiwi".into(),
        node_count: 3,
        pages: vec![page].into(),
        internal_sets: Vec::new(),
        components: vec![],
        variables: vec![],
        styles: vec![],
        variable_collections: vec![],
        closed_instances: 0,
        images: HashMap::new(),
        thumbnail_data_uri: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::ops::{CreateNodeSpec, NodePatch};
    use crate::figma::parser::find_node;

    #[test]
    fn test_editor_ops_taffy_auto_layout_and_undo_redo() {
        let mut doc = create_blank_document("PixScreen".into(), DocumentRole::Screen, Some("mobile"));
        let doc_id = doc.id.clone();
        let mut history = EditorHistoryStore::default();
        let root_frame_id = doc.pages[0].children[0].id.clone();

        // 1. Enable VERTICAL Auto Layout on root frame + create 2 child rectangles
        let res = execute_transaction(
            &mut doc,
            &mut history,
            &TransactionRequest {
                doc_id: doc_id.clone(),
                label: "Add Auto Layout & Cards".into(),
                source: "user".into(),
                coalesce_key: None,
                ops: vec![
                    EditorOp::ToggleAutoLayout {
                        node_id: root_frame_id.clone(),
                        enabled: true,
                        direction: Some("VERTICAL".into()),
                    },
                    EditorOp::CreateNode {
                        parent_id: root_frame_id.clone(),
                        index: None,
                        spec: CreateNodeSpec {
                            name: Some("Header Card".into()),
                            node_type: "RECTANGLE".into(),
                            x: 0.0,
                            y: 0.0,
                            width: 358.0,
                            height: 80.0,
                            corner_radius: 12.0,
                            fills: None,
                            strokes: None,
                            stroke_weight: None,
                            effects: None,
                            auto_layout: None,
                            text: None,
                            clips_content: None,
                            grid: None,
                            live_control: None,
                            layout_positioning: None,
                            component_key: None,
                            instance_ref: None,
                            bound_variables: None,
                        },
                    },
                    EditorOp::CreateNode {
                        parent_id: root_frame_id.clone(),
                        index: None,
                        spec: CreateNodeSpec {
                            name: Some("Action Button".into()),
                            node_type: "RECTANGLE".into(),
                            x: 0.0,
                            y: 0.0,
                            width: 358.0,
                            height: 48.0,
                            corner_radius: 10.0,
                            fills: None,
                            strokes: None,
                            stroke_weight: None,
                            effects: None,
                            auto_layout: None,
                            text: None,
                            clips_content: None,
                            grid: None,
                            live_control: None,
                            layout_positioning: None,
                            component_key: None,
                            instance_ref: None,
                            bound_variables: None,
                        },
                    },
                ],
            },
        )
        .expect("transaction should succeed");

        assert_eq!(res.outcome.created_node_ids.len(), 2);
        assert!(res.history.can_undo);
        assert!(!res.history.can_redo);

        // Verify taffy computed exact Auto Layout coordinates:
        // padding_top = 16, card1.y = 16, spacing = 12 => card2.y = 16 + 80 + 12 = 108
        let frame = find_node(&doc, &root_frame_id).unwrap();
        assert_eq!(frame.children.len(), 2);
        assert!((frame.children[0].x - 16.0).abs() < 0.1);
        assert!((frame.children[0].y - 16.0).abs() < 0.1);
        assert!((frame.children[1].y - 108.0).abs() < 0.1);

        // 2. Mutate child name & duplicate
        let card1_id = frame.children[0].id.clone();
        execute_transaction(
            &mut doc,
            &mut history,
            &TransactionRequest {
                doc_id: doc_id.clone(),
                label: "Rename Card".into(),
                source: "user".into(),
                coalesce_key: None,
                ops: vec![EditorOp::UpdateNode {
                    node_id: card1_id.clone(),
                    patch: NodePatch {
                        name: Some("Saldo da Conta".into()),
                        ..Default::default()
                    },
                }],
            },
        )
        .unwrap();
        assert_eq!(find_node(&doc, &card1_id).unwrap().name, "Saldo da Conta");

        // 3. Undo twice -> back to empty starter frame
        undo_document(&mut doc, &mut history).unwrap();
        assert_eq!(find_node(&doc, &card1_id).unwrap().name, "Header Card");

        undo_document(&mut doc, &mut history).unwrap();
        assert_eq!(find_node(&doc, &root_frame_id).unwrap().children.len(), 0);

        // 4. Redo -> cards restored with exact taffy coordinates
        redo_document(&mut doc, &mut history).unwrap();
        assert_eq!(find_node(&doc, &root_frame_id).unwrap().children.len(), 2);
        assert!((find_node(&doc, &root_frame_id).unwrap().children[1].y - 108.0).abs() < 0.1);
    }

    #[test]
    fn test_move_button_inside_auto_layout_and_reorder() {
        use crate::editor::ops::NodePositionDelta;

        let mut doc = create_blank_document("Screen".into(), DocumentRole::Screen, Some("desktop"));
        let doc_id = doc.id.clone();
        let mut history = EditorHistoryStore::default();
        let root_frame_id = doc.pages[0].children[0].id.clone();

        // Enable VERTICAL Auto Layout on root frame and insert two DS buttons
        let r1 = execute_transaction(
            &mut doc,
            &mut history,
            &TransactionRequest {
                doc_id: doc_id.clone(),
                label: "Insert buttons".into(),
                source: "user".into(),
                coalesce_key: None,
                ops: vec![
                    EditorOp::ToggleAutoLayout {
                        node_id: root_frame_id.clone(),
                        enabled: true,
                        direction: Some("VERTICAL".into()),
                    },
                    EditorOp::InsertDsComponent {
                        parent_id: root_frame_id.clone(),
                        component_name: "Button".into(),
                        figma_name: "Button/First".into(),
                        component_key: None,
                        x: 0.0,
                        y: 0.0,
                        width: Some(160.0),
                        height: Some(42.0),
                        primary_hex: Some("#EC7000".into()),
                        label_text: Some("Primeiro".into()),
                        token_name: None,
                    },
                    EditorOp::InsertDsComponent {
                        parent_id: root_frame_id.clone(),
                        component_name: "Button".into(),
                        figma_name: "Button/Second".into(),
                        component_key: None,
                        x: 0.0,
                        y: 0.0,
                        width: Some(160.0),
                        height: Some(42.0),
                        primary_hex: Some("#EC7000".into()),
                        label_text: Some("Segundo".into()),
                        token_name: None,
                    },
                ],
            },
        )
        .unwrap();

        let btn1_id = r1.outcome.created_node_ids[0].clone();
        let btn2_id = r1.outcome.created_node_ids[1].clone();

        // 1. Reorder btn2 before btn1 in Auto Layout stack
        execute_transaction(
            &mut doc,
            &mut history,
            &TransactionRequest {
                doc_id: doc_id.clone(),
                label: "Reorder".into(),
                source: "user".into(),
                coalesce_key: None,
                ops: vec![EditorOp::ReparentNode {
                    node_id: btn2_id.clone(),
                    new_parent_id: root_frame_id.clone(),
                    index: Some(0),
                }],
            },
        )
        .unwrap();
        let frame = find_node(&doc, &root_frame_id).unwrap();
        assert_eq!(frame.children[0].id, btn2_id);
        assert!((frame.children[0].y - 16.0).abs() < 0.1);

        // 2. Move btn1 freely to (420, 260) inside the Auto Layout frame -> switches to ABSOLUTE & keeps exact coords!
        execute_transaction(
            &mut doc,
            &mut history,
            &TransactionRequest {
                doc_id: doc_id.clone(),
                label: "Move button freely".into(),
                source: "user".into(),
                coalesce_key: None,
                ops: vec![EditorOp::MoveNodes {
                    moves: vec![NodePositionDelta {
                        node_id: btn1_id.clone(),
                        x: 420.0,
                        y: 260.0,
                        absolute: Some(true),
                    }],
                }],
            },
        )
        .unwrap();
        let moved_btn = find_node(&doc, &btn1_id).unwrap();
        assert_eq!(moved_btn.layout_positioning, "ABSOLUTE");
        assert!((moved_btn.x - 420.0).abs() < 0.1);
        assert!((moved_btn.y - 260.0).abs() < 0.1);
        // Verify internal Label text inside the button STILL stayed centered by button's own Auto Layout!
        assert_eq!(moved_btn.children.len(), 1);
        assert!(moved_btn.children[0].y > 0.0);
    }

    #[test]
    fn test_component_set_variants_overrides_reconciliation_and_modes() {
        use crate::editor::components::{
            instantiate_symbol_in_doc, list_component_sets, switch_instance_variant,
        };
        use crate::editor::modes::apply_variable_mode_to_node;

        let mut doc = create_blank_document("DS".into(), DocumentRole::Screen, Some("desktop"));
        let doc_id = doc.id.clone();
        let mut history = EditorHistoryStore::default();
        let root_id = doc.pages[0].children[0].id.clone();

        // 1. Insert a DS button & turn it into a Component Set (Primary + Secondary variants)
        let r1 = execute_transaction(
            &mut doc,
            &mut history,
            &TransactionRequest {
                doc_id: doc_id.clone(),
                label: "Insert Button".into(),
                source: "user".into(),
                coalesce_key: None,
                ops: vec![EditorOp::InsertDsComponent {
                    parent_id: root_id.clone(),
                    component_name: "Button".into(),
                    figma_name: "ActionButton".into(),
                    component_key: None,
                    x: 40.0,
                    y: 40.0,
                    width: Some(160.0),
                    height: Some(42.0),
                    primary_hex: Some("#6366F1".into()),
                    label_text: Some("Salvar".into()),
                    token_name: Some("color/brand/primary".into()),
                }],
            },
        )
        .unwrap();
        let base_btn_id = r1.outcome.created_node_ids[0].clone();

        let r2 = execute_transaction(
            &mut doc,
            &mut history,
            &TransactionRequest {
                doc_id: doc_id.clone(),
                label: "Create Component Set".into(),
                source: "user".into(),
                coalesce_key: None,
                ops: vec![EditorOp::CreateComponentSet {
                    node_id: base_btn_id,
                    name: Some("ActionButton".into()),
                }],
            },
        )
        .unwrap();
        let set_id = r2.outcome.created_node_ids[0].clone();

        let sets = list_component_sets(&[doc.clone()]);
        assert_eq!(sets.len(), 1);
        assert_eq!(sets[0].variants.len(), 2);

        // 2. Instantiate Primary variant & edit its text override to "Pagar Pix"
        let set_node = find_node(&doc, &set_id).unwrap().clone();
        let inst_id = instantiate_symbol_in_doc(&mut doc, &root_id, &set_node, &doc_id, 40.0, 180.0).unwrap();
        let label_id = find_node(&doc, &inst_id).unwrap().children[0].id.clone();
        execute_transaction(
            &mut doc,
            &mut history,
            &TransactionRequest {
                doc_id: doc_id.clone(),
                label: "Override label".into(),
                source: "user".into(),
                coalesce_key: None,
                ops: vec![EditorOp::UpdateNode {
                    node_id: label_id,
                    patch: NodePatch {
                        text: Some(crate::editor::ops::TextPatch {
                            characters: Some("Pagar Pix".into()),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                }],
            },
        )
        .unwrap();

        // 3. Switch instance to variant=Secondary -> override "Pagar Pix" MUST be preserved!
        let mut docs = vec![doc];
        switch_instance_variant(
            &mut docs,
            0,
            &inst_id,
            &HashMap::from([("variant".into(), "Secondary".into())]),
        )
        .unwrap();
        let swapped = find_node(&docs[0], &inst_id).unwrap();
        assert_eq!(
            swapped.variant_properties.get("variant").map(|s| s.as_str()),
            Some("Secondary")
        );
        assert_eq!(
            swapped.children[0].text.as_ref().unwrap().characters,
            "Pagar Pix"
        );

        // 4. Edit Master Secondary cornerRadius -> the instance follows in the same transaction
        let sec_sym_id = sets[0].variants[1].symbol_id.clone();
        execute_transaction(
            &mut docs[0],
            &mut history,
            &TransactionRequest {
                doc_id: doc_id.clone(),
                label: "Update Master Radius".into(),
                source: "user".into(),
                coalesce_key: None,
                ops: vec![EditorOp::UpdateNode {
                    node_id: sec_sym_id,
                    patch: NodePatch {
                        corner_radius: Some(24.0),
                        ..Default::default()
                    },
                }],
            },
        )
        .unwrap();
        assert!((find_node(&docs[0], &inst_id).unwrap().corner_radius - 24.0).abs() < 0.01);

        // A project-defined brand survives light and dark mode switches.
        let mut profile = crate::design_systems::DesignSystemStore::default().active().clone();
        profile.is_builtin = false;
        profile.id = "project-theme".into();
        profile.brand_color = "#A156CC".into();
        let docs_ro = docs.clone();
        apply_variable_mode_to_node(&docs_ro, &mut docs[0], &root_id, "light", Some(&profile)).unwrap();
        let primary_sym = find_node(&docs[0], &sets[0].variants[0].symbol_id).unwrap();
        let hex = primary_sym.fills[0].color.as_ref().unwrap().to_hex();
        assert_eq!(hex, profile.brand_color);

        let docs_ro2 = docs.clone();
        apply_variable_mode_to_node(&docs_ro2, &mut docs[0], &root_id, "dark", Some(&profile)).unwrap();
        let primary_sym_dark = find_node(&docs[0], &sets[0].variants[0].symbol_id).unwrap();
        assert_eq!(primary_sym_dark.fills[0].color.as_ref().unwrap().to_hex(), profile.brand_color);
    }
}
