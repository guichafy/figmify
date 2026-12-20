//! Embedded Model Context Protocol (MCP) stdio JSON-RPC 2.0 server & live loopback bridge.
//!
//! Passed automatically into `devin acp` via `session/new.mcpServers` so the coding/design agent can:
//! - READ: parsed `.fig` frames, Semantic Design IR, Code Connect mappings, W3C Design Tokens,
//!   DS coverage audit, Storybook specs, and the active 3-layer Design System profile.
//! - WRITE (M3 AI Co-Designer): create `.fig` documents, create frames/shapes/text, insert
//!   Design System components, update node geometry/styles, apply `taffy` Auto Layout, bind
//!   DS tokens, delete/undo AI batches, and save `.fig` files — pushing live updates straight
//!   to the running Tauri Canvas via `workspace:updated`!

use crate::code_connect::CodeConnectRegistry;
use crate::design_systems::DesignSystemProfile;
use crate::editor::components::{
    reconcile_instances_for_mutated_symbols, switch_instance_variant,
};
use crate::editor::modes::apply_variable_mode_to_node;
use crate::editor::ops::{parse_hex_color, CreateNodeSpec, EditorOp, NodePatch, TextPatch};
use crate::editor::{create_blank_document, execute_transaction, undo_document, TransactionRequest};
use crate::figma::exporter::render_node_to_svg_rust;
use crate::figma::ir::build_design_ir;
use crate::figma::parser::{
    find_node, resolve_cross_file_references, AutoLayout, DocumentRole, Paint, ParsedFigDocument,
    TextStyle,
};
use crate::figma::roundtrip::save_document_to_fig_file;
use crate::figma::tokens::extract_design_tokens_with_profile;
use crate::storybook::StorybookCatalog;
use crate::workspace::WorkspaceState;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::io::{self, BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader as TokioBufReader};
use tokio::net::TcpListener;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpWorkspaceSnapshot {
    pub documents: Vec<ParsedFigDocument>,
    pub code_connect: CodeConnectRegistry,
    pub storybook: StorybookCatalog,
    #[serde(default)]
    pub active_design_system: Option<DesignSystemProfile>,
}

#[derive(Debug, Clone)]
pub struct LiveBridgeEndpoint {
    pub addr: String,
    pub token: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct BridgeRequest {
    token: String,
    tool: String,
    args: Value,
}

#[derive(Debug, Serialize, Deserialize)]
struct BridgeResponse {
    ok: bool,
    text: String,
}

/// Start an authenticated loopback NDJSON bridge (`127.0.0.1:0`) inside the Tauri process so
/// spawned `--mcp-server` subprocesses read & write directly against live `WorkspaceState`.
pub async fn start_live_mcp_bridge<F>(
    workspace: Arc<Mutex<WorkspaceState>>,
    on_workspace_mutated: F,
) -> io::Result<LiveBridgeEndpoint>
where
    F: Fn(&WorkspaceState) + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?.to_string();
    let token = Uuid::new_v4().to_string();
    let expected_token = token.clone();
    let notify = Arc::new(on_workspace_mutated);

    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let ws_arc = workspace.clone();
            let tok = expected_token.clone();
            let notify_cb = notify.clone();
            tokio::spawn(async move {
                let (read_half, mut write_half) = stream.into_split();
                let mut reader = TokioBufReader::new(read_half);
                let mut line = String::new();
                while let Ok(n) = reader.read_line(&mut line).await {
                    if n == 0 {
                        break;
                    }
                    let resp = match serde_json::from_str::<BridgeRequest>(line.trim()) {
                        Ok(req) if req.token == tok => {
                            let mut ws = ws_arc.lock();
                            let (text, mutated) =
                                execute_mcp_tool_on_workspace(&mut ws, &req.tool, &req.args);
                            if mutated {
                                resolve_cross_file_references(&mut ws.documents);
                                let _ = ws.write_mcp_snapshot_file();
                                notify_cb(&ws);
                            }
                            BridgeResponse { ok: true, text }
                        }
                        Ok(_) => BridgeResponse {
                            ok: false,
                            text: "Unauthorized MCP bridge token".into(),
                        },
                        Err(e) => BridgeResponse {
                            ok: false,
                            text: format!("Invalid bridge payload: {}", e),
                        },
                    };
                    if let Ok(encoded) = serde_json::to_string(&resp) {
                        let _ = write_half.write_all(encoded.as_bytes()).await;
                        let _ = write_half.write_all(b"\n").await;
                        let _ = write_half.flush().await;
                    }
                    line.clear();
                }
            });
        }
    });

    Ok(LiveBridgeEndpoint { addr, token })
}

/// Headless stdio MCP JSON-RPC 2.0 server entrypoint (`--mcp-server`).
pub fn run_mcp_server_stdio(
    snapshot_path: &Path,
    bridge_addr: Option<String>,
    bridge_token: Option<String>,
) -> ! {
    let mut standalone_ws = load_workspace_from_snapshot(snapshot_path);

    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut line = String::new();

    loop {
        line.clear();
        let Ok(n) = stdin.lock().read_line(&mut line) else {
            break;
        };
        if n == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        let Some(method) = req.get("method").and_then(|v| v.as_str()) else {
            continue;
        };
        let id = req.get("id").cloned();
        let params = req.get("params").cloned().unwrap_or(Value::Null);

        match method {
            "initialize" => {
                if let Some(req_id) = id {
                    write_mcp(
                        &mut stdout,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": {
                                "protocolVersion": "2024-11-05",
                                "capabilities": { "tools": {} },
                                "serverInfo": {
                                    "name": "figforge-design-studio",
                                    "version": env!("CARGO_PKG_VERSION")
                                }
                            }
                        }),
                    );
                }
            }
            "notifications/initialized" => {}
            "tools/list" => {
                if let Some(req_id) = id {
                    write_mcp(
                        &mut stdout,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": { "tools": mcp_tool_schemas() }
                        }),
                    );
                }
            }
            "tools/call" => {
                if let Some(req_id) = id {
                    let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    let args = params.get("arguments").cloned().unwrap_or(json!({}));

                    let text_out = if let (Some(addr), Some(tok)) =
                        (bridge_addr.as_deref(), bridge_token.as_deref())
                    {
                        call_live_bridge(addr, tok, tool_name, &args).unwrap_or_else(|err| {
                            let (fallback, _) =
                                execute_mcp_tool_on_workspace(&mut standalone_ws, tool_name, &args);
                            format!("[Bridge fallback: {}]\n{}", err, fallback)
                        })
                    } else {
                        let (out, mutated) =
                            execute_mcp_tool_on_workspace(&mut standalone_ws, tool_name, &args);
                        if mutated {
                            resolve_cross_file_references(&mut standalone_ws.documents);
                            let _ = persist_standalone_snapshot(&standalone_ws, snapshot_path);
                        }
                        out
                    };

                    write_mcp(
                        &mut stdout,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": {
                                "content": [{ "type": "text", "text": text_out }]
                            }
                        }),
                    );
                }
            }
            _ => {
                if let Some(req_id) = id {
                    write_mcp(
                        &mut stdout,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "error": { "code": -32601, "message": format!("Unknown MCP method '{}'", method) }
                        }),
                    );
                }
            }
        }
    }

    std::process::exit(0);
}

fn call_live_bridge(addr: &str, token: &str, tool: &str, args: &Value) -> Result<String, String> {
    let mut stream = TcpStream::connect(addr).map_err(|e| e.to_string())?;
    let payload = serde_json::to_string(&BridgeRequest {
        token: token.to_string(),
        tool: tool.to_string(),
        args: args.clone(),
    })
    .map_err(|e| e.to_string())?;
    stream
        .write_all(format!("{}\n", payload).as_bytes())
        .map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;

    let mut reader = BufReader::new(stream);
    let mut resp_line = String::new();
    reader.read_line(&mut resp_line).map_err(|e| e.to_string())?;
    let resp: BridgeResponse = serde_json::from_str(resp_line.trim()).map_err(|e| e.to_string())?;
    if resp.ok {
        Ok(resp.text)
    } else {
        Err(resp.text)
    }
}

fn load_workspace_from_snapshot(snapshot_path: &Path) -> WorkspaceState {
    let mut ws = WorkspaceState::initialize_with_sample();
    if let Ok(raw) = std::fs::read_to_string(snapshot_path) {
        if let Ok(snap) = serde_json::from_str::<McpWorkspaceSnapshot>(&raw) {
            ws.documents = snap.documents;
            ws.storybook_mode = snap.storybook.mode;
            ws.storybook_url = snap.storybook.connected_url;
            ws.external_stories = snap.storybook.external_stories;
            ws.repo_scanned_components = snap.storybook.local_components;
            if let Some(ds) = snap.active_design_system {
                let ds_id = ds.id.clone();
                if let Some(existing) = ws.design_systems.profiles.iter_mut().find(|p| p.id == ds_id)
                {
                    *existing = ds;
                } else {
                    ws.design_systems.profiles.push(ds);
                }
                let _ = ws.design_systems.set_active(&ds_id);
            }
            ws.active_ds_mut().code_connect = snap.code_connect;
        }
    }
    ws
}

fn persist_standalone_snapshot(ws: &WorkspaceState, snapshot_path: &Path) -> io::Result<()> {
    let active = ws.active_ds().clone();
    let snap = McpWorkspaceSnapshot {
        documents: ws.documents.clone(),
        code_connect: active.code_connect.clone(),
        storybook: ws.merged_storybook_catalog(),
        active_design_system: Some(active),
    };
    let data = serde_json::to_string(&snap).map_err(io::Error::other)?;
    std::fs::write(snapshot_path, data)
}

pub fn mcp_tool_schemas() -> Value {
    json!([
        // --- READ TOOLS ---
        {
            "name": "list_frames",
            "description": "List all loaded .fig documents, pages, and top-level frames in the FigForge workspace.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_frame_ir",
            "description": "Return compact Semantic Design IR, Code Connect bindings, and LLM Markdown for a Figma frame.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "nodeId": { "type": "string" }
                },
                "required": ["docId", "nodeId"]
            }
        },
        {
            "name": "get_code_connect",
            "description": "Return all local Code Connect mappings (Figma component -> Design System import & prop bindings).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_design_tokens",
            "description": "Return W3C DTCG tokens, CSS custom properties, and Tailwind v4 @theme extracted from loaded .fig files and active DS.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "audit_ds_coverage",
            "description": "Audit Design System coverage and hardcoded token drift for a specific Figma frame.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "nodeId": { "type": "string" }
                },
                "required": ["docId", "nodeId"]
            }
        },
        {
            "name": "list_storybook_components",
            "description": "List available Design System components, TypeScript prop specs, and Storybook stories.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_active_design_system",
            "description": "Return the active 3-layer Design System profile (brand, spec, primitives, styling, guidelines, reference tokens).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        // --- WRITE TOOLS (M3 AI Co-Designer) ---
        {
            "name": "create_document",
            "description": "Create a new blank editable .fig document with a starter artboard (desktop | mobile | tablet | component).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "preset": { "type": "string", "enum": ["desktop", "mobile", "tablet", "component"] }
                },
                "required": ["name"]
            }
        },
        {
            "name": "create_frame",
            "description": "Create a FRAME container inside a document page or parent node, with optional Auto Layout and fill hex.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "parentId": { "type": "string" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "width": { "type": "number" },
                    "height": { "type": "number" },
                    "cornerRadius": { "type": "number" },
                    "fillHex": { "type": "string" },
                    "autoLayoutDirection": { "type": "string", "enum": ["HORIZONTAL", "VERTICAL"] },
                    "spacing": { "type": "number" },
                    "padding": { "type": "number" }
                },
                "required": ["docId", "parentId", "name"]
            }
        },
        {
            "name": "create_element",
            "description": "Create a RECTANGLE, ELLIPSE, LINE, or TEXT element inside a parent container in the live Canvas.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "parentId": { "type": "string" },
                    "nodeType": { "type": "string", "enum": ["RECTANGLE", "ELLIPSE", "LINE", "TEXT"] },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "width": { "type": "number" },
                    "height": { "type": "number" },
                    "cornerRadius": { "type": "number" },
                    "fillHex": { "type": "string" },
                    "text": { "type": "string" },
                    "fontSize": { "type": "number" },
                    "fontWeight": { "type": "number" }
                },
                "required": ["docId", "parentId", "nodeType"]
            }
        },
        {
            "name": "insert_ds_component",
            "description": "Insert an INSTANCE of a component from the active Design System (e.g., LaranjaButton, Button, Card, Input) directly into the Canvas.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "parentId": { "type": "string" },
                    "componentName": { "type": "string" },
                    "figmaName": { "type": "string" },
                    "labelText": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "width": { "type": "number" },
                    "height": { "type": "number" }
                },
                "required": ["docId", "parentId", "componentName"]
            }
        },
        {
            "name": "update_node",
            "description": "Update an existing node's name, position, size, cornerRadius, opacity, fillHex, or text content.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "nodeId": { "type": "string" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "width": { "type": "number" },
                    "height": { "type": "number" },
                    "cornerRadius": { "type": "number" },
                    "opacity": { "type": "number" },
                    "fillHex": { "type": "string" },
                    "text": { "type": "string" },
                    "fontSize": { "type": "number" }
                },
                "required": ["docId", "nodeId"]
            }
        },
        {
            "name": "apply_auto_layout",
            "description": "Enable, configure, or disable taffy Auto Layout on a container frame and immediately recompute child positions.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "nodeId": { "type": "string" },
                    "enabled": { "type": "boolean" },
                    "mode": { "type": "string", "enum": ["HORIZONTAL", "VERTICAL"] },
                    "spacing": { "type": "number" },
                    "padding": { "type": "number" },
                    "primaryAlign": { "type": "string", "enum": ["MIN", "CENTER", "MAX", "SPACE_BETWEEN"] },
                    "counterAlign": { "type": "string", "enum": ["MIN", "CENTER", "MAX"] }
                },
                "required": ["docId", "nodeId"]
            }
        },
        {
            "name": "bind_design_token",
            "description": "Bind a named color token from the active Design System onto a node's fill to eliminate hardcoded color drift.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "nodeId": { "type": "string" },
                    "tokenName": { "type": "string" },
                    "fallbackHex": { "type": "string" }
                },
                "required": ["docId", "nodeId", "tokenName"]
            }
        },
        {
            "name": "delete_nodes",
            "description": "Delete one or more nodes from a document.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "nodeIds": { "type": "array", "items": { "type": "string" } }
                },
                "required": ["docId", "nodeIds"]
            }
        },
        {
            "name": "undo_last_batch",
            "description": "Undo the most recent transaction batch on a document.",
            "inputSchema": {
                "type": "object",
                "properties": { "docId": { "type": "string" } },
                "required": ["docId"]
            }
        },
        {
            "name": "save_fig_document",
            "description": "Save a document to disk as a valid binary .fig archive (Round-Trip Kiwi preservation).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "path": { "type": "string" }
                },
                "required": ["docId", "path"]
            }
        },
        {
            "name": "render_frame_svg",
            "description": "Render any frame or node to clean standalone SVG markup so the agent can visually inspect vector layout and geometry.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "nodeId": { "type": "string" }
                },
                "required": ["docId", "nodeId"]
            }
        },
        {
            "name": "create_component_set",
            "description": "Promote a node into a multi-variant Figma Component Set (variant=Primary, variant=Secondary).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "nodeId": { "type": "string" },
                    "name": { "type": "string" }
                },
                "required": ["docId", "nodeId"]
            }
        },
        {
            "name": "switch_instance_variant",
            "description": "Swap an INSTANCE to another variant inside its Component Set while preserving user overrides (such as custom button text).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "nodeId": { "type": "string" },
                    "variantProps": { "type": "object" }
                },
                "required": ["docId", "nodeId", "variantProps"]
            }
        },
        {
            "name": "set_variable_mode",
            "description": "Switch a frame or page live between orthogonal Variable Modes (dark | light | high-contrast | custom .fig collection mode), automatically deriving brand colors from the Active Design System.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "nodeId": { "type": "string" },
                    "modeId": { "type": "string" }
                },
                "required": ["docId", "nodeId", "modeId"]
            }
        }
    ])
}

/// Execute any of the 17 Read/Write MCP tools directly against `WorkspaceState`.
/// Returns `(response_text, did_mutate_workspace)`.
pub fn execute_mcp_tool_on_workspace(
    ws: &mut WorkspaceState,
    tool_name: &str,
    args: &Value,
) -> (String, bool) {
    match tool_name {
        "list_frames" => {
            let summary: Vec<Value> = ws
                .documents
                .iter()
                .map(|doc| {
                    let frames: Vec<Value> = doc
                        .pages
                        .iter()
                        .flat_map(|p| {
                            p.children.iter().map(move |f| {
                                json!({
                                    "pageId": p.id,
                                    "page": p.name,
                                    "nodeId": f.id,
                                    "name": f.name,
                                    "type": f.node_type,
                                    "size": format!("{}x{}", f.width as i32, f.height as i32)
                                })
                            })
                        })
                        .collect();
                    json!({
                        "docId": doc.id,
                        "name": doc.name,
                        "role": doc.role,
                        "frames": frames
                    })
                })
                .collect();
            (
                serde_json::to_string_pretty(&summary).unwrap_or_else(|_| "[]".into()),
                false,
            )
        }
        "get_frame_ir" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            let active_ds = ws.active_ds().clone();
            if let Some(doc) = ws.documents.iter().find(|d| d.id == doc_id) {
                if let Some(node) = find_node(doc, node_id) {
                    let tokens = extract_design_tokens_with_profile(
                        &ws.documents,
                        &active_ds.reference_tokens,
                    );
                    let ir = build_design_ir(node, &active_ds.code_connect, &tokens.tokens);
                    return (ir.llm_markdown, false);
                }
            }
            (
                format!("Frame '{}' in document '{}' not found.", node_id, doc_id),
                false,
            )
        }
        "get_code_connect" => (
            serde_json::to_string_pretty(&ws.active_ds().code_connect)
                .unwrap_or_else(|_| "{}".into()),
            false,
        ),
        "get_design_tokens" => {
            let ref_tokens = ws.active_ds().reference_tokens.clone();
            let bundle = extract_design_tokens_with_profile(&ws.documents, &ref_tokens);
            (
                serde_json::to_string_pretty(&bundle).unwrap_or_else(|_| "{}".into()),
                false,
            )
        }
        "audit_ds_coverage" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            let active_ds = ws.active_ds().clone();
            if let Some(doc) = ws.documents.iter().find(|d| d.id == doc_id) {
                if let Some(node) = find_node(doc, node_id) {
                    let tokens = extract_design_tokens_with_profile(
                        &ws.documents,
                        &active_ds.reference_tokens,
                    );
                    let ir = build_design_ir(node, &active_ds.code_connect, &tokens.tokens);
                    return (
                        serde_json::to_string_pretty(&ir.audit).unwrap_or_else(|_| "{}".into()),
                        false,
                    );
                }
            }
            (
                format!("Frame '{}' in document '{}' not found.", node_id, doc_id),
                false,
            )
        }
        "list_storybook_components" => {
            let cat = ws.merged_storybook_catalog();
            (
                serde_json::to_string_pretty(&cat).unwrap_or_else(|_| "{}".into()),
                false,
            )
        }
        "get_active_design_system" => (
            serde_json::to_string_pretty(ws.active_ds()).unwrap_or_else(|_| "{}".into()),
            false,
        ),

        // --- WRITE TOOLS ---
        "create_document" => {
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("DevinScreen.fig")
                .to_string();
            let preset = args.get("preset").and_then(|v| v.as_str());
            let doc = create_blank_document(name, DocumentRole::Screen, preset);
            let doc_id = doc.id.clone();
            let page_id = doc.pages[0].id.clone();
            let root_frame_id = doc.pages[0].children[0].id.clone();
            let doc_name = doc.name.clone();
            ws.documents.push(doc);
            (
                json!({
                    "created": true,
                    "docId": doc_id,
                    "name": doc_name,
                    "pageId": page_id,
                    "rootFrameId": root_frame_id
                })
                .to_string(),
                true,
            )
        }

        "create_frame" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let parent_id = args.get("parentId").and_then(|v| v.as_str()).unwrap_or("");
            let name = args.get("name").and_then(|v| v.as_str()).unwrap_or("Frame");
            let x = args.get("x").and_then(|v| v.as_f64()).unwrap_or(24.0);
            let y = args.get("y").and_then(|v| v.as_f64()).unwrap_or(24.0);
            let width = args.get("width").and_then(|v| v.as_f64()).unwrap_or(360.0);
            let height = args.get("height").and_then(|v| v.as_f64()).unwrap_or(200.0);
            let corner_radius = args.get("cornerRadius").and_then(|v| v.as_f64()).unwrap_or(12.0);
            let fills = args.get("fillHex").and_then(|v| v.as_str()).and_then(parse_hex_color).map(|c| {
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
            });
            let auto_layout = args.get("autoLayoutDirection").and_then(|v| v.as_str()).map(|dir| {
                let pad = args.get("padding").and_then(|v| v.as_f64()).unwrap_or(16.0);
                AutoLayout {
                    mode: dir.to_string(),
                    spacing: args.get("spacing").and_then(|v| v.as_f64()).unwrap_or(12.0),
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

            run_ai_ops(
                ws,
                doc_id,
                format!("Devin: Criar Frame '{}'", name),
                vec![EditorOp::CreateNode {
                    parent_id: parent_id.to_string(),
                    index: None,
                    spec: CreateNodeSpec {
                        name: Some(name.to_string()),
                        node_type: "FRAME".into(),
                        x,
                        y,
                        width,
                        height,
                        corner_radius,
                        fills,
                        strokes: None,
                        stroke_weight: None,
                        effects: None,
                        auto_layout,
                        text: None,
                        clips_content: Some(true),
                        layout_positioning: None,
                        component_key: None,
                        instance_ref: None,
                        bound_variables: None,
                    },
                }],
            )
        }

        "create_element" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let parent_id = args.get("parentId").and_then(|v| v.as_str()).unwrap_or("");
            let node_type = args
                .get("nodeType")
                .and_then(|v| v.as_str())
                .unwrap_or("RECTANGLE")
                .to_uppercase();
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let x = args.get("x").and_then(|v| v.as_f64()).unwrap_or(24.0);
            let y = args.get("y").and_then(|v| v.as_f64()).unwrap_or(24.0);
            let width = args.get("width").and_then(|v| v.as_f64()).unwrap_or(200.0);
            let height = args
                .get("height")
                .and_then(|v| v.as_f64())
                .unwrap_or(if node_type == "TEXT" { 28.0 } else { 80.0 });
            let corner_radius = args.get("cornerRadius").and_then(|v| v.as_f64()).unwrap_or(8.0);
            let fills = args.get("fillHex").and_then(|v| v.as_str()).and_then(parse_hex_color).map(|c| {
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
            });
            let text = if node_type == "TEXT" {
                let font_size = args.get("fontSize").and_then(|v| v.as_f64()).unwrap_or(16.0);
                let font_weight = args.get("fontWeight").and_then(|v| v.as_u64()).unwrap_or(500) as u32;
                Some(TextStyle {
                    characters: args
                        .get("text")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Texto")
                        .to_string(),
                    font_family: "Inter".into(),
                    font_style: if font_weight >= 600 { "SemiBold".into() } else { "Regular".into() },
                    font_weight,
                    font_size,
                    line_height: Some((font_size * 1.4).ceil()),
                    letter_spacing: Some(0.0),
                    text_align: "LEFT".into(),
                    styled_segments: vec![],
                })
            } else {
                None
            };

            run_ai_ops(
                ws,
                doc_id,
                format!("Devin: Criar {}", node_type),
                vec![EditorOp::CreateNode {
                    parent_id: parent_id.to_string(),
                    index: None,
                    spec: CreateNodeSpec {
                        name,
                        node_type,
                        x,
                        y,
                        width,
                        height,
                        corner_radius,
                        fills,
                        strokes: None,
                        stroke_weight: None,
                        effects: None,
                        auto_layout: None,
                        text,
                        clips_content: None,
                        layout_positioning: None,
                        component_key: None,
                        instance_ref: None,
                        bound_variables: None,
                    },
                }],
            )
        }

        "insert_ds_component" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let parent_id = args.get("parentId").and_then(|v| v.as_str()).unwrap_or("");
            let component_name = args
                .get("componentName")
                .and_then(|v| v.as_str())
                .unwrap_or("Button");
            let active_ds = ws.active_ds().clone();
            let matched_cc = active_ds
                .code_connect
                .entries
                .iter()
                .find(|e| e.component_name.eq_ignore_ascii_case(component_name));
            let figma_name = args
                .get("figmaName")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| matched_cc.map(|e| e.figma_name_pattern.trim_end_matches('*').to_string()))
                .unwrap_or_else(|| component_name.to_string());
            let component_key = matched_cc.and_then(|e| e.figma_component_key.clone());
            let primary_token = active_ds
                .reference_tokens
                .iter()
                .find(|t| t.token_type == "color")
                .map(|t| t.name.clone());

            run_ai_ops(
                ws,
                doc_id,
                format!("Devin: Inserir <{} /> ({})", component_name, active_ds.name),
                vec![EditorOp::InsertDsComponent {
                    parent_id: parent_id.to_string(),
                    component_name: component_name.to_string(),
                    figma_name,
                    component_key,
                    x: args.get("x").and_then(|v| v.as_f64()).unwrap_or(24.0),
                    y: args.get("y").and_then(|v| v.as_f64()).unwrap_or(24.0),
                    width: args.get("width").and_then(|v| v.as_f64()),
                    height: args.get("height").and_then(|v| v.as_f64()),
                    primary_hex: Some(active_ds.brand_color),
                    label_text: args.get("labelText").and_then(|v| v.as_str()).map(|s| s.to_string()),
                    token_name: primary_token,
                }],
            )
        }

        "update_node" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            let mut patch = NodePatch::default();
            patch.name = args.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
            patch.x = args.get("x").and_then(|v| v.as_f64());
            patch.y = args.get("y").and_then(|v| v.as_f64());
            patch.width = args.get("width").and_then(|v| v.as_f64());
            patch.height = args.get("height").and_then(|v| v.as_f64());
            patch.corner_radius = args.get("cornerRadius").and_then(|v| v.as_f64());
            patch.opacity = args.get("opacity").and_then(|v| v.as_f64());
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
            let text_chars = args.get("text").and_then(|v| v.as_str()).map(|s| s.to_string());
            let font_size = args.get("fontSize").and_then(|v| v.as_f64());
            if text_chars.is_some() || font_size.is_some() {
                patch.text = Some(TextPatch {
                    characters: text_chars,
                    font_size,
                    ..Default::default()
                });
            }
            run_ai_ops(
                ws,
                doc_id,
                format!("Devin: Atualizar nó {}", node_id),
                vec![EditorOp::UpdateNode {
                    node_id: node_id.to_string(),
                    patch,
                }],
            )
        }

        "apply_auto_layout" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            let enabled = args.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true);
            let op = if !enabled {
                EditorOp::ToggleAutoLayout {
                    node_id: node_id.to_string(),
                    enabled: false,
                    direction: None,
                }
            } else {
                let pad = args.get("padding").and_then(|v| v.as_f64()).unwrap_or(16.0);
                EditorOp::UpdateNode {
                    node_id: node_id.to_string(),
                    patch: NodePatch {
                        auto_layout: Some(AutoLayout {
                            mode: args
                                .get("mode")
                                .and_then(|v| v.as_str())
                                .unwrap_or("VERTICAL")
                                .to_string(),
                            spacing: args.get("spacing").and_then(|v| v.as_f64()).unwrap_or(12.0),
                            padding_top: pad,
                            padding_right: pad,
                            padding_bottom: pad,
                            padding_left: pad,
                            primary_align: args
                                .get("primaryAlign")
                                .and_then(|v| v.as_str())
                                .unwrap_or("MIN")
                                .to_string(),
                            counter_align: args
                                .get("counterAlign")
                                .and_then(|v| v.as_str())
                                .unwrap_or("MIN")
                                .to_string(),
                            primary_sizing: "AUTO".into(),
                            counter_sizing: "FIXED".into(),
                            wrap: false,
                        }),
                        ..Default::default()
                    },
                }
            };
            run_ai_ops(ws, doc_id, format!("Devin: Auto Layout em {}", node_id), vec![op])
        }

        "bind_design_token" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            let token_name = args.get("tokenName").and_then(|v| v.as_str()).unwrap_or("");
            let ref_tokens = ws.active_ds().reference_tokens.clone();
            let all_tokens = extract_design_tokens_with_profile(&ws.documents, &ref_tokens).tokens;
            let matched = all_tokens
                .iter()
                .find(|t| t.name.eq_ignore_ascii_case(token_name) || t.css_var == token_name);
            let hex = matched
                .map(|t| t.value.as_str())
                .or_else(|| args.get("fallbackHex").and_then(|v| v.as_str()));
            let color = hex.and_then(parse_hex_color);
            run_ai_ops(
                ws,
                doc_id,
                format!("Devin: Vincular token '{}'", token_name),
                vec![EditorOp::BindFillToken {
                    node_id: node_id.to_string(),
                    token_name: Some(
                        matched
                            .map(|t| t.name.clone())
                            .unwrap_or_else(|| token_name.to_string()),
                    ),
                    color,
                }],
            )
        }

        "delete_nodes" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_ids: Vec<String> = args
                .get("nodeIds")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            run_ai_ops(
                ws,
                doc_id,
                "Devin: Excluir camadas".into(),
                vec![EditorOp::DeleteNodes { node_ids }],
            )
        }

        "undo_last_batch" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let Some(idx) = ws.documents.iter().position(|d| d.id == doc_id) else {
                return (format!("Document '{}' not found.", doc_id), false);
            };
            let WorkspaceState {
                documents, history, ..
            } = ws;
            match undo_document(&mut documents[idx], history) {
                Ok(status) => (
                    json!({ "undone": true, "history": status }).to_string(),
                    true,
                ),
                Err(e) => (format!("Undo failed: {}", e), false),
            }
        }

        "save_fig_document" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let Some(idx) = ws.documents.iter().position(|d| d.id == doc_id) else {
                return (format!("Document '{}' not found.", doc_id), false);
            };
            if path.trim().is_empty() {
                return ("Destination path is required.".into(), false);
            }
            let archive = ws.raw_archives.get(doc_id).cloned();
            let (mutated, deleted) = ws
                .history
                .by_doc
                .get(doc_id)
                .map(|st| (st.mutated_node_ids.clone(), st.deleted_node_ids.clone()))
                .unwrap_or_else(|| (HashSet::new(), HashSet::new()));
            match save_document_to_fig_file(
                &ws.documents[idx],
                &PathBuf::from(path),
                archive.as_ref(),
                &mutated,
                &deleted,
            ) {
                Ok(res) => {
                    ws.documents[idx].file_path = Some(res.path.clone());
                    ws.history.get_or_create(doc_id).mark_saved();
                    (serde_json::to_string_pretty(&res).unwrap_or_else(|_| "{}".into()), true)
                }
                Err(e) => (format!("Failed to save .fig: {}", e), false),
            }
        }

        "render_frame_svg" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            if let Some(doc) = ws.documents.iter().find(|d| d.id == doc_id) {
                if let Some(node) = find_node(doc, node_id) {
                    return (render_node_to_svg_rust(node), false);
                }
            }
            (format!("Node '{}' in document '{}' not found.", node_id, doc_id), false)
        }

        "create_component_set" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            let name = args.get("name").and_then(|v| v.as_str()).map(|s| s.to_string());
            run_ai_ops(
                ws,
                doc_id,
                "Devin: Criar Component Set".into(),
                vec![EditorOp::CreateComponentSet {
                    node_id: node_id.to_string(),
                    name,
                }],
            )
        }

        "switch_instance_variant" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            let props: std::collections::HashMap<String, String> = args
                .get("variantProps")
                .and_then(|v| v.as_object())
                .map(|m| {
                    m.iter()
                        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                        .collect()
                })
                .unwrap_or_default();
            let Some(doc_idx) = ws.documents.iter().position(|d| d.id == doc_id) else {
                return (format!("Document '{}' not found.", doc_id), false);
            };
            let before = ws.documents[doc_idx].pages.clone();
            match switch_instance_variant(&mut ws.documents, doc_idx, node_id, &props) {
                Ok(()) => {
                    crate::editor::layout::recompute_document_layouts(&mut ws.documents[doc_idx]);
                    let after = ws.documents[doc_idx].pages.clone();
                    ws.history.get_or_create(doc_id).record(
                        "Devin: Trocar variante".into(),
                        "ai_mcp".into(),
                        None,
                        before,
                        after,
                        &[node_id.to_string()],
                        &[],
                    );
                    (json!({ "switched": true, "nodeId": node_id, "variantProps": props }).to_string(), true)
                }
                Err(e) => (format!("Variant switch failed: {}", e), false),
            }
        }

        "set_variable_mode" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            let mode_id = args.get("modeId").and_then(|v| v.as_str()).unwrap_or("dark");
            let Some(doc_idx) = ws.documents.iter().position(|d| d.id == doc_id) else {
                return (format!("Document '{}' not found.", doc_id), false);
            };
            let before = ws.documents[doc_idx].pages.clone();
            let docs_ro = ws.documents.clone();
            let active_ds = ws.active_ds().clone();
            match apply_variable_mode_to_node(
                &docs_ro,
                &mut ws.documents[doc_idx],
                node_id,
                mode_id,
                Some(&active_ds),
            ) {
                Ok(mutated) => {
                    let after = ws.documents[doc_idx].pages.clone();
                    ws.history.get_or_create(doc_id).record(
                        format!("Devin: Modo {}", mode_id),
                        "ai_mcp".into(),
                        None,
                        before,
                        after,
                        &mutated,
                        &[],
                    );
                    (json!({ "modeApplied": mode_id, "updatedNodes": mutated.len() }).to_string(), true)
                }
                Err(e) => (format!("Mode switch failed: {}", e), false),
            }
        }

        other => (format!("Unknown MCP tool '{}'", other), false),
    }
}

fn run_ai_ops(
    ws: &mut WorkspaceState,
    doc_id: &str,
    label: String,
    ops: Vec<EditorOp>,
) -> (String, bool) {
    let Some(idx) = ws.documents.iter().position(|d| d.id == doc_id) else {
        return (format!("Document '{}' not found.", doc_id), false);
    };
    let req = TransactionRequest {
        doc_id: doc_id.to_string(),
        label,
        source: "ai_mcp".into(),
        coalesce_key: None,
        ops,
    };
    let WorkspaceState {
        documents, history, ..
    } = ws;
    match execute_transaction(&mut documents[idx], history, &req) {
        Ok(res) => {
            reconcile_instances_for_mutated_symbols(
                &mut ws.documents,
                &res.outcome.mutated_node_ids,
            );
            (
                serde_json::to_string_pretty(&res).unwrap_or_else(|_| "{}".into()),
                true,
            )
        }
        Err(e) => (format!("Editor op failed: {}", e), false),
    }
}

fn write_mcp(stdout: &mut io::Stdout, val: &Value) {
    if let Ok(line) = serde_json::to_string(val) {
        let _ = writeln!(stdout, "{}", line);
        let _ = stdout.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mcp_write_tools_create_layout_and_undo() {
        let mut ws = WorkspaceState::initialize_with_sample();
        // Activate Banco Laranja DS
        ws.design_systems.set_active("banco-laranja").unwrap();

        // 1. Create a new mobile document via MCP
        let (doc_res_str, mutated) = execute_mcp_tool_on_workspace(
            &mut ws,
            "create_document",
            &json!({ "name": "PixFlow.fig", "preset": "mobile" }),
        );
        assert!(mutated);
        let doc_res: Value = serde_json::from_str(&doc_res_str).unwrap();
        let doc_id = doc_res["docId"].as_str().unwrap().to_string();
        let root_frame_id = doc_res["rootFrameId"].as_str().unwrap().to_string();

        // 2. Apply Auto Layout on root frame
        let (_, m_al) = execute_mcp_tool_on_workspace(
            &mut ws,
            "apply_auto_layout",
            &json!({
                "docId": doc_id,
                "nodeId": root_frame_id,
                "mode": "VERTICAL",
                "spacing": 16,
                "padding": 20
            }),
        );
        assert!(m_al);

        // 3. Insert a Banco Laranja DS component directly into Canvas via MCP
        let (btn_res_str, m_btn) = execute_mcp_tool_on_workspace(
            &mut ws,
            "insert_ds_component",
            &json!({
                "docId": doc_id,
                "parentId": root_frame_id,
                "componentName": "LaranjaButton",
                "labelText": "Transferir via Pix"
            }),
        );
        assert!(m_btn);
        let btn_res: Value = serde_json::from_str(&btn_res_str).unwrap();
        let created_id = btn_res["outcome"]["createdNodeIds"][0]
            .as_str()
            .unwrap()
            .to_string();
        assert!(btn_res["history"]["canUndo"].as_bool().unwrap());

        let doc = ws.documents.iter().find(|d| d.id == doc_id).unwrap();
        let btn = find_node(doc, &created_id).unwrap();
        assert_eq!(btn.node_type, "INSTANCE");
        assert!((btn.x - 20.0).abs() < 0.1);
        assert!((btn.y - 20.0).abs() < 0.1);

        // 4. Undo last AI batch
        let (_, m_undo) = execute_mcp_tool_on_workspace(
            &mut ws,
            "undo_last_batch",
            &json!({ "docId": doc_id }),
        );
        assert!(m_undo);
        let doc_after = ws.documents.iter().find(|d| d.id == doc_id).unwrap();
        assert!(find_node(doc_after, &created_id).is_none());
    }
}
