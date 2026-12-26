//! Convert a bounded, isolated DOM measurement into one local editor transaction.
use super::*;
use crate::{
    editor::{
        create_blank_document,
        library::execute_in_workspace,
        ops::{
            build_node_from_spec, next_local_counter_pub, parse_hex_color, CreateNodeSpec,
            EditorOp, VariableUpdate,
        },
        TransactionRequest,
    },
    figma::{
        parser::{DocumentRole, FigNode, Paint},
        vectors::VectorPathData,
    },
    workspace::{sync::WorkspaceUpdate, WorkspaceState},
};
use std::collections::HashMap;

#[derive(Deserialize)]
pub(super) struct Capture {
    root: Layer,
    updates: Vec<VariableUpdate>,
    dark: bool,
    truncated: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Layer {
    #[serde(flatten)]
    spec: CreateNodeSpec,
    fill: Option<String>,
    stroke: Option<String>,
    radius: Option<f64>,
    clip: Option<bool>,
    absolute: Option<bool>,
    opacity: Option<f64>,
    path: Option<VectorPathData>,
    #[serde(default)]
    children: Vec<Layer>,
}

impl Layer {
    fn materialize(
        mut self,
        doc_id: &str,
        next: &mut u64,
        tokens: &HashMap<String, String>,
    ) -> FigNode {
        let paint = |hex: Option<String>| -> Vec<Paint> {
            let Some(hex) = hex else { return vec![] };
            let Some(color) = parse_hex_color(&hex).filter(|color| color.a > 0.) else {
                return vec![];
            };
            vec![Paint {
                paint_type: "SOLID".into(),
                visible: true,
                opacity: 1.,
                color: Some(color),
                image_hash: None,
                bound_variable: tokens.get(&hex).cloned(),
                gradient_stops: vec![],
                gradient_transform: None,
                image_scale_mode: None,
            }]
        };
        self.spec.fills = Some(paint(self.fill));
        self.spec.strokes =
            Some(paint(self.stroke.filter(|_| {
                self.spec.stroke_weight.unwrap_or_default() > 0.
            })));
        self.spec.corner_radius = self.radius.unwrap_or_default();
        self.spec.clips_content = self.clip;
        self.spec.layout_positioning = self.absolute.filter(|a| *a).map(|_| "ABSOLUTE".into());
        let mut node = build_node_from_spec(format!("1:{}", *next), doc_id.into(), &self.spec);
        *next += 1;
        node.opacity = self.opacity.unwrap_or(1.);
        node.vector_paths.extend(self.path);
        node.children = self
            .children
            .into_iter()
            .map(|c| c.materialize(doc_id, next, tokens))
            .collect();
        node
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    workspace: WorkspaceUpdate,
    doc_id: String,
    frame_id: String,
    truncated: bool,
}

impl Capture {
    pub(super) fn import(self, ws: &mut WorkspaceState) -> AppResult<Imported> {
        // A separate unsaved document keeps CSS collections from overwriting
        // hand-authored tokens or propagating into open design libraries.
        let mut doc = create_blank_document("Captura local.fig".into(), DocumentRole::Screen, None);
        let doc_id = doc.id.clone();
        let page_id = doc.pages[0].id.clone();
        let frame_id = doc.pages[0].children[0].id.clone();
        let mode = if self.dark { "dark" } else { "light" };
        let mut tokens = HashMap::new();
        let mut ambiguous = std::collections::HashSet::new();
        for update in &self.updates {
            if let Some(hex) = update.mode_values.get(mode).and_then(Value::as_str) {
                if tokens
                    .insert(hex.to_owned(), update.variable_name.clone())
                    .is_some()
                {
                    ambiguous.insert(hex.to_owned());
                }
            }
        }
        tokens.retain(|hex, _| !ambiguous.contains(hex));
        let mut frame = self
            .root
            .materialize(&doc_id, &mut next_local_counter_pub(&doc), &tokens);
        let mut ops = vec![];
        if !self.updates.is_empty() {
            frame.active_modes.insert("CSS local".into(), mode.into());
            ops.push(EditorOp::UpdateDocumentVariables {
                updates: self.updates,
                create_missing: true,
            });
        }
        ops.push(EditorOp::ImportFrame {
            page_id,
            frame: Box::new(frame),
            replace_id: Some(frame_id.clone()),
        });
        execute_in_workspace(
            std::slice::from_mut(&mut doc),
            &mut ws.history,
            &TransactionRequest {
                doc_id: doc_id.clone(),
                label: "Capturar tela para o Canvas".into(),
                source: "user".into(),
                coalesce_key: None,
                ops,
            },
        )?;
        ws.documents.push(doc);
        Ok(Imported {
            workspace: ws.to_update(),
            doc_id,
            frame_id,
            truncated: self.truncated,
        })
    }
}

impl Browser {
    pub(super) async fn measure_dom(&mut self) -> AppResult<Capture> {
        timeout(Duration::from_secs(8),async {
            let context = self.wait_for_paint(false).await?;
            let mut result = self.call("Runtime.evaluate",json!({
                "contextId":context, "expression":include_str!("capture.js"), "returnByValue":true, "silent":true
            })).await?;
            serde_json::from_value(result["result"]["value"].take()).map_err(|_|invalid("Não foi possível converter o conteúdo desta página."))
        }).await.map_err(|_|invalid("O Chrome demorou para medir a página local."))?
    }
}
