use crate::editor::compose::{frame_ops, Layer, MAX_ELEMENTS};
use crate::figma::parser::find_node;
use crate::workspace::WorkspaceState;
use serde_json::{json, Value};

pub(super) fn schema() -> Value {
    json!({
        "name":"compose_frame",
        "description":"Create a frame and its layers in one undoable Design edit. Use a pageId from list_frames for parentId. Omit x to position beside existing frames. Each element uses local coordinates and either nodeType (shape or text) or componentName (active DS). Returns docId and frameId for inspection.",
        "inputSchema":{
            "type":"object",
            "properties":{
                "docId":{"type":"string"}, "parentId":{"type":"string"}, "name":{"type":"string"},
                "x":{"type":"number"}, "y":{"type":"number"}, "width":{"type":"number","minimum":1},
                "height":{"type":"number","minimum":1}, "cornerRadius":{"type":"number","minimum":0},
                "fillHex":{"type":"string"},
                "elements":{
                    "type":"array","minItems":1,"maxItems":MAX_ELEMENTS,
                    "items":{
                        "type":"object",
                        "description":"Provide exactly one of nodeType (shape or text) or componentName (active DS component).",
                        "properties":{
                            "nodeType":{"type":"string","enum":["RECTANGLE","ELLIPSE","LINE","TEXT"]},
                            "name":{"type":"string"}, "componentName":{"type":"string"},
                            "figmaName":{"type":"string"}, "labelText":{"type":"string"},
                            "x":{"type":"number"},"y":{"type":"number"},
                            "width":{"type":"number"},"height":{"type":"number"},
                            "fillHex":{"type":"string"},"cornerRadius":{"type":"number"},
                            "text":{"type":"string"},"fontSize":{"type":"number"},"fontWeight":{"type":"integer"}
                        }
                    }
                }
            },
            "required":["docId","parentId","name","width","height","elements"]
        }
    })
}

pub(super) fn create(ws: &mut WorkspaceState, tool: &str, args: &Value) -> Result<String, String> {
    let doc_id = args["docId"].as_str().ok_or("docId is required")?;
    let parent_id = args["parentId"].as_str().ok_or("parentId is required")?;
    let doc = ws
        .documents
        .iter()
        .find(|d| d.id == doc_id)
        .ok_or("Document not found")?;
    let parent = find_node(doc, parent_id).ok_or("Parent not found")?;
    if parent.locked
        || !matches!(
            parent.node_type.as_str(),
            "CANVAS" | "PAGE" | "FRAME" | "GROUP" | "SECTION" | "SYMBOL" | "COMPONENT" | "INSTANCE"
        )
    {
        return Err("Select an unlocked page or container".into());
    }
    let layer = Layer::parse(args)?;
    let mut frame_id = None;
    let mut ops = Vec::new();
    let label = match tool {
        "compose_frame" => {
            let name = layer
                .name
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .ok_or("name is required")?;
            let label = format!("Agente: Criar tela '{name}'");
            let (id, frame) = frame_ops(doc, parent, ws.active_ds(), layer, args)?;
            ops = frame;
            frame_id = Some(id);
            label
        }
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
    let mut res = super::commit_ai_ops(ws, doc_id, label, ops)?;
    if let Some(frame_id) = frame_id {
        res.outcome.primary_selected_id = Some(frame_id.clone());
        return Ok(
            json!({"docId":doc_id,"frameId":frame_id,"outcome":res.outcome,"history":res.history})
                .to_string(),
        );
    }
    Ok(json!(res).to_string())
}
