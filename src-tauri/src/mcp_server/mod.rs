//! Embedded Model Context Protocol (MCP) stdio JSON-RPC 2.0 server (`--mcp-server --snapshot <file>`).
//!
//! Passed automatically into `devin acp` via `session/new.mcpServers` so the coding agent can query
//! FigForge's parsed `.fig` frames, Semantic Design IR, Code Connect mappings, W3C Design Tokens,
//! DS coverage audit, and Storybook component specs on demand without overflowing prompt context!

use crate::code_connect::CodeConnectRegistry;
use crate::design_systems::DesignSystemProfile;
use crate::figma::ir::build_design_ir;
use crate::figma::parser::{find_node, ParsedFigDocument};
use crate::figma::tokens::extract_design_tokens_with_profile;
use crate::storybook::StorybookCatalog;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpWorkspaceSnapshot {
    pub documents: Vec<ParsedFigDocument>,
    pub code_connect: CodeConnectRegistry,
    pub storybook: StorybookCatalog,
    #[serde(default)]
    pub active_design_system: Option<DesignSystemProfile>,
}

pub fn run_mcp_server_stdio(snapshot_path: &Path) -> ! {
    let snapshot: McpWorkspaceSnapshot = std::fs::read_to_string(snapshot_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(McpWorkspaceSnapshot {
            documents: vec![],
            code_connect: CodeConnectRegistry::default(),
            storybook: StorybookCatalog::default(),
            active_design_system: None,
        });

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
                                    "name": "figforge-design-context",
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
                            "result": {
                                "tools": [
                                    {
                                        "name": "list_frames",
                                        "description": "List all parsed .fig documents, pages, and top-level frames in the FigForge workspace.",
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
                                        "description": "Return all local Code Connect mappings (Figma component -> React Design System import & prop bindings).",
                                        "inputSchema": { "type": "object", "properties": {} }
                                    },
                                    {
                                        "name": "get_design_tokens",
                                        "description": "Return W3C DTCG tokens, CSS custom properties, and Tailwind v4 @theme extracted from loaded .fig files.",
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
                                        "description": "Return the active Design System profile (name, package scope, styling stack, accuracy prompt guidelines, and reference tokens).",
                                        "inputSchema": { "type": "object", "properties": {} }
                                    }
                                ]
                            }
                        }),
                    );
                }
            }
            "tools/call" => {
                if let Some(req_id) = id {
                    let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    let args = params.get("arguments").cloned().unwrap_or(json!({}));
                    let text_out = execute_mcp_tool(&snapshot, tool_name, &args);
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

fn execute_mcp_tool(snap: &McpWorkspaceSnapshot, tool_name: &str, args: &Value) -> String {
    match tool_name {
        "list_frames" => {
            let summary: Vec<Value> = snap
                .documents
                .iter()
                .map(|doc| {
                    let frames: Vec<Value> = doc
                        .pages
                        .iter()
                        .flat_map(|p| {
                            p.children.iter().map(move |f| {
                                json!({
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
            serde_json::to_string_pretty(&summary).unwrap_or_else(|_| "[]".into())
        }
        "get_frame_ir" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            let ref_tokens = snap
                .active_design_system
                .as_ref()
                .map(|ds| ds.reference_tokens.as_slice())
                .unwrap_or(&[]);
            if let Some(doc) = snap.documents.iter().find(|d| d.id == doc_id) {
                if let Some(node) = find_node(doc, node_id) {
                    let tokens = extract_design_tokens_with_profile(&snap.documents, ref_tokens);
                    let ir = build_design_ir(node, &snap.code_connect, &tokens.tokens);
                    return ir.llm_markdown;
                }
            }
            format!("Frame '{}' in document '{}' not found.", node_id, doc_id)
        }
        "get_code_connect" => {
            serde_json::to_string_pretty(&snap.code_connect).unwrap_or_else(|_| "{}".into())
        }
        "get_design_tokens" => {
            let ref_tokens = snap
                .active_design_system
                .as_ref()
                .map(|ds| ds.reference_tokens.as_slice())
                .unwrap_or(&[]);
            let bundle = extract_design_tokens_with_profile(&snap.documents, ref_tokens);
            serde_json::to_string_pretty(&bundle).unwrap_or_else(|_| "{}".into())
        }
        "audit_ds_coverage" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            let ref_tokens = snap
                .active_design_system
                .as_ref()
                .map(|ds| ds.reference_tokens.as_slice())
                .unwrap_or(&[]);
            if let Some(doc) = snap.documents.iter().find(|d| d.id == doc_id) {
                if let Some(node) = find_node(doc, node_id) {
                    let tokens = extract_design_tokens_with_profile(&snap.documents, ref_tokens);
                    let ir = build_design_ir(node, &snap.code_connect, &tokens.tokens);
                    return serde_json::to_string_pretty(&ir.audit).unwrap_or_else(|_| "{}".into());
                }
            }
            format!("Frame '{}' in document '{}' not found.", node_id, doc_id)
        }
        "list_storybook_components" => {
            serde_json::to_string_pretty(&snap.storybook).unwrap_or_else(|_| "{}".into())
        }
        "get_active_design_system" => {
            serde_json::to_string_pretty(&snap.active_design_system)
                .unwrap_or_else(|_| "null".into())
        }
        other => format!("Unknown tool '{}'", other),
    }
}

fn write_mcp(stdout: &mut io::Stdout, val: &Value) {
    if let Ok(s) = serde_json::to_string(val) {
        let _ = writeln!(stdout, "{}", s);
        let _ = stdout.flush();
    }
}
