//! Edits on the open documents as a whole: what changes in a component also reaches its instances
//! in the other documents.

use crate::editor::components::{components_of, ComponentChange};
use crate::editor::history::{EditorHistoryStore, HistoryStatus};
use crate::editor::modes::VariableChange;
use crate::editor::{execute_with_libraries, redo_document, undo_document, TransactionRequest, TransactionResponse};
use crate::error::{AppError, AppResult};
use crate::figma::parser::{resolve_cross_file_references, ParsedFigDocument};

fn index_of(documents: &[ParsedFigDocument], doc_id: &str) -> AppResult<usize> {
    documents
        .iter()
        .position(|d| d.id == doc_id)
        .ok_or_else(|| AppError::NotFound(format!("Document '{doc_id}' not found")))
}

/// Run `change` on one document and repeat what it did to its components in the other documents.
fn follow_in_others<T>(
    documents: &mut [ParsedFigDocument],
    history: &mut EditorHistoryStore,
    doc_id: &str,
    change: impl FnOnce(&mut ParsedFigDocument, &mut EditorHistoryStore) -> AppResult<T>,
) -> AppResult<T> {
    let at = index_of(documents, doc_id)?;
    let before = (documents.len() > 1).then(|| components_of(&documents[at].pages));
    let before_vars = (documents.len() > 1)
        .then(|| (documents[at].variables.clone(), documents[at].variable_collections.clone()));
    let result = change(&mut documents[at], history)?;
    let open = documents.iter().map(|d| d.id.clone()).collect();
    if let Some(components) = before.and_then(|before| ComponentChange::between(before, &documents[at], open)) {
        for (_, doc) in documents.iter_mut().enumerate().filter(|(i, _)| *i != at) {
            history.follow_library(&components, doc);
        }
    }
    if let Some(var_change) = before_vars
        .and_then(|(bv, bc)| VariableChange::between(&bv, &bc, &documents[at]))
    {
        for (_, doc) in documents.iter_mut().enumerate().filter(|(i, _)| *i != at) {
            history.follow_variables(&var_change, doc);
        }
    }
    resolve_cross_file_references(documents);
    Ok(result)
}

pub fn execute_in_workspace(
    documents: &mut [ParsedFigDocument],
    history: &mut EditorHistoryStore,
    req: &TransactionRequest,
) -> AppResult<TransactionResponse> {
    // A mode assignment needs the current library even when the transaction changes no variables.
    let mut libraries = Vec::new();
    for op in &req.ops {
        let super::ops::EditorOp::SetCollectionMode { collection_id, library_id, .. } = op else { continue };
        if let Some(library) = documents.iter().find(|d| {
            d.id != req.doc_id && library_id.as_ref().is_none_or(|id| id == &d.id)
                && d.variable_collections.iter().any(|c| &c.id == collection_id)
        }) {
            if !libraries.iter().any(|d: &ParsedFigDocument| d.id == library.id) {
                libraries.push(library.clone());
            }
        }
    }
    follow_in_others(documents, history, &req.doc_id, |doc, history| {
        execute_with_libraries(doc, history, req, &libraries)
    })
}

pub fn undo_in_workspace(
    documents: &mut [ParsedFigDocument],
    history: &mut EditorHistoryStore,
    doc_id: &str,
) -> AppResult<HistoryStatus> {
    follow_in_others(documents, history, doc_id, undo_document)
}

pub fn redo_in_workspace(
    documents: &mut [ParsedFigDocument],
    history: &mut EditorHistoryStore,
    doc_id: &str,
) -> AppResult<HistoryStatus> {
    follow_in_others(documents, history, doc_id, redo_document)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figma::parser::{find_node, parse_fig_bytes_with_archive, DocumentRole, FigNode, RawFigArchive};
    use crate::figma::roundtrip::serialize_document_to_fig_bytes;
    use crate::figma::showcase::{generate_showcase_app_fig, generate_showcase_ds_fig};
    use serde_json::{json, Value};

    const LIBRARY: usize = 0;
    const SCREEN: usize = 1;
    // "Primary, size=md" in the library, and one of its instances on the screen.
    const BUTTON: &str = "10:201";
    const USE: &str = "20:210";

    struct Workspace {
        documents: Vec<ParsedFigDocument>,
        history: EditorHistoryStore,
        screen_archive: RawFigArchive,
    }

    impl Workspace {
        fn open() -> Self {
            let library = generate_showcase_ds_fig().unwrap();
            let library = parse_fig_bytes_with_archive(&library, None, "DS.fig".into(), DocumentRole::DesignSystem).unwrap().0;
            let screen = generate_showcase_app_fig().unwrap();
            let (screen, screen_archive) =
                parse_fig_bytes_with_archive(&screen, None, "App.fig".into(), DocumentRole::Screen).unwrap();
            let mut documents = vec![library, screen];
            resolve_cross_file_references(&mut documents);
            Self { documents, history: EditorHistoryStore::default(), screen_archive }
        }

        fn run(&mut self, doc: usize, op: Value) {
            let request = TransactionRequest {
                doc_id: self.documents[doc].id.clone(),
                label: "edit".into(),
                source: "user".into(),
                coalesce_key: None,
                ops: vec![serde_json::from_value(op).unwrap()],
            };
            execute_in_workspace(&mut self.documents, &mut self.history, &request).unwrap();
        }

        fn patch(&mut self, doc: usize, id: &str, patch: Value) {
            self.run(doc, json!({ "op": "update_node", "nodeId": id, "patch": patch }));
        }

        fn undo(&mut self, doc: usize) {
            let id = self.documents[doc].id.clone();
            undo_in_workspace(&mut self.documents, &mut self.history, &id).unwrap();
        }

        fn redo(&mut self, doc: usize) {
            let id = self.documents[doc].id.clone();
            redo_in_workspace(&mut self.documents, &mut self.history, &id).unwrap();
        }

        fn node(&self, doc: usize, id: &str) -> &FigNode {
            find_node(&self.documents[doc], id).unwrap()
        }

        fn dirty(&mut self, doc: usize) -> bool {
            let id = self.documents[doc].id.clone();
            self.history.get_or_create(&id).dirty
        }

        /// The screen as it would be read back after saving it now.
        fn saved_screen(&mut self) -> ParsedFigDocument {
            let id = self.documents[SCREEN].id.clone();
            let state = self.history.get_or_create(&id);
            let bytes = serialize_document_to_fig_bytes(
                &self.documents[SCREEN],
                Some(&self.screen_archive),
                &state.mutated_node_ids,
                &state.deleted_node_ids,
            )
            .unwrap();
            parse_fig_bytes_with_archive(&bytes, None, "App.fig".into(), DocumentRole::Screen).unwrap().0
        }

        fn radius(&mut self) -> (f64, f64) {
            let shown = self.node(SCREEN, USE).corner_radius;
            (shown, find_node(&self.saved_screen(), USE).unwrap().corner_radius)
        }
    }

    #[test]
    fn a_component_edit_reaches_the_screen_and_its_saved_file() {
        let mut ws = Workspace::open();
        ws.patch(LIBRARY, BUTTON, json!({ "cornerRadius": 31.0 }));
        assert_eq!(ws.radius(), (31.0, 31.0));
        assert!(ws.dirty(SCREEN));
    }

    #[test]
    fn undo_and_redo_in_the_library_also_move_the_screen() {
        let mut ws = Workspace::open();
        ws.patch(LIBRARY, BUTTON, json!({ "cornerRadius": 31.0 }));
        ws.undo(LIBRARY);
        assert_eq!(ws.radius(), (12.0, 12.0));
        ws.redo(LIBRARY);
        assert_eq!(ws.radius(), (31.0, 31.0));
    }

    #[test]
    fn an_instance_keeps_its_own_values() {
        let mut ws = Workspace::open();
        ws.patch(SCREEN, USE, json!({ "cornerRadius": 5.0 }));
        ws.patch(LIBRARY, BUTTON, json!({ "name": "variant=Primary, size=md " }));
        assert_eq!(ws.radius(), (5.0, 5.0));
        ws.patch(LIBRARY, BUTTON, json!({ "cornerRadius": 31.0 }));
        ws.undo(LIBRARY);
        assert_eq!(ws.radius(), (5.0, 5.0));
    }

    #[test]
    fn undo_on_the_screen_keeps_what_the_library_changed_since() {
        let mut ws = Workspace::open();
        ws.patch(SCREEN, USE, json!({ "name": "Renamed" }));
        ws.patch(LIBRARY, BUTTON, json!({ "cornerRadius": 31.0 }));
        ws.undo(SCREEN);
        assert_ne!(ws.node(SCREEN, USE).name, "Renamed");
        assert_eq!(ws.radius(), (31.0, 31.0));
        ws.redo(SCREEN);
        assert_eq!(ws.node(SCREEN, USE).name, "Renamed");
        assert_eq!(ws.radius(), (31.0, 31.0));
    }

    #[test]
    fn a_component_without_instances_leaves_the_screen_clean() {
        let mut ws = Workspace::open();
        // "Outline, size=md" is not used on the screen.
        ws.patch(LIBRARY, "10:203", json!({ "cornerRadius": 31.0 }));
        assert!(!ws.dirty(SCREEN));
    }

    #[test]
    fn a_component_of_another_file_with_the_same_guid_is_not_followed() {
        let mut ws = Workspace::open();
        let twin = Workspace::open().documents.remove(LIBRARY);
        ws.documents.push(twin);
        ws.patch(2, BUTTON, json!({ "cornerRadius": 31.0 }));
        assert_eq!(ws.node(SCREEN, USE).corner_radius, 12.0);
        assert!(!ws.dirty(SCREEN));
    }

    #[test]
    fn a_reopened_library_is_still_followed_by_component_key() {
        let mut ws = Workspace::open();
        // Reopening gives the library a new ID, and the screen still names the old one.
        ws.documents[LIBRARY].id = "reopened".into();
        ws.patch(LIBRARY, BUTTON, json!({ "cornerRadius": 31.0 }));
        assert_eq!(ws.radius(), (31.0, 31.0));
    }

    #[test]
    fn an_instance_beside_its_component_is_saved_following_it() {
        let mut ws = Workspace::open();
        let reopen = |doc: &ParsedFigDocument, archive: Option<&RawFigArchive>, history: &mut EditorHistoryStore| {
            let state = history.get_or_create(&doc.id);
            let bytes = serialize_document_to_fig_bytes(doc, archive, &state.mutated_node_ids, &state.deleted_node_ids).unwrap();
            parse_fig_bytes_with_archive(&bytes, None, "DS.fig".into(), DocumentRole::DesignSystem).unwrap()
        };
        // Place an instance in the library itself and read the file back, as a later session would.
        let library = generate_showcase_ds_fig().unwrap();
        let (mut library, archive) =
            parse_fig_bytes_with_archive(&library, None, "DS.fig".into(), DocumentRole::DesignSystem).unwrap();
        let symbol = find_node(&library, BUTTON).unwrap().clone();
        let (page, source) = (library.pages[0].id.clone(), library.id.clone());
        let placed = crate::editor::components::instantiate_symbol_in_doc(&mut library, &page, &symbol, &source, 0., 0.).unwrap();
        ws.history.get_or_create(&source).mutated_node_ids.insert(placed.clone());
        let (library, archive) = reopen(&library, Some(&archive), &mut ws.history);
        ws.documents = vec![library];

        ws.patch(LIBRARY, BUTTON, json!({ "cornerRadius": 31.0 }));

        assert_eq!(ws.node(LIBRARY, &placed).corner_radius, 31.0);
        let saved = reopen(&ws.documents[LIBRARY], Some(&archive), &mut ws.history).0;
        assert_eq!(find_node(&saved, &placed).unwrap().corner_radius, 31.0);
    }

    #[test]
    fn an_instance_restored_by_undo_has_what_the_library_changed_meanwhile() {
        let mut ws = Workspace::open();
        // "Primary, size=lg" has a single instance, so the change finds nothing to update.
        let (master, only) = ("10:204", "20:195");
        ws.run(SCREEN, json!({ "op": "delete_nodes", "nodeIds": [only] }));
        ws.patch(LIBRARY, master, json!({ "cornerRadius": 31.0 }));
        ws.undo(SCREEN);
        assert_eq!(ws.node(SCREEN, only).corner_radius, 31.0);
        assert_eq!(find_node(&ws.saved_screen(), only).unwrap().corner_radius, 31.0);
        ws.patch(LIBRARY, master, json!({ "cornerRadius": 40.0 }));
        assert_eq!(ws.node(SCREEN, only).corner_radius, 40.0);
    }

    #[test]
    fn a_library_copy_inside_the_screen_file_still_follows_the_library() {
        let mut ws = Workspace::open();
        // Real Figma files carry a copy of the component outside their pages, which makes the link local.
        let screen = ws.documents[SCREEN].id.clone();
        let link = crate::editor::ops::find_node_mut(&mut ws.documents[SCREEN], USE).unwrap().instance_ref.as_mut().unwrap();
        link.resolution = "local".into();
        link.source_doc_id = Some(screen);
        ws.patch(LIBRARY, BUTTON, json!({ "cornerRadius": 31.0 }));
        assert_eq!(ws.node(SCREEN, USE).corner_radius, 31.0);
    }

    #[test]
    fn layers_added_to_or_removed_from_a_component_reach_the_saved_screen() {
        let mut ws = Workspace::open();
        let label = ws.node(LIBRARY, BUTTON).children[0].id.clone();
        let layers = |ws: &mut Workspace| {
            (ws.node(SCREEN, USE).children.len(), find_node(&ws.saved_screen(), USE).unwrap().children.len())
        };

        ws.run(LIBRARY, json!({ "op": "duplicate_nodes", "nodeIds": [label] }));
        assert_eq!(layers(&mut ws), (2, 2));
        ws.undo(LIBRARY);
        assert_eq!(layers(&mut ws), (1, 1));

        ws.run(LIBRARY, json!({ "op": "delete_nodes", "nodeIds": [label] }));
        assert_eq!(layers(&mut ws), (0, 0));
        ws.undo(LIBRARY);
        assert_eq!(layers(&mut ws), (1, 1));
    }

    #[test]
    fn layers_of_a_component_reach_the_saved_screen() {
        let mut ws = Workspace::open();
        let label = ws.node(LIBRARY, BUTTON).children[0].id.clone();
        ws.patch(LIBRARY, &label, json!({ "opacity": 0.5, "grid": { "columnSpan": 2 }, "liveControl": true }));
        let check = |layer: &FigNode| {
            assert_eq!(layer.opacity, 0.5);
            assert_eq!(layer.grid.as_ref().unwrap().column_span, 2);
            assert_eq!(layer.live_control, Some(true));
        };
        check(&ws.node(SCREEN, USE).children[0]);
        check(&find_node(&ws.saved_screen(), USE).unwrap().children[0]);
        ws.undo(LIBRARY);
        let layer = &ws.node(SCREEN, USE).children[0];
        assert!(layer.grid.is_none() && layer.live_control.is_none());
        ws.redo(LIBRARY);
        check(&ws.node(SCREEN, USE).children[0]);
    }

    #[test]
    fn update_document_variables_propagates_to_screens_and_reverts_on_library_undo() {
        let mut ws = Workspace::open();
        let original_hex = ws
            .node(SCREEN, USE)
            .fills
            .first()
            .and_then(|p| p.color.as_ref())
            .unwrap()
            .to_hex();
        let bound_name = ws
            .node(SCREEN, USE)
            .fills
            .first()
            .and_then(|p| p.bound_variable.clone())
            .expect("showcase button uses a bound fill variable");
        let collection_name = ws.documents[LIBRARY]
            .variables
            .iter()
            .find(|v| v.name.eq_ignore_ascii_case(&bound_name))
            .map(|v| v.collection_name.clone())
            .unwrap_or_else(|| "Theme".into());

        ws.run(
            LIBRARY,
            json!({
                "op": "update_document_variables",
                "createMissing": false,
                "updates": [{
                    "collectionName": collection_name,
                    "variableName": bound_name,
                    "valueType": "COLOR",
                    "modeValues": { "dark": "#22C55E", "light": "#16A34A" }
                }]
            }),
        );
        let updated_hex = ws.node(SCREEN, USE).fills[0].color.as_ref().unwrap().to_hex();
        assert_eq!(updated_hex, "#22C55E");
        assert!(ws.dirty(SCREEN));

        // Undo on library reverts BOTH library variable and screen fill
        ws.undo(LIBRARY);
        let reverted_hex = ws.node(SCREEN, USE).fills[0].color.as_ref().unwrap().to_hex();
        assert_eq!(reverted_hex, original_hex);

        // Redo on library re-applies to screen
        ws.redo(LIBRARY);
        assert_eq!(ws.node(SCREEN, USE).fills[0].color.as_ref().unwrap().to_hex(), "#22C55E");
    }

    #[test]
    fn update_document_variables_supports_all_types_default_mode_alias_clear_and_roundtrip() {
        use crate::figma::parser::RawFigmaVariable;
        use std::collections::HashMap;

        let mut ws = Workspace::open();
        let lib_bytes = generate_showcase_ds_fig().unwrap();
        let (mut lib_doc, lib_archive) =
            parse_fig_bytes_with_archive(&lib_bytes, None, "DS.fig".into(), DocumentRole::DesignSystem).unwrap();
        let col = lib_doc.variable_collections[0].clone();
        let col_id = col.id.clone();
        let col_name = col.name.clone();
        let default_mode = col.default_mode_id.clone();
        let alt_mode = col
            .modes
            .iter()
            .find(|m| m.mode_id != default_mode)
            .map(|m| m.mode_id.clone())
            .unwrap_or_else(|| default_mode.clone());

        // Seed FLOAT, STRING, BOOLEAN, and an aliased COLOR variable in the library document.
        lib_doc.variables.push(RawFigmaVariable {
            id: "10:901".into(),
            doc_id: lib_doc.id.clone(),
            name: "spacing/card".into(),
            collection_id: col_id.clone(),
            collection_name: col_name.clone(),
            value_type: "FLOAT".into(),
            value: json!(12.0),
            mode_values: HashMap::from([
                (default_mode.clone(), json!(12.0)),
                (alt_mode.clone(), json!(16.0)),
            ]),
            color_formulas: Default::default(),
            alias_target: None,
        });
        lib_doc.variables.push(RawFigmaVariable {
            id: "10:902".into(),
            doc_id: lib_doc.id.clone(),
            name: "font/family".into(),
            collection_id: col_id.clone(),
            collection_name: col_name.clone(),
            value_type: "STRING".into(),
            value: json!("Inter"),
            mode_values: HashMap::from([(default_mode.clone(), json!("Inter"))]),
            color_formulas: Default::default(),
            alias_target: None,
        });
        lib_doc.variables.push(RawFigmaVariable {
            id: "10:903".into(),
            doc_id: lib_doc.id.clone(),
            name: "feature/compact".into(),
            collection_id: col_id.clone(),
            collection_name: col_name.clone(),
            value_type: "BOOLEAN".into(),
            value: json!(false),
            mode_values: HashMap::from([(default_mode.clone(), json!(false))]),
            color_formulas: Default::default(),
            alias_target: None,
        });
        lib_doc.variables.push(RawFigmaVariable {
            id: "10:904".into(),
            doc_id: lib_doc.id.clone(),
            name: "semantic/brand".into(),
            collection_id: col_id.clone(),
            collection_name: col_name.clone(),
            value_type: "COLOR".into(),
            value: json!("#4F46E5"),
            mode_values: HashMap::from([(default_mode.clone(), json!("#4F46E5"))]),
            color_formulas: Default::default(),
            alias_target: Some("palette/indigo-600".into()),
        });
        ws.documents[LIBRARY] = lib_doc;
        resolve_cross_file_references(&mut ws.documents);

        // Update all four types using "default" mode resolution (and an explicit mode for FLOAT).
        ws.run(
            LIBRARY,
            json!({
                "op": "update_document_variables",
                "createMissing": false,
                "updates": [
                    {
                        "collectionName": col_id,
                        "variableName": "spacing/card",
                        "valueType": "FLOAT",
                        "modeValues": { "default": 20.0 }
                    },
                    {
                        "collectionName": col_id,
                        "variableName": "font/family",
                        "valueType": "STRING",
                        "modeValues": { "default": "Geist" }
                    },
                    {
                        "collectionName": col_id,
                        "variableName": "feature/compact",
                        "valueType": "BOOLEAN",
                        "modeValues": { "default": true }
                    },
                    {
                        "collectionName": col_id,
                        "variableName": "semantic/brand",
                        "valueType": "COLOR",
                        "modeValues": { "default": "#10B981" }
                    }
                ]
            }),
        );

        let find_var = |ws: &Workspace, name: &str| {
            ws.documents[LIBRARY]
                .variables
                .iter()
                .find(|v| v.name == name)
                .unwrap()
                .clone()
        };

        let spacing = find_var(&ws, "spacing/card");
        assert_eq!(spacing.value, json!(20.0));
        assert_eq!(spacing.mode_values.get(&default_mode), Some(&json!(20.0)));
        assert_eq!(spacing.mode_values.get(&alt_mode), Some(&json!(16.0)));
        assert!(!spacing.mode_values.contains_key("default"));

        assert_eq!(find_var(&ws, "font/family").value, json!("Geist"));
        assert_eq!(find_var(&ws, "feature/compact").value, json!(true));
        let brand = find_var(&ws, "semantic/brand");
        assert_eq!(brand.value, json!("#10B981"));
        assert_eq!(brand.alias_target, None);

        // Save library .fig and re-parse to verify lossless round-trip of all mutated variable types.
        let lib_id = ws.documents[LIBRARY].id.clone();
        let state = ws.history.get_or_create(&lib_id);
        let saved_bytes = serialize_document_to_fig_bytes(
            &ws.documents[LIBRARY],
            Some(&lib_archive),
            &state.mutated_node_ids,
            &state.deleted_node_ids,
        )
        .unwrap();
        let (reparsed, _) =
            parse_fig_bytes_with_archive(&saved_bytes, None, "DS.fig".into(), DocumentRole::DesignSystem).unwrap();
        assert_eq!(
            reparsed.variables.iter().find(|v| v.name == "spacing/card").unwrap().value,
            json!(20.0)
        );
        assert_eq!(
            reparsed.variables.iter().find(|v| v.name == "font/family").unwrap().value,
            json!("Geist")
        );
        assert_eq!(
            reparsed.variables.iter().find(|v| v.name == "feature/compact").unwrap().value,
            json!(true)
        );
        assert_eq!(
            reparsed.variables.iter().find(|v| v.name == "semantic/brand").unwrap().value,
            json!("#10B981")
        );

        // Undo restores values AND alias_target; redo re-applies.
        ws.undo(LIBRARY);
        assert_eq!(find_var(&ws, "spacing/card").value, json!(12.0));
        assert_eq!(find_var(&ws, "font/family").value, json!("Inter"));
        assert_eq!(find_var(&ws, "feature/compact").value, json!(false));
        assert_eq!(find_var(&ws, "semantic/brand").alias_target.as_deref(), Some("palette/indigo-600"));

        ws.redo(LIBRARY);
        assert_eq!(find_var(&ws, "spacing/card").value, json!(20.0));
        assert_eq!(find_var(&ws, "semantic/brand").alias_target, None);
    }
}
