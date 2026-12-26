use crate::editor::compose::{
    compose_frame_staged, find_library_symbol, instantiate_component_staged, Layer, MAX_DEPTH,
    MAX_ELEMENTS,
};
use crate::editor::ops::ApplyOpsOutcome;
use crate::figma::parser::find_node;
use crate::workspace::WorkspaceState;
use serde_json::{json, Value};

fn auto_layout_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "direction": { "type": "string", "enum": ["HORIZONTAL", "VERTICAL"] },
            "mode": { "type": "string", "enum": ["HORIZONTAL", "VERTICAL"] },
            "spacing": { "type": "number", "minimum": 0 },
            "padding": { "type": "number", "minimum": 0 },
            "paddingX": { "type": "number", "minimum": 0 },
            "paddingY": { "type": "number", "minimum": 0 },
            "paddingTop": { "type": "number", "minimum": 0 },
            "paddingRight": { "type": "number", "minimum": 0 },
            "paddingBottom": { "type": "number", "minimum": 0 },
            "paddingLeft": { "type": "number", "minimum": 0 },
            "primaryAlign": { "type": "string", "enum": ["MIN", "CENTER", "MAX", "SPACE_BETWEEN"] },
            "counterAlign": { "type": "string", "enum": ["MIN", "CENTER", "MAX"] },
            "primarySizing": { "type": "string", "enum": ["FIXED", "AUTO"] },
            "counterSizing": { "type": "string", "enum": ["FIXED", "AUTO"] },
            "wrap": { "type": "boolean" }
        }
    })
}

fn element_item_schema() -> Value {
    json!({
        "type": "object",
        "description": "Provide either nodeType (FRAME, RECTANGLE, ELLIPSE, LINE, TEXT) or a component selector (componentName, componentKey, componentSetId, symbolId). FRAME items may recursively nest elements up to depth 6.",
        "properties": {
            "nodeType": { "type": "string", "enum": ["FRAME", "RECTANGLE", "ELLIPSE", "LINE", "TEXT"] },
            "name": { "type": "string" },
            "componentName": { "type": "string" },
            "componentKey": { "type": "string" },
            "componentSetId": { "type": "string" },
            "symbolId": { "type": "string" },
            "figmaName": { "type": "string" },
            "labelText": { "type": "string" },
            "variantProps": {
                "type": "object",
                "additionalProperties": { "type": "string" }
            },
            "componentProps": {
                "type": "object",
                "additionalProperties": {}
            },
            "x": { "type": "number" },
            "y": { "type": "number" },
            "width": { "type": "number" },
            "height": { "type": "number" },
            "fillHex": { "type": "string" },
            "fillToken": { "type": "string" },
            "strokeHex": { "type": "string" },
            "strokeToken": { "type": "string" },
            "strokeWeight": { "type": "number" },
            "cornerRadius": { "type": "number" },
            "radiusToken": { "type": "string" },
            "text": { "type": "string" },
            "textToken": { "type": "string" },
            "fontSize": { "type": "number" },
            "fontWeight": { "type": "integer" },
            "autoLayoutDirection": { "type": "string", "enum": ["HORIZONTAL", "VERTICAL"] },
            "spacing": { "type": "number" },
            "padding": { "type": "number" },
            "autoLayout": auto_layout_schema(),
            "elements": {
                "type": "array",
                "items": { "type": "object" }
            },
            "children": {
                "type": "array",
                "items": { "type": "object" }
            }
        }
    })
}

pub(super) fn schema() -> Value {
    json!({
        "name": "compose_frame",
        "description": format!("Create a frame and its nested layers (up to depth {MAX_DEPTH} and {MAX_ELEMENTS} total elements) in one undoable Design edit. Supports Auto Layout, semantic tokens (fillToken, strokeToken, radiusToken, textToken), root multi-collection modes, and real library Component Set instantiation with variantProps and componentProps. Use a pageId from list_frames for parentId. Omit x to position beside existing frames."),
        "inputSchema": {
            "type": "object",
            "properties": {
                "docId": { "type": "string" },
                "parentId": { "type": "string" },
                "name": { "type": "string" },
                "x": { "type": "number" },
                "y": { "type": "number" },
                "width": { "type": "number", "minimum": 1 },
                "height": { "type": "number", "minimum": 1 },
                "cornerRadius": { "type": "number", "minimum": 0 },
                "radiusToken": { "type": "string" },
                "fillHex": { "type": "string" },
                "fillToken": { "type": "string" },
                "strokeHex": { "type": "string" },
                "strokeToken": { "type": "string" },
                "strokeWeight": { "type": "number", "minimum": 0 },
                "autoLayoutDirection": { "type": "string", "enum": ["HORIZONTAL", "VERTICAL"] },
                "spacing": { "type": "number" },
                "padding": { "type": "number" },
                "autoLayout": auto_layout_schema(),
                "modes": {
                    "type": "object",
                    "description": "Optional collectionName -> modeName map (e.g. { Theme: 'Dark', Style: 'Vega' }).",
                    "additionalProperties": { "type": "string" }
                },
                "elements": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": MAX_ELEMENTS,
                    "items": element_item_schema()
                }
            },
            "required": ["docId", "parentId", "name", "width", "height", "elements"]
        }
    })
}

pub(super) fn create(ws: &mut WorkspaceState, tool: &str, args: &Value) -> Result<String, String> {
    let doc_id = args["docId"].as_str().ok_or("docId is required")?;
    let parent_id = args["parentId"].as_str().ok_or("parentId is required")?;
    let doc_idx = ws
        .documents
        .iter()
        .position(|d| d.id == doc_id)
        .ok_or("Document not found")?;
    let parent = find_node(&ws.documents[doc_idx], parent_id).ok_or("Parent not found")?;
    if parent.locked
        || !matches!(
            parent.node_type.as_str(),
            "CANVAS" | "PAGE" | "FRAME" | "GROUP" | "SECTION" | "SYMBOL" | "COMPONENT" | "INSTANCE"
        )
    {
        return Err("Select an unlocked page or container".into());
    }

    if tool == "compose_frame" {
        let ds = ws.active_ds().clone();
        let name = args["name"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or("name is required")?;
        let label = format!("Agente: Criar tela '{name}'");
        let before = ws.documents[doc_idx].pages.clone();
        let (frame_id, created_ids, updated_doc) =
            compose_frame_staged(&ws.documents, doc_idx, parent_id, &ds, args)?;
        let after = updated_doc.pages.clone();
        ws.documents[doc_idx] = updated_doc;
        let stack = ws.history.get_or_create(doc_id);
        stack.record(
            label,
            "ai_mcp".into(),
            None,
            before,
            after,
            &created_ids,
            &[],
        );
        let history = stack.status();
        let outcome = ApplyOpsOutcome {
            created_node_ids: created_ids.clone(),
            mutated_node_ids: created_ids,
            deleted_node_ids: vec![],
            primary_selected_id: Some(frame_id.clone()),
        };
        return Ok(
            json!({"docId": doc_id, "frameId": frame_id, "outcome": outcome, "history": history})
                .to_string(),
        );
    }

    if tool == "instantiate_component"
        || (tool == "insert_ds_component"
            && find_library_symbol(
                &ws.documents,
                ws.active_ds(),
                args["componentSetId"].as_str(),
                args["symbolId"].as_str(),
                args["componentKey"].as_str(),
                args["componentName"].as_str(),
                None,
            )
            .is_some())
    {
        let ds = ws.active_ds().clone();
        let comp_label = args["componentName"]
            .as_str()
            .or_else(|| args["componentKey"].as_str())
            .or_else(|| args["componentSetId"].as_str())
            .or_else(|| args["symbolId"].as_str())
            .unwrap_or("componente");
        let label = if tool == "insert_ds_component" {
            format!("Agente: Inserir componente ({})", ds.name)
        } else {
            format!("Agente: Instanciar '{comp_label}'")
        };
        let before = ws.documents[doc_idx].pages.clone();
        let (node_id, created_ids, updated_doc) =
            instantiate_component_staged(&ws.documents, doc_idx, parent_id, &ds, args)?;
        let after = updated_doc.pages.clone();
        ws.documents[doc_idx] = updated_doc;
        let stack = ws.history.get_or_create(doc_id);
        stack.record(
            label,
            "ai_mcp".into(),
            None,
            before,
            after,
            &created_ids,
            &[],
        );
        let history = stack.status();
        let outcome = ApplyOpsOutcome {
            created_node_ids: created_ids.clone(),
            mutated_node_ids: created_ids,
            deleted_node_ids: vec![],
            primary_selected_id: Some(node_id.clone()),
        };
        return Ok(
            json!({"docId": doc_id, "nodeId": node_id, "outcome": outcome, "history": history})
                .to_string(),
        );
    }

    let layer = Layer::parse(args)?;
    let mut ops = Vec::new();
    let label = match tool {
        "create_frame" => {
            let name = layer.name.as_deref().unwrap_or("Frame");
            let label = format!("Agente: Criar Frame '{name}'");
            ops.push(layer.shape(parent_id, true)?);
            label
        }
        "create_element" => {
            let label = format!("Agente: Criar {}", layer.node_type.as_deref().unwrap_or(""));
            ops.push(layer.shape(parent_id, false)?);
            label
        }
        "insert_ds_component" => {
            let label = format!("Agente: Inserir componente ({})", ws.active_ds().name);
            ops.push(layer.component(parent_id, ws.active_ds())?);
            label
        }
        _ => return Err("Unsupported creation tool".into()),
    };
    let res = super::commit_ai_ops(ws, doc_id, label, ops)?;
    Ok(json!(res).to_string())
}
