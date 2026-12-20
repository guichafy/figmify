//! Build every layer as an editor operation before touching the document.
//! This keeps the same geometry and DS conventions for standalone and batch creation.
use crate::design_systems::DesignSystemProfile;
use crate::editor::ops::{allocate_next_guid, parse_hex_color, CreateNodeSpec, EditorOp};
use crate::figma::parser::{find_node, AutoLayout, Paint, TextStyle};
use crate::workspace::WorkspaceState;
use serde::Deserialize;
use serde_json::{json, Value};

const MAX_ELEMENTS: usize = 128;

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
                        "properties":{
                            "nodeType":{"type":"string","enum":["RECTANGLE","ELLIPSE","LINE","TEXT"]},
                            "name":{"type":"string"}, "componentName":{"type":"string"},
                            "figmaName":{"type":"string"}, "labelText":{"type":"string"},
                            "x":{"type":"number"},"y":{"type":"number"},
                            "width":{"type":"number"},"height":{"type":"number"},
                            "fillHex":{"type":"string"},"cornerRadius":{"type":"number"},
                            "text":{"type":"string"},"fontSize":{"type":"number"},"fontWeight":{"type":"integer"}
                        },
                        "oneOf":[{"required":["nodeType"]},{"required":["componentName"]}]
                    }
                }
            },
            "required":["docId","parentId","name","width","height","elements"]
        }
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Layer {
    name: Option<String>,
    node_type: Option<String>,
    component_name: Option<String>,
    figma_name: Option<String>,
    label_text: Option<String>,
    x: Option<f64>,
    y: Option<f64>,
    width: Option<f64>,
    height: Option<f64>,
    corner_radius: Option<f64>,
    fill_hex: Option<String>,
    text: Option<String>,
    font_size: Option<f64>,
    font_weight: Option<u32>,
    auto_layout_direction: Option<String>,
    spacing: Option<f64>,
    padding: Option<f64>,
}

impl Layer {
    fn parse(args: &Value) -> Result<Self, String> {
        let layer: Self = serde_json::from_value(args.clone()).map_err(|e| e.to_string())?;
        if layer.width.is_some_and(|n| n < 1.)
            || layer.height.is_some_and(|n| n < 1.)
            || layer.corner_radius.is_some_and(|n| n < 0.)
            || layer.font_size.is_some_and(|n| n <= 0.)
        {
            return Err("Invalid dimensions, radius or font size".into());
        }
        Ok(layer)
    }

    fn component(self, parent: &str, ds: &DesignSystemProfile) -> Result<EditorOp, String> {
        let name = self
            .component_name
            .filter(|s| !s.trim().is_empty())
            .ok_or("componentName is required")?;
        let entry = self
            .figma_name
            .as_deref()
            .and_then(|figma| ds.code_connect.find_match(None, figma))
            .filter(|e| e.component_name.eq_ignore_ascii_case(&name))
            .or_else(|| {
                ds.code_connect
                    .entries
                    .iter()
                    .find(|e| e.component_name.eq_ignore_ascii_case(&name))
            });
        let figma_name = self
            .figma_name
            .or_else(|| entry.map(|e| e.figma_name_pattern.trim_end_matches('*').to_string()))
            .unwrap_or_else(|| name.clone());
        let primary = ds
            .reference_tokens
            .iter()
            .find(|t| t.token_type == "color" && t.value.eq_ignore_ascii_case(&ds.brand_color));
        Ok(EditorOp::InsertDsComponent {
            parent_id: parent.to_owned(),
            component_name: name,
            figma_name,
            component_key: entry.and_then(|e| e.figma_component_key.clone()),
            x: self.x.unwrap_or(24.),
            y: self.y.unwrap_or(24.),
            width: self.width,
            height: self.height,
            primary_hex: Some(ds.brand_color.clone()),
            label_text: self.label_text,
            token_name: primary.map(|t| t.name.clone()),
        })
    }

    fn shape(self, parent: &str, frame: bool) -> Result<EditorOp, String> {
        let node_type = if frame {
            "FRAME".to_owned()
        } else {
            let kind = self
                .node_type
                .ok_or("nodeType is required")?
                .to_ascii_uppercase();
            if !matches!(kind.as_str(), "RECTANGLE" | "ELLIPSE" | "LINE" | "TEXT") {
                return Err(format!("Unsupported nodeType '{kind}'"));
            }
            kind
        };
        let text = (node_type == "TEXT").then(|| {
            let font_size = self.font_size.unwrap_or(16.);
            let font_weight = self.font_weight.unwrap_or(500);
            TextStyle {
                characters: self.text.unwrap_or_else(|| "Texto".into()),
                font_family: "Inter".into(),
                font_style: if font_weight >= 600 {
                    "SemiBold"
                } else {
                    "Regular"
                }
                .into(),
                font_weight,
                font_size,
                line_height: Some((font_size * 1.4).ceil()),
                letter_spacing: Some(0.),
                text_align: "LEFT".into(),
                styled_segments: vec![],
            }
        });
        let fills = if let Some(hex) = self.fill_hex {
            let color = hex
                .is_ascii()
                .then(|| parse_hex_color(&hex))
                .flatten()
                .ok_or("Invalid fillHex")?;
            Some(vec![Paint {
                paint_type: "SOLID".into(),
                visible: true,
                opacity: 1.,
                color: Some(color),
                image_hash: None,
                bound_variable: None,
                gradient_stops: vec![],
                gradient_transform: None,
                image_scale_mode: None,
            }])
        } else {
            None
        };
        let auto_layout = self.auto_layout_direction.filter(|_| frame).map(|mode| {
            let pad = self.padding.unwrap_or(16.);
            AutoLayout {
                mode,
                spacing: self.spacing.unwrap_or(12.),
                padding_top: pad,
                padding_right: pad,
                padding_bottom: pad,
                padding_left: pad,
                primary_align: "MIN".into(),
                counter_align: "MIN".into(),
                primary_sizing: "AUTO".into(),
                counter_sizing: "FIXED".into(),
                wrap: false,
            }
        });
        Ok(EditorOp::CreateNode {
            parent_id: parent.to_owned(),
            index: None,
            spec: CreateNodeSpec {
                name: self.name,
                node_type,
                x: self.x.unwrap_or(24.),
                y: self.y.unwrap_or(24.),
                width: self.width.unwrap_or(if frame { 360. } else { 200. }),
                height: self.height.unwrap_or(if frame {
                    200.
                } else if text.is_some() {
                    28.
                } else {
                    80.
                }),
                corner_radius: self.corner_radius.unwrap_or(if frame { 12. } else { 8. }),
                fills,
                strokes: None,
                stroke_weight: None,
                effects: None,
                auto_layout,
                text,
                clips_content: frame.then_some(true),
                layout_positioning: None,
                component_key: None,
                instance_ref: None,
                bound_variables: None,
            },
        })
    }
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
    let mut layer = Layer::parse(args)?;
    let mut frame_id = None;
    let mut ops = Vec::new();
    let label = match tool {
        "compose_frame" => {
            let name = layer
                .name
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .ok_or("name is required")?;
            let label = format!("Devin: Criar tela '{name}'");
            if layer.width.is_none() || layer.height.is_none() {
                return Err("width and height are required".into());
            }
            let elements = args["elements"].as_array().ok_or("elements is required")?;
            if !(1..=MAX_ELEMENTS).contains(&elements.len()) {
                return Err(format!("Expected 1 to {MAX_ELEMENTS} elements"));
            }
            let right = parent
                .children
                .iter()
                .map(|n| n.x + n.width)
                .reduce(f64::max);
            layer.x.get_or_insert(right.map_or(0., |value| value + 64.));
            layer.y.get_or_insert(0.);
            layer.corner_radius.get_or_insert(0.);
            // The workspace is locked, so CreateNode will reserve this exact ID first.
            let id = allocate_next_guid(doc);
            ops.push(layer.shape(parent_id, true)?);
            for (index, elem) in elements.iter().enumerate() {
                let child = Layer::parse(elem)?;
                let op = match (child.component_name.is_some(), child.node_type.is_some()) {
                    (true, false) => child.component(&id, ws.active_ds()),
                    (false, true) => child.shape(&id, false),
                    _ => Err("Provide either nodeType or componentName".into()),
                }
                .map_err(|e| format!("elements[{index}]: {e}"))?;
                ops.push(op);
            }
            frame_id = Some(id);
            label
        }
        "create_frame" => {
            let name = layer.name.as_deref().unwrap_or("Frame");
            let label = format!("Devin: Criar Frame '{name}'");
            ops.push(layer.shape(parent_id, true)?);
            label
        }
        "create_element" => {
            let label = format!("Devin: Criar {}", layer.node_type.as_deref().unwrap_or(""));
            ops.push(layer.shape(parent_id, false)?);
            label
        }
        "insert_ds_component" => {
            let label = format!("Devin: Inserir componente ({})", ws.active_ds().name);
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
