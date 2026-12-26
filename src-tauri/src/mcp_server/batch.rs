//! Batch only existing-layer updates, so no caller can nest tools or bypass the
//! layer limit by duplicating a subtree. All items use one document and undo step.
use super::*;

pub(super) fn schema() -> Value {
    json!({
        "name":"batch",
        "description":"Apply 1–128 changes to existing layers in one atomic Canvas edit. Each item accepts update_node fields except docId.",
        "inputSchema":{"type":"object","additionalProperties":false,"required":["docId","updates"],"properties":{
            "docId":{"type":"string"},
            "updates":{"type":"array","minItems":1,"maxItems":128,"items":{
                "type":"object","additionalProperties":false,"required":["nodeId"],"properties":{
                    "nodeId":{"type":"string"}, "name":{"type":"string"}, "text":{"type":"string"},
                    "fillHex":{"type":"string"}, "fontSize":{"type":"number"},
                    "x":{"type":"number"}, "y":{"type":"number"}, "width":{"type":"number"},
                    "height":{"type":"number"}, "cornerRadius":{"type":"number"}, "opacity":{"type":"number"}
                }
            }}
        }}
    })
}

pub(super) fn run(ws: &mut WorkspaceState, args: &Value) -> (String, bool) {
    let Some(doc_id) = args["docId"].as_str() else {
        return ("docId is required.".into(), false);
    };
    let Some(updates) = args["updates"]
        .as_array()
        .filter(|u| (1..=128).contains(&u.len()))
    else {
        return ("Expected 1–128 updates.".into(), false);
    };
    let properties = &schema()["inputSchema"]["properties"]["updates"]["items"]["properties"];
    let mut ops = Vec::with_capacity(updates.len());
    for item in updates {
        let Some(id) = item["nodeId"].as_str() else {
            return ("nodeId is required.".into(), false);
        };
        let values = item.as_object().unwrap();
        if values.len() < 2
            || values
                .iter()
                .any(|(key, value)| match properties[key]["type"].as_str() {
                    Some("string") => !value.is_string(),
                    Some("number") => !value.is_number(),
                    _ => true,
                })
            || item["fillHex"]
                .as_str()
                .is_some_and(|hex| !hex.is_ascii() || parse_hex_color(hex).is_none())
        {
            return ("Invalid update fields.".into(), false);
        }
        ops.push(update(id, item));
    }
    run_ai_ops(ws, doc_id, "Agente: Atualizar camadas".into(), ops)
}

pub(super) fn update(node_id: &str, args: &Value) -> EditorOp {
    let mut patch = NodePatch {
        name: args["name"].as_str().map(str::to_owned),
        x: args["x"].as_f64(),
        y: args["y"].as_f64(),
        width: args["width"].as_f64(),
        height: args["height"].as_f64(),
        corner_radius: args["cornerRadius"].as_f64(),
        opacity: args["opacity"].as_f64(),
        ..Default::default()
    };
    if let Some(hex) = args.get("fillHex").and_then(|v| v.as_str()) {
        if let Some(c) = parse_hex_color(hex) {
            patch.fills = Some(vec![Paint {
                paint_type: "SOLID".into(),
                visible: true,
                opacity: 1.0,
                color: Some(c),
                image_hash: None,
                bound_variable: None,
                gradient_stops: vec![],
                gradient_transform: None,
                image_scale_mode: None,
            }]);
        }
    }
    let text_chars = args
        .get("text")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let font_size = args.get("fontSize").and_then(|v| v.as_f64());
    if text_chars.is_some() || font_size.is_some() {
        patch.text = Some(TextPatch {
            characters: text_chars,
            font_size,
            ..Default::default()
        });
    }
    EditorOp::UpdateNode {
        node_id: node_id.to_string(),
        patch,
    }
}
