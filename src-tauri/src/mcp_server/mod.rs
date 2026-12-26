//! Embedded Model Context Protocol (MCP) stdio JSON-RPC 2.0 server & live loopback bridge.
//!
//! Passed automatically into `devin acp` via `session/new.mcpServers` so the coding/design agent can:
//! - READ: parsed `.fig` frames, Semantic Design IR, Code Connect mappings, W3C Design Tokens,
//!   DS coverage audit, component specs, and the active 3-layer Design System profile.
//! - COMPARE: Code can measure the shared Chrome page against its attached selection.
//! - WRITE: Design turns can compose frames and edit layers on the live canvas.
//!   Only standalone sessions can persist files via the server. Desktop users save via the UI.

mod code_context;
pub(crate) mod activity;
mod batch;
pub mod external;
mod compose;
mod conversion;
mod context;
#[cfg(test)]
mod tests;

use crate::code_connect::CodeConnectRegistry;
use crate::design_systems::shadcn_theme::{apply_theme_to_workspace_as, ShadcnThemeInput};
use crate::design_systems::DesignSystemProfile;
use crate::editor::components::{
    list_component_sets as editor_list_component_sets, set_instance_property,
    switch_instance_variant,
};
use crate::editor::library::{execute_in_workspace, undo_in_workspace};
use crate::editor::modes::{apply_collection_mode_to_node, apply_variable_mode_to_node};
use crate::editor::ops::{parse_hex_color, EditorOp, NodePatch, TextPatch};
use crate::editor::{
    create_blank_document, TransactionRequest,
    TransactionResponse,
};
use crate::figma::exporter::render_node_to_svg_rust;
use crate::figma::ir::build_design_ir_with_spec;
use crate::figma::parser::{
    find_node, resolve_cross_file_references, AutoLayout, DocumentRole, Paint, ParsedFigDocument,
};
use crate::figma::roundtrip::{serialize_document_to_fig_bytes, SaveFigResult};
use crate::figma::tokens::extract_design_tokens_with_config;
use crate::storybook::ComponentCatalog;
use crate::workspace::WorkspaceState;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::future::Future;
use std::io::{self, BufRead, BufReader, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use tempfile::NamedTempFile;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader as TokioBufReader};
use tokio::net::TcpListener;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpWorkspaceSnapshot {
    pub documents: Vec<ParsedFigDocument>,
    pub code_connect: CodeConnectRegistry,
    pub component_catalog: ComponentCatalog,
    #[serde(default)]
    pub active_design_system: Option<DesignSystemProfile>,
    #[serde(default)]
    pub detected_shadcn: Option<crate::design_systems::registry::DetectedShadcnConfig>,
    #[serde(default)]
    pub target_repo_path: Option<PathBuf>,
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub missing_fonts: std::collections::BTreeSet<String>,
}

#[derive(Debug, Clone)]
pub struct LiveBridgeEndpoint {
    pub addr: String,
    pub token: String,
    _listener: Arc<BridgeListener>,
}

// A temporary template session owns its listener and the isolated workspace.
#[derive(Debug)]
struct BridgeListener(tokio::task::JoinHandle<()>);

impl Drop for BridgeListener {
    fn drop(&mut self) {
        self.0.abort();
    }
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

const COMPARE_PREVIEW: &str = "compare_preview_to_figma";
pub type CompareCallback =
    Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Result<String, String>> + Send>> + Send + Sync>;

/// Start an authenticated loopback NDJSON bridge (`127.0.0.1:0`) inside the Tauri process so
/// spawned `--mcp-server` subprocesses read & write directly against live `WorkspaceState`.
pub async fn start_live_mcp_bridge<F>(
    workspace: Arc<Mutex<WorkspaceState>>,
    on_workspace_mutated: F,
) -> io::Result<LiveBridgeEndpoint>
where
    F: Fn(&WorkspaceState) + Send + Sync + 'static,
{
    start_guarded_mcp_bridge(
        workspace,
        on_workspace_mutated,
        Arc::new(AtomicBool::new(true)),
    )
    .await
}

/// The desktop owns write authority for the duration of a Design turn. Check
/// the gate after authenticating and locking the workspace, never at connect.
pub async fn start_guarded_mcp_bridge<F>(
    workspace: Arc<Mutex<WorkspaceState>>,
    on_workspace_mutated: F,
    allow_design: Arc<AtomicBool>,
) -> io::Result<LiveBridgeEndpoint>
where
    F: Fn(&WorkspaceState) + Send + Sync + 'static,
{
    start_bridge(workspace, on_workspace_mutated, allow_design, None).await
}

/// The callback uses the active Code turn's reference and shared browser.
/// No bridge caller can select a page, frame, or path.
pub async fn start_code_mcp_bridge(
    workspace: Arc<Mutex<WorkspaceState>>,
    compare: CompareCallback,
) -> io::Result<LiveBridgeEndpoint> {
    start_bridge(
        workspace,
        |_| {},
        Arc::new(AtomicBool::new(false)),
        Some(compare),
    )
    .await
}

async fn start_bridge<F>(
    workspace: Arc<Mutex<WorkspaceState>>,
    on_workspace_mutated: F,
    allow_design: Arc<AtomicBool>,
    compare: Option<CompareCallback>,
) -> io::Result<LiveBridgeEndpoint>
where
    F: Fn(&WorkspaceState) + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?.to_string();
    let token = Uuid::new_v4().to_string();
    let expected_token = token.clone();
    let notify = Arc::new(on_workspace_mutated);

    let task = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let ws_arc = workspace.clone();
            let tok = expected_token.clone();
            let notify_cb = notify.clone();
            let gate = allow_design.clone();
            let compare = compare.clone();
            tokio::spawn(async move {
                let (read_half, mut write_half) = stream.into_split();
                // This protocol uses a fresh connection per call. Bound the
                // unauthenticated request before deserializing any JSON.
                let mut reader = TokioBufReader::new(read_half).take(2 * 1024 * 1024);
                let mut line = String::new();
                let read =
                    tokio::time::timeout(Duration::from_secs(10), reader.read_line(&mut line))
                        .await;
                if !matches!(read, Ok(Ok(_))) || !line.ends_with('\n') {
                    return;
                }
                let resp =
                    bridge_response(&ws_arc, &tok, &line, &gate, &*notify_cb, compare.as_ref())
                        .await;
                if let Ok(encoded) = serde_json::to_string(&resp) {
                    let _ = write_half.write_all(encoded.as_bytes()).await;
                    let _ = write_half.write_all(b"\n").await;
                    let _ = write_half.flush().await;
                }
            });
        }
    });

    Ok(LiveBridgeEndpoint {
        addr,
        token,
        _listener: Arc::new(BridgeListener(task)),
    })
}

async fn bridge_response(
    workspace: &Mutex<WorkspaceState>,
    token: &str,
    line: &str,
    allow_design: &AtomicBool,
    notify: &impl Fn(&WorkspaceState),
    compare: Option<&CompareCallback>,
) -> BridgeResponse {
    let req = match serde_json::from_str::<BridgeRequest>(line) {
        Ok(req) if req.token == token => req,
        Ok(_) => {
            return BridgeResponse {
                ok: false,
                text: "Unauthorized MCP bridge token".into(),
            }
        }
        Err(e) => {
            return BridgeResponse {
                ok: false,
                text: format!("Invalid bridge payload: {e}"),
            }
        }
    };
    let started = std::time::Instant::now();
    if req.tool == COMPARE_PREVIEW {
        // Run Chrome outside the workspace lock. Each call must acquire fresh
        // pixels and recheck the session, including after cancellation.
        let output = match compare {
            Some(capture) if req.args.as_object().is_some_and(|args| args.is_empty()) => {
                capture().await
            }
            Some(_) => Err("compare_preview_to_figma accepts no arguments. Pass {}.".into()),
            None => Err("A live Code session is required for visual comparison.".into()),
        };
        activity::record(&mut workspace.lock(), "code", &req.tool, &req.args, started, output.is_ok(), false);
        return match output {
            Ok(text) => BridgeResponse { ok: true, text },
            Err(text) => BridgeResponse { ok: false, text },
        };
    }
    let mut ws = workspace.lock();
    if compare.is_some() {
        if let Some(result) = code_context::read(&ws, &req.tool, &req.args) {
            activity::record(&mut ws, "code", &req.tool, &req.args, started, result.is_ok(), false);
            return match result {
                Ok(text) => BridgeResponse { ok: true, text },
                Err(text) => BridgeResponse { ok: false, text },
            };
        }
    }
    let access = if allow_design.load(Ordering::Acquire) {
        Access::Canvas
    } else {
        Access::ReadOnly
    };
    let output = dispatch(&mut ws, &req.tool, &req.args, access);
    let source = if compare.is_some() { "code" } else { "canvas" };
    activity::record(&mut ws, source, &req.tool, &req.args, started, output.is_ok(), matches!(output, Ok((_, true))));
    match output {
        Ok((text, mutated)) => {
            if mutated {
                resolve_cross_file_references(&mut ws.documents);
                notify(&ws);
            }
            BridgeResponse { ok: true, text }
        }
        Err(text) => BridgeResponse { ok: false, text },
    }
}

pub(crate) const SUPPORTED_MCP_PROTOCOL_VERSIONS: &[&str] =
    &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

pub(crate) fn negotiate_protocol_version(requested: Option<&str>) -> &'static str {
    requested
        .and_then(|req| {
            SUPPORTED_MCP_PROTOCOL_VERSIONS
                .iter()
                .copied()
                .find(|&supported| supported == req)
        })
        .unwrap_or(SUPPORTED_MCP_PROTOCOL_VERSIONS[0])
}

fn initialize_result(params: &Value, read_only: bool) -> Value {
    let version = negotiate_protocol_version(params.get("protocolVersion").and_then(Value::as_str));
    let instructions = if read_only {
        "Read-only Figmify MCP context for inspecting designs, tokens, and Code Connect mappings. Start with list_frames, get_active_design_system, and get_implementation_context (paginating nextOffset until null); check get_code_connect, list_components, and get_shadcn_context before editing code."
    } else {
        "Figmify MCP server for inspecting designs and editing layers on the active Canvas. Inspect list_frames, list_component_sets, list_variable_collections, and get_design_tokens first; prefer compose_frame with Auto Layout, semantic tokens, and real library instances, and verify results with get_implementation_context."
    };
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": {
            "name": "figmify",
            "version": env!("CARGO_PKG_VERSION")
        },
        "instructions": instructions
    })
}

/// Headless stdio MCP JSON-RPC 2.0 server entrypoint (`--mcp-server`).
pub fn run_mcp_server_stdio(
    snapshot_path: &Path,
    bridge_addr: Option<String>,
    bridge_token: Option<String>,
    read_only: bool,
) -> ! {
    let mut standalone = Standalone::default();
    let live_bridge = bridge_addr.as_ref().is_some_and(|s| !s.is_empty())
        && bridge_token.as_ref().is_some_and(|s| !s.is_empty());
    // Enforce --read-only even when a client sends a cached write tool by name.
    let allowed = read_only.then(|| {
        if live_bridge {
            code_tool_names()
        } else {
            session_tool_names(false)
        }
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
                            "result": initialize_result(&params, read_only)
                        }),
                    );
                }
            }
            "notifications/initialized" => {}
            "ping" => {
                if let Some(id) = id {
                    write_mcp(&mut stdout, &json!({"jsonrpc":"2.0","id":id,"result":{}}));
                }
            }
            "tools/list" => {
                if let Some(req_id) = id {
                    // ACP hosts can cache tools across turns. The bridge enforces
                    // the dynamic Design gate again for every write.
                    let access = if read_only {
                        Access::ReadOnly
                    } else if bridge_addr.is_some() {
                        Access::Canvas
                    } else if standalone
                        .load(snapshot_path)
                        .is_ok_and(|(ws, _)| ws.mcp_read_only)
                    {
                        Access::ReadOnly
                    } else {
                        Access::Standalone
                    };
                    let tools = stdio_schemas(access, live_bridge);
                    write_mcp(
                        &mut stdout,
                        &json!({
                            "jsonrpc": "2.0",
                            "id": req_id,
                            "result": { "tools": tools }
                        }),
                    );
                }
            }
            "tools/call" => {
                if let Some(req_id) = id {
                    let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    let args = params.get("arguments").cloned().unwrap_or(json!({}));

                    // Never replay a failed live request against a stale local copy.
                    // A timed-out mutation may already have committed in the desktop app.
                    let output = match (bridge_addr.as_deref(), bridge_token.as_deref()) {
                        _ if tool_name == COMPARE_PREVIEW && !(read_only && live_bridge) => {
                            Err("A live Code session is required for visual comparison.".into())
                        }
                        _ if allowed
                            .as_ref()
                            .is_some_and(|names| !names.iter().any(|name| name == tool_name)) =>
                        {
                            Err("Read-only MCP context. Tool unavailable in Code.".into())
                        }
                        (Some(addr), Some(token)) => {
                            call_live_bridge(addr, token, tool_name, &args)
                        }
                        (None, None) => standalone.call(snapshot_path, tool_name, &args),
                        _ => Err("Incomplete live bridge configuration.".into()),
                    };
                    write_mcp(
                        &mut stdout,
                        &json!({
                            "jsonrpc":"2.0", "id":req_id, "result":tool_result(tool_name,output)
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

fn tool_result(tool: &str, output: Result<String, String>) -> Value {
    let result = output.and_then(|text| {
        if tool == "get_image_asset" {
            serde_json::from_str(&text).map_err(|e| format!("Invalid image result: {e}"))
        } else {
            Ok(json!({"type":"text","text":text}))
        }
    });
    match result {
        Ok(content) => json!({"content":[content]}),
        Err(error) => json!({"isError":true, "content":[{"type":"text","text":error}]}),
    }
}

pub(crate) fn call_live_bridge(
    addr: &str,
    token: &str,
    tool: &str,
    args: &Value,
) -> Result<String, String> {
    let addr = addr
        .parse::<std::net::SocketAddr>()
        .map_err(|e| e.to_string())?;
    if !addr.ip().is_loopback() {
        return Err("The live MCP bridge must be local.".into());
    }
    let mut stream =
        TcpStream::connect_timeout(&addr, Duration::from_secs(5)).map_err(|e| e.to_string())?;
    stream
        .set_read_timeout(Some(Duration::from_secs(30)))
        .map_err(|e| e.to_string())?;
    stream
        .set_write_timeout(Some(Duration::from_secs(10)))
        .map_err(|e| e.to_string())?;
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
    reader
        .read_line(&mut resp_line)
        .map_err(|e| e.to_string())?;
    let resp: BridgeResponse = serde_json::from_str(resp_line.trim()).map_err(|e| e.to_string())?;
    if resp.ok {
        Ok(resp.text)
    } else {
        Err(resp.text)
    }
}

#[derive(Default)]
struct Standalone {
    loaded: Option<(WorkspaceState, SystemTime)>,
}

fn modified(path: &Path) -> Result<SystemTime, String> {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .map_err(|e| e.to_string())
}

impl Standalone {
    fn load(&mut self, path: &Path) -> Result<&mut (WorkspaceState, SystemTime), String> {
        // ACP can replace the snapshot between turns. Preserve the local undo
        // history until a new snapshot arrives.
        let current = modified(path)?;
        if self.loaded.as_ref().map(|(_, stamp)| *stamp) != Some(current) {
            self.loaded = Some((load_workspace_from_snapshot(path)?, current));
        }
        self.loaded
            .as_mut()
            .ok_or_else(|| "Snapshot unavailable".into())
    }
    fn call(&mut self, path: &Path, tool: &str, args: &Value) -> Result<String, String> {
        let (ws, stamp) = self.load(path)?;
        let (out, mutated) = try_execute(ws, tool, args)?;
        if mutated {
            resolve_cross_file_references(&mut ws.documents);
            if let Err(err) = persist_standalone_snapshot(ws, path) {
                self.loaded = None;
                return Err(format!("Failed to update MCP snapshot: {err}"));
            }
            *stamp = modified(path)?;
        }
        Ok(out)
    }
}

pub(crate) fn load_workspace_from_snapshot(snapshot_path: &Path) -> Result<WorkspaceState, String> {
    let file = std::fs::File::open(snapshot_path).map_err(|e| e.to_string())?;
    let snap: McpWorkspaceSnapshot = serde_json::from_reader(BufReader::new(file))
        .map_err(|e| format!("Invalid MCP snapshot: {e}"))?;
    let mut ws = WorkspaceState::empty();
    ws.mcp_read_only = snap.read_only;
    ws.image_files = snap.read_only.then(|| image_folder(snapshot_path));
    ws.documents = snap.documents;
    ws.missing_fonts = snap.missing_fonts;
    ws.detected_shadcn = snap.detected_shadcn;
    // A snapshot must never grant access to an arbitrary project. The actual
    // current directory is set by the MCP host, independently of this file.
    let repo = snap.target_repo_path.and_then(|p| p.canonicalize().ok());
    ws.target_repo_path = std::env::current_dir()
        .and_then(|cwd| cwd.canonicalize())
        .ok()
        .filter(|cwd| repo.as_ref() == Some(cwd));
    ws.set_repository_catalog(snap.component_catalog);
    if let Some(ds) = snap.active_design_system {
        let ds_id = ds.id.clone();
        if let Some(existing) = ws
            .design_systems
            .profiles
            .iter_mut()
            .find(|p| p.id == ds_id)
        {
            *existing = ds;
        } else {
            ws.design_systems.profiles.push(ds);
        }
        let _ = ws.design_systems.set_active(&ds_id);
    }
    ws.active_ds_mut().code_connect = snap.code_connect;
    Ok(ws)
}

pub(crate) fn persist_standalone_snapshot(
    ws: &WorkspaceState,
    snapshot_path: &Path,
) -> io::Result<()> {
    persist_snapshot(ws, snapshot_path, ws.mcp_read_only)
}

pub(crate) fn persist_read_only_snapshot(
    ws: &WorkspaceState,
    snapshot_path: &Path,
) -> io::Result<()> {
    persist_snapshot(ws, snapshot_path, true)
}

fn agent_profile(ds: &DesignSystemProfile) -> DesignSystemProfile {
    let mut profile = ds.clone();
    // A manual index address may contain private access parameters.
    profile.registry_url = None;
    profile
}

fn image_folder(snapshot_path: &Path) -> PathBuf {
    snapshot_path.with_extension("images")
}

/// Hashes come from the names inside a `.fig`, so only a real one becomes a file name.
fn image_file(folder: &Path, hash: &str) -> Option<PathBuf> {
    (!hash.is_empty() && hash.bytes().all(|b| b.is_ascii_hexdigit())).then(|| folder.join(hash))
}

fn share_document(doc: &ParsedFigDocument, folder: &Path) -> io::Result<ParsedFigDocument> {
    let mut shared = doc.without_content();
    shared.pages = doc.pages.clone();
    shared.thumbnail_data_uri = None;
    if !doc.images.is_empty() {
        let mut builder = std::fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        if let Err(error) = builder.create(folder) {
            if error.kind() != io::ErrorKind::AlreadyExists {
                return Err(error);
            }
        }
    }
    for (hash, uri) in &doc.images {
        let kept = match image_file(folder, hash) {
            Some(file) => {
                if !file.exists() {
                    let mut out = NamedTempFile::new_in(folder)?;
                    out.write_all(uri.as_bytes())?;
                    out.persist(&file).map_err(|e| e.error)?;
                }
                String::new()
            }
            None => uri.clone(),
        };
        shared.images.insert(hash.clone(), kept);
    }
    Ok(shared)
}

/// Removes the copy made for an agent.
pub(crate) fn remove_snapshot(snapshot_path: &Path) {
    let _ = std::fs::remove_file(snapshot_path);
    let _ = std::fs::remove_dir_all(image_folder(snapshot_path));
}

fn persist_snapshot(ws: &WorkspaceState, snapshot_path: &Path, read_only: bool) -> io::Result<()> {
    let active = ws.active_ds();
    // The read-only copy cannot save a file, so it goes without the hidden library, and the images stay
    // in files of their own that are written only once.
    let documents = if read_only {
        let folder = image_folder(snapshot_path);
        ws.documents.iter().map(|doc| share_document(doc, &folder)).collect::<io::Result<_>>()?
    } else {
        ws.documents.clone()
    };
    let snap = McpWorkspaceSnapshot {
        read_only,
        documents,
        code_connect: active.code_connect.clone(),
        // The active profile already carries its catalog. Keep scanned exports separate.
        component_catalog: ComponentCatalog {
            local_components: ws.repo_scanned_components.clone(),
            libraries: ws.component_libraries.clone(),
        },
        active_design_system: Some(agent_profile(active)),
        detected_shadcn: crate::design_systems::shadcn::current_config(ws),
        target_repo_path: ws.target_repo_path.clone(),
        missing_fonts: ws.missing_fonts.clone(),
    };
    // Private temp file (0600 on Unix), replaced atomically in the same directory.
    let directory = snapshot_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = NamedTempFile::new_in(directory)?;
    {
        let mut out = io::BufWriter::new(file.as_file_mut());
        serde_json::to_writer(&mut out, &snap).map_err(io::Error::other)?;
        out.flush()?;
    }
    file.persist(snapshot_path).map_err(|e| e.error)?;
    Ok(())
}

pub fn mcp_tool_schemas() -> Value {
    schemas_for(Access::Standalone)
}

pub(crate) fn session_tool_names(live: bool) -> Vec<String> {
    tool_names(schemas_for(if live {
        Access::Canvas
    } else {
        Access::ReadOnly
    }))
}

pub(crate) fn code_tool_names() -> Vec<String> {
    tool_names(stdio_schemas(Access::ReadOnly, true))
}

fn tool_names(schemas: Value) -> Vec<String> {
    schemas
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
        .collect()
}

fn stdio_schemas(access: Access, live_bridge: bool) -> Value {
    let compare = access == Access::ReadOnly && live_bridge;
    let mut tools = schemas_for(access);
    if compare {
        tools.as_array_mut().unwrap().extend(code_context::schemas());
        tools.as_array_mut().unwrap().push(json!({
            "name": COMPARE_PREVIEW,
            "description": "Compare the shared Chrome tab at scroll origin with animations stabilized 1:1 to the Figma selection attached to this Code turn. Live screenshots may differ. If the samples remain unstable, the measurement is withheld. Do not edit based on motion or scrolling. Returns differing pixel counts, pctAbove16, mean absolute RGB error, affected regions and expected styles. Inspect those regions with Chrome DevTools. After edits, wait for Fast Refresh or live updates and verify the expected DOM or style change in the same tab before measuring again. If unconfirmed, stop corrections and ask the user before reloading. Takes no paths and writes no files.",
            "inputSchema": {"type":"object","properties":{},"additionalProperties":false}
        }));
    }
    tools
}

fn schemas_for(access: Access) -> Value {
    let mut tools = json!([
        // --- READ TOOLS ---
        context::schema(),
        {
            "name": "query_nodes",
            "description": "Select nodes with /child and //descendant steps. Examples: //FRAME[@width < 300]/TEXT, //SECTION//*[@name='CTA']. Follow nextOffset until null.",
            "inputSchema":{"type":"object","properties":{
                "docId":{"type":"string"},"query":{"type":"string"},
                "offset":{"type":"integer","minimum":0},"limit":{"type":"integer","minimum":1,"maximum":500}
            },"required":["docId","query"],"additionalProperties":false}
        },
        {
            "name": "list_documents",
            "description": "List open documents without their filesystem paths. Pass docId explicitly on each call.",
            "inputSchema":{"type":"object","properties":{},"additionalProperties":false}
        },
        {
            "name": "lint_document",
            "description": "Review accessibility, layout and token usage. Strict adds advisory visual heuristics. No changes are applied.",
            "inputSchema":{"type":"object","properties":{
                "docId":{"type":"string"},"nodeId":{"type":"string"},
                "preset":{"type":"string","enum":["recommended","strict","accessibility"]}
            },"required":["docId"],"additionalProperties":false}
        },
        {
            "name": "get_project_skills",
            "description": "List enabled Figmify checks learned for this repository and active design system.",
            "inputSchema": {"type":"object","properties":{}}
        },
        {
            "name": "get_image_asset",
            "description": "Return the original embedded PNG, JPEG or WebP referenced by a layer paint. Use the layer id and imageHash from get_implementation_context.",
            "inputSchema": {
                "type": "object", "properties":{
                    "docId":{"type":"string"}, "nodeId":{"type":"string"}, "imageHash":{"type":"string"}
                },
                "required":["docId","nodeId","imageHash"]
            }
        },
        {
            "name": "list_frames",
            "description": "List all loaded .fig documents, pages, and top-level frames in the Figmify workspace.",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_frame_ir",
            "description": "Semantic IR with Code Connect bindings. Default Markdown, compact:true for dictionaries, format:jsx for Design-JSX.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "compact": {"type":"boolean"},
                    "format": {"type":"string","enum":["json","jsx"]},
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
            "description": "Return W3C DTCG tokens, CSS custom properties, and Tailwind v4 @theme extracted from loaded .fig files and active DS. `inUse` marks the tokens that the screens show. The stylesheets only have those, the linked ones and the ones of the Design System.",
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
            "name": "get_shadcn_context",
            "description": "Read project shadcn aliases, base, style, CSS, icon library, registry names and declared vs imported component libraries. No network or installation. Check active before using shadcn.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "list_components",
            "description": "Search local exports and Design System suggestions by name or import path. Pass query (even empty) for compact pages with origin, fileLibraries (direct imports in the source file) and nextOffset. Profile entries do not prove installation. With no arguments returns the full legacy catalog.",
            "inputSchema": {
                "type": "object", "additionalProperties": false,
                "properties": {
                    "query": {"type": "string", "maxLength": 200},
                    "offset": {"type": "integer", "minimum": 0},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 50}
                }
            }
        },
        {
            "name": "list_component_sets",
            "description": "List real Figma Component Sets, their variants, and native component properties (VARIANT, BOOLEAN, TEXT, INSTANCE_SWAP) across all open .fig documents and libraries. Sets may share a name: page tells them apart and is absent in the hidden library of a file. Search by name or page.",
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "query": { "type": "string", "maxLength": 200 },
                    "offset": { "type": "integer", "minimum": 0 },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
                }
            }
        },
        {
            "name": "list_variable_collections",
            "description": "List native Figma Variable Collections (such as Theme and Style), their modes, and variable definitions across all open .fig documents.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "get_active_design_system",
            "description": "Return the active 3-layer Design System profile (brand, spec, primitives, styling, guidelines, reference tokens).",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "render_frame_svg",
            "description": "Inspect vector paths and basic geometry in approximate SVG. Use get_implementation_context for exact styling and get_image_asset for embedded raster artwork.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "nodeId": { "type": "string" }
                },
                "required": ["docId", "nodeId"]
            }
        }
    ]);
    if access == Access::ReadOnly {
        return tools;
    }
    let mut writes = json!([
        batch::schema(),
        compose::schema(),
        {
            "name": "conversion_status", "description": "List conversions, source hashes, missing files and orphaned roots for a document.",
            "inputSchema": {"type":"object","properties":{"docId":{"type":"string"}},"required":["docId"]}
        },
        {
            "name": "upsert_variables", "description": "Sync variables by key tokens:<sourcePath> on a page. Supply relative sourcePath, sourceHash and modeValues by mode name. Use hex colors.",
            "inputSchema": conversion::input(true)
        },
        {
            "name": "upsert_screen", "description": "Compose or refresh route:/path by key, relative sourcePath and sourceHash. Same layout arguments as compose_frame.",
            "inputSchema": conversion::input(false)
        },
        {
            "name": "upsert_component", "description": "Compose or refresh sourcePath#ExportName with a relative TSX/JSX path and sourceHash. Suggest a local Code Connect binding.",
            "inputSchema": conversion::input(false)
        },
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
            "description": "Insert an INSTANCE of a component from the active Design System (e.g., Button, Card, Input) directly into the Canvas.",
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
            "description": "Save a .fig document inside the target repository. Only .fig destinations are allowed.",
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
                    "variantProps": {
                        "type": "object",
                        "additionalProperties": { "type": "string" }
                    }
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
        },
        {
            "name": "instantiate_component",
            "description": "Instantiate a real Component Set or SYMBOL from an open .fig library onto a frame or page, optionally applying variantProps and native componentProps (BOOLEAN, TEXT, INSTANCE_SWAP) in one undoable edit.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "parentId": { "type": "string" },
                    "componentSetId": { "type": "string" },
                    "symbolId": { "type": "string" },
                    "componentKey": { "type": "string" },
                    "componentName": { "type": "string" },
                    "name": { "type": "string" },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "width": { "type": "number" },
                    "height": { "type": "number" },
                    "labelText": { "type": "string" },
                    "variantProps": {
                        "type": "object",
                        "additionalProperties": { "type": "string" }
                    },
                    "componentProps": {
                        "type": "object",
                        "additionalProperties": {}
                    }
                },
                "required": ["docId", "parentId"]
            }
        },
        {
            "name": "set_instance_properties",
            "description": "Set one or more native Figma component properties (BOOLEAN, TEXT, INSTANCE_SWAP, VARIANT) on an INSTANCE in a single undoable edit.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "nodeId": { "type": "string" },
                    "properties": {
                        "type": "object",
                        "additionalProperties": {}
                    }
                },
                "required": ["docId", "nodeId", "properties"]
            }
        },
        {
            "name": "set_collection_mode",
            "description": "Switch a single native Variable Collection mode (e.g. Theme -> Light or Style -> Lyra) on a frame or node without disturbing other active collections.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "docId": { "type": "string" },
                    "nodeId": { "type": "string" },
                    "collection": { "type": "string" },
                    "mode": { "type": "string" }
                },
                "required": ["docId", "nodeId", "collection", "mode"]
            }
        },
        {
            "name": "apply_shadcn_theme",
            "description": "Apply a shadcn/ui Create preset or tweakcn CSS theme to Canvas variables and open frames only. Never writes files to the repository in Design mode.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "css": { "type": "string" },
                    "presetText": { "type": "string" },
                    "style": { "type": "string" },
                    "baseColor": { "type": "string" },
                    "accentTheme": { "type": "string" },
                    "radius": { "type": "string" },
                    "iconLibrary": { "type": "string" },
                    "base": { "type": "string" },
                    "activeColorMode": { "type": "string", "enum": ["light", "dark"] },
                    "syncToCode": { "type": "boolean" }
                }
            }
        }
    ]);
    if let (Some(items), Some(edits)) = (tools.as_array_mut(), writes.as_array_mut()) {
        if access == Access::Canvas {
            edits.retain(|tool| tool["name"] != "save_fig_document");
        } else {
            edits.retain(|tool| !matches!(tool["name"].as_str(), Some("conversion_status" | "upsert_screen" | "upsert_component" | "upsert_variables")));
        }
        items.append(edits);
    }
    tools
}

/// In-process interface for ACP preview generation. MCP transports use
/// try_execute directly to preserve the protocol's explicit error flag.
pub fn execute_mcp_tool_on_workspace(
    ws: &mut WorkspaceState,
    tool_name: &str,
    args: &Value,
) -> (String, bool) {
    try_execute(ws, tool_name, args).unwrap_or_else(|err| (err, false))
}

fn try_execute(
    ws: &mut WorkspaceState,
    tool_name: &str,
    args: &Value,
) -> Result<(String, bool), String> {
    dispatch(ws, tool_name, args, Access::Standalone)
}

#[derive(PartialEq, Eq)]
enum Access {
    ReadOnly,
    Canvas,
    Standalone,
}

fn list_components(ws: &WorkspaceState, args: &Value) -> Result<String, String> {
    if args == &json!({}) {
        return Ok(json!(ws.component_catalog()).to_string());
    }
    #[derive(Default, Deserialize)]
    #[serde(default, deny_unknown_fields)]
    struct Page {
        query: String,
        offset: usize,
        limit: Option<usize>,
    }
    let page: Page = serde_json::from_value(args.clone())
        .map_err(|_| "Expected a query string and non-negative integer offset and limit.")?;
    let limit = page.limit.unwrap_or(20);
    if page.query.chars().count() > 200 || !(1..=50).contains(&limit) {
        return Err("Use a query of up to 200 characters and a limit of 1 to 50.".into());
    }
    let query = page.query.trim().to_lowercase();
    let mut items = Vec::new();
    let mut total = 0;
    for (index, component) in ws
        .component_catalog()
        .local_components
        .into_iter()
        .enumerate()
    {
        if !component.name.to_lowercase().contains(&query)
            && !component.import_path.to_lowercase().contains(&query)
        {
            continue;
        }
        if total >= page.offset && items.len() < limit {
            // component_catalog puts scanned exports first, then unique profile suggestions.
            let origin = if index < ws.repo_scanned_components.len() {
                "repository"
            } else {
                "profile"
            };
            let libraries = ws.component_libraries.by_file.get(&component.file_path)
                .filter(|_| origin == "repository");
            items.push(json!({
                "fileLibraries": libraries.map(Vec::as_slice).unwrap_or_default(),
                "id": component.id, "name": component.name, "importPath": component.import_path,
                "exportType": component.export_type, "origin": origin, "props": component.props,
            }));
        }
        total += 1;
    }
    let end = page.offset.saturating_add(items.len());
    Ok(
        json!({"localComponents":items,"total":total,"nextOffset":(end < total).then_some(end)})
            .to_string(),
    )
}

fn list_component_sets_mcp(ws: &WorkspaceState, args: &Value) -> Result<String, String> {
    #[derive(Default, Deserialize)]
    #[serde(default, deny_unknown_fields)]
    struct Page {
        query: String,
        offset: usize,
        limit: Option<usize>,
    }
    let page: Page = serde_json::from_value(args.clone())
        .map_err(|_| "Expected optional query string and non-negative integer offset and limit.")?;
    let limit = page.limit.unwrap_or(50);
    if page.query.chars().count() > 200 || !(1..=50).contains(&limit) {
        return Err("Use a query of up to 200 characters and a limit of 1 to 50.".into());
    }
    let query = page.query.trim().to_lowercase();
    let all = editor_list_component_sets(&ws.documents);
    let mut items = Vec::new();
    let mut total = 0usize;
    for set in all {
        if !query.is_empty()
            && !set.set_name.to_lowercase().contains(&query)
            && !set.page.as_deref().is_some_and(|page| page.to_lowercase().contains(&query))
            && !set.variants.iter().any(|v| {
                v.component_key
                    .as_deref()
                    .is_some_and(|k| k.to_lowercase().contains(&query))
            })
        {
            continue;
        }
        if total >= page.offset && items.len() < limit {
            items.push(set);
        }
        total += 1;
    }
    let end = page.offset.saturating_add(items.len());
    Ok(
        json!({ "componentSets": items, "total": total, "nextOffset": (end < total).then_some(end) })
            .to_string(),
    )
}

fn list_variable_collections_mcp(ws: &WorkspaceState, args: &Value) -> Result<String, String> {
    if args != &json!({}) {
        return Err("list_variable_collections takes no arguments.".into());
    }
    let mut seen = HashSet::new();
    let mut collections = Vec::new();
    for doc in &ws.documents {
        for col in &doc.variable_collections {
            let key = format!("{}:{}", col.id, col.name.to_lowercase());
            if !seen.insert(key) {
                continue;
            }
            let vars: Vec<Value> = doc
                .variables
                .iter()
                .filter(|v| {
                    v.collection_id == col.id || v.collection_name.eq_ignore_ascii_case(&col.name)
                })
                .map(|v| {
                    json!({
                        "id": v.id,
                        "name": v.name,
                        "valueType": v.value_type
                    })
                })
                .collect();
            collections.push(json!({
                "id": col.id,
                "name": col.name,
                "docId": doc.id,
                "docName": doc.name,
                "defaultModeId": col.default_mode_id,
                "modes": col.modes,
                "variables": vars
            }));
        }
    }
    Ok(json!({ "collections": collections }).to_string())
}

fn dispatch(
    ws: &mut WorkspaceState,
    tool_name: &str,
    args: &Value,
    access: Access,
) -> Result<(String, bool), String> {
    if !args.is_object() {
        return Err("Arguments must be a JSON object.".into());
    }
    let ds = ws.active_ds();
    let text = match tool_name {
        "list_documents" => json!(ws.documents.iter().map(|d| json!({
            "docId": d.id, "name": d.name, "role": d.role, "pages": d.pages.len()
        })).collect::<Vec<_>>()).to_string(),
        "query_nodes" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase", deny_unknown_fields)]
            struct Query {
                doc_id: String,
                query: String,
                offset: Option<usize>,
                limit: Option<usize>,
            }
            let q: Query = serde_json::from_value(args.clone()).map_err(|_| "Invalid query_nodes arguments")?;
            let doc = ws.documents.iter().find(|d| d.id == q.doc_id).ok_or("Document not found")?;
            crate::figma::query::query(doc, &q.query, q.offset.unwrap_or(0), q.limit.unwrap_or(100))?.to_string()
        }
        "lint_document" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase", deny_unknown_fields)]
            struct Request {
                doc_id: String,
                node_id: Option<String>,
                #[serde(default)]
                preset: crate::figma::lint::Preset,
            }
            let request: Request = serde_json::from_value(args.clone()).map_err(|_| "Invalid lint_document arguments")?;
            let doc = ws.documents.iter().find(|d| d.id == request.doc_id).ok_or("Document not found")?;
            json!(crate::figma::lint::audit(doc, request.node_id.as_deref(), request.preset)?).to_string()
        }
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
                                    "x": f.x, "y": f.y,
                                    "width": f.width, "height": f.height,
                                    "size": format!("{}x{}", f.width as i32, f.height as i32)
                                })
                            })
                        })
                        .collect();
                    json!({
                        "docId": doc.id,
                        "name": doc.name,
                        "role": doc.role,
                        "pages": doc.pages.iter().map(|p|json!({"pageId":p.id,"name":p.name})).collect::<Vec<_>>(),
                        "frames": frames
                    })
                })
                .collect();
            Value::Array(summary).to_string()
        }
        "get_implementation_context"
        | "get_image_asset"
        | "render_frame_svg"
        | "get_frame_ir"
        | "audit_ds_coverage" => {
            let doc_id = args["docId"].as_str().ok_or("docId is required")?;
            let node_id = args["nodeId"].as_str().ok_or("nodeId is required")?;
            let doc = ws
                .documents
                .iter()
                .find(|d| d.id == doc_id)
                .ok_or_else(|| {
                    format!("Document '{doc_id}' not found. Use list_frames to refresh selections.")
                })?;
            let node = find_node(doc, node_id)
                .ok_or_else(|| format!("Node '{node_id}' not found in document '{doc_id}'."))?;
            match tool_name {
                "get_implementation_context" => {
                    context::implementation_context(ws, doc, node, args)?
                }
                "get_image_asset" => {
                    let hash = args["imageHash"].as_str().ok_or("imageHash is required")?;
                    if !node
                        .fills
                        .iter()
                        .chain(&node.strokes)
                        .any(|p| p.visible && p.image_hash.as_deref() == Some(hash))
                    {
                        return Err("Image is not referenced by this layer.".into());
                    }
                    let shared = ws.image_files.as_deref()
                        .filter(|_| doc.images.get(hash).is_some_and(String::is_empty))
                        .and_then(|folder| std::fs::read_to_string(image_file(folder, hash)?).ok());
                    let (mime, data) = shared
                        .as_ref()
                        .or_else(|| doc.images.get(hash))
                        .and_then(|uri| uri.strip_prefix("data:"))
                        .and_then(|url| url.split_once(";base64,"))
                        .ok_or("Image not found in this document.")?;
                    if !matches!(mime, "image/png" | "image/jpeg" | "image/webp") || data.is_empty()
                    {
                        return Err("Expected an embedded PNG, JPEG or WebP image.".into());
                    }
                    json!({"type":"image","mimeType":mime,"data":data}).to_string()
                }
                "render_frame_svg" => render_node_to_svg_rust(node),
                _ => {
                    let tokens = extract_design_tokens_with_config(
                        &ws.documents,
                        &ds.reference_tokens,
                        Some(&ds.token_config),
                    );
                    let ir = build_design_ir_with_spec(node, &ds.code_connect, &tokens.tokens, &ds.spec, &ws.missing_fonts);
                    if tool_name == "get_frame_ir" {
                        let (compact, jsx) = context::options(args)?;
                        if compact || args.get("format").is_some() { ir.compact_context(jsx) } else { ir.llm_markdown }
                    } else {
                        json!(ir.audit).to_string()
                    }
                }
            }
        }
        "get_project_skills" => {
            let active: Vec<_> = crate::acp::skills::list(ws)
                .map_err(|e| e.to_string())?
                .into_iter()
                .filter(|s| s.enabled)
                .collect();
            json!(active).to_string()
        }
        "get_code_connect" => json!(ds.code_connect).to_string(),
        "get_design_tokens" => json!(ws.design_tokens()).to_string(),
        "list_components" => list_components(ws, args)?,
        "list_component_sets" => list_component_sets_mcp(ws, args)?,
        "list_variable_collections" => list_variable_collections_mcp(ws, args)?,
        "get_shadcn_context" => {
            if args != &json!({}) {
                return Err("get_shadcn_context takes no arguments.".into());
            }
            crate::design_systems::shadcn::context(ws).to_string()
        }
        "get_active_design_system" => json!(agent_profile(ds)).to_string(),
        // The only route to any mutation, including future write tools.
        _ => {
            if ws.mcp_read_only || access == Access::ReadOnly {
                return Err("Read-only MCP context. Canvas edits require an active Design turn on the live bridge.".into());
            }
            if access != Access::Standalone && tool_name == "save_fig_document" {
                return Err("Use Save in the desktop app to persist a .fig file.".into());
            }
            if matches!(tool_name, "conversion_status" | "upsert_variables" | "upsert_screen" | "upsert_component") {
                if access != Access::Canvas { return Err("Requires a live Design turn".into()); }
                return conversion::execute(ws, tool_name, args);
            }
            let (text, mutated) = execute_write(ws, tool_name, args);
            return if mutated { Ok((text, true)) } else { Err(text) };
        }
    };
    Ok((text, false))
}

fn execute_write(ws: &mut WorkspaceState, tool_name: &str, args: &Value) -> (String, bool) {
    match tool_name {
        // --- WRITE TOOLS ---
        "create_document" => {
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("AgentScreen.fig")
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

        "compose_frame"
        | "instantiate_component"
        | "create_frame"
        | "create_element"
        | "insert_ds_component" => match compose::create(ws, tool_name, args) {
            Ok(text) => (text, true),
            Err(error) => (error, false),
        },
        "batch" => batch::run(ws, args),
        "update_node" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            run_ai_ops(
                ws,
                doc_id,
                format!("Agente: Atualizar nó {}", node_id),
                vec![batch::update(node_id, args)],
            )
        }

        "apply_auto_layout" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            let enabled = args
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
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
            run_ai_ops(
                ws,
                doc_id,
                format!("Agente: Auto Layout em {}", node_id),
                vec![op],
            )
        }

        "bind_design_token" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            let token_name = args.get("tokenName").and_then(|v| v.as_str()).unwrap_or("");
            let active_ds = ws.active_ds().clone();
            let all_tokens = extract_design_tokens_with_config(
                &ws.documents,
                &active_ds.reference_tokens,
                Some(&active_ds.token_config),
            )
            .tokens;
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
                format!("Agente: Vincular token '{}'", token_name),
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
                "Agente: Excluir camadas".into(),
                vec![EditorOp::DeleteNodes { node_ids }],
            )
        }

        "undo_last_batch" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            if !ws.documents.iter().any(|d| d.id == doc_id) {
                return (format!("Document '{}' not found.", doc_id), false);
            }
            let WorkspaceState {
                documents, history, ..
            } = ws;
            match undo_in_workspace(documents, history, doc_id) {
                Ok(status) => {
                    crate::design_systems::shadcn_theme::reconcile_theme_history(ws, doc_id);
                    (json!({ "undone": true, "history": status }).to_string(), true)
                }
                Err(e) => (format!("Undo failed: {}", e), false),
            }
        }

        "save_fig_document" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let path = args.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let Some(idx) = ws.documents.iter().position(|d| d.id == doc_id) else {
                return (format!("Document '{}' not found.", doc_id), false);
            };
            if !Path::new(path)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("fig"))
            {
                return ("A .fig destination is required.".into(), false);
            }
            let Some(repo) = ws.target_repo_path.as_deref() else {
                return ("No target repository configured.".into(), false);
            };
            let archive = ws.raw_archives.get(doc_id);
            let (mutated, deleted) = ws
                .history
                .by_doc
                .get(doc_id)
                .map(|st| (st.mutated_node_ids.clone(), st.deleted_node_ids.clone()))
                .unwrap_or_default();
            let bytes = match serialize_document_to_fig_bytes(
                &ws.documents[idx],
                archive,
                &mutated,
                &deleted,
            ) {
                Ok(bytes) => bytes,
                Err(err) => return (format!("Failed to encode .fig: {err}"), false),
            };
            let dest = match crate::acp::files::write_scoped_bytes(repo, path, &bytes) {
                Ok(dest) => dest,
                Err(err) => return (format!("Failed to save .fig: {err}"), false),
            };
            let res = SaveFigResult {
                path: dest.to_string_lossy().into_owned(),
                bytes_written: bytes.len(),
                roundtrip_preserved: archive.is_some(),
            };
            let mut response = json!(res);
            if let Some(warning) = ws.mark_document_saved(idx, res.path) {
                response["warning"] = json!(warning);
            }
            (response.to_string(), true)
        }

        "create_component_set" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            let name = args
                .get("name")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            run_ai_ops(
                ws,
                doc_id,
                "Agente: Criar Component Set".into(),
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
                        "Agente: Trocar variante".into(),
                        "ai_mcp".into(),
                        None,
                        before,
                        after,
                        &[node_id.to_string()],
                        &[],
                    );
                    (
                        json!({ "switched": true, "nodeId": node_id, "variantProps": props })
                            .to_string(),
                        true,
                    )
                }
                Err(e) => (format!("Variant switch failed: {}", e), false),
            }
        }

        "set_variable_mode" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            let mode_id = args
                .get("modeId")
                .and_then(|v| v.as_str())
                .unwrap_or("dark");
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
                        format!("Agente: Modo {}", mode_id),
                        "ai_mcp".into(),
                        None,
                        before,
                        after,
                        &mutated,
                        &[],
                    );
                    (
                        json!({ "modeApplied": mode_id, "updatedNodes": mutated.len() })
                            .to_string(),
                        true,
                    )
                }
                Err(e) => (format!("Mode switch failed: {}", e), false),
            }
        }

        "set_collection_mode" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            let collection = args
                .get("collection")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let mode = args.get("mode").and_then(|v| v.as_str()).unwrap_or("");
            if collection.trim().is_empty() || mode.trim().is_empty() {
                return ("collection and mode are required".into(), false);
            }
            let Some(doc_idx) = ws.documents.iter().position(|d| d.id == doc_id) else {
                return (format!("Document '{}' not found.", doc_id), false);
            };
            let before = ws.documents[doc_idx].pages.clone();
            let docs_ro = ws.documents.clone();
            let active_ds = ws.active_ds().clone();
            match apply_collection_mode_to_node(
                &docs_ro,
                &mut ws.documents[doc_idx],
                node_id,
                collection,
                mode,
                Some(&active_ds),
            ) {
                Ok(mutated) => {
                    let after = ws.documents[doc_idx].pages.clone();
                    ws.history.get_or_create(doc_id).record(
                        format!("Agente: Modo {collection} → {mode}"),
                        "ai_mcp".into(),
                        None,
                        before,
                        after,
                        &mutated,
                        &[],
                    );
                    (
                        json!({
                            "collection": collection,
                            "modeApplied": mode,
                            "updatedNodes": mutated.len()
                        })
                        .to_string(),
                        true,
                    )
                }
                Err(e) => (format!("Collection mode switch failed: {}", e), false),
            }
        }

        "set_instance_properties" => {
            let doc_id = args.get("docId").and_then(|v| v.as_str()).unwrap_or("");
            let node_id = args.get("nodeId").and_then(|v| v.as_str()).unwrap_or("");
            let Some(props) = args.get("properties").and_then(|v| v.as_object()) else {
                return ("properties object is required".into(), false);
            };
            if props.is_empty() {
                return ("properties must contain at least one key".into(), false);
            }
            let Some(doc_idx) = ws.documents.iter().position(|d| d.id == doc_id) else {
                return (format!("Document '{}' not found.", doc_id), false);
            };
            let before = ws.documents[doc_idx].pages.clone();
            let mut staged = ws.documents.clone();
            let mut ordered: Vec<(&String, &Value)> = props.iter().collect();
            ordered.sort_by(|a, b| a.0.cmp(b.0));
            let mut mutated_ids = Vec::new();
            for (k, v) in ordered {
                match set_instance_property(&mut staged, doc_idx, node_id, k, v.clone()) {
                    Ok(ids) => mutated_ids.extend(ids),
                    Err(e) => return (format!("Property '{k}' failed: {e}"), false),
                }
            }
            crate::editor::layout::recompute_document_layouts(&mut staged[doc_idx]);
            let after = staged[doc_idx].pages.clone();
            ws.documents[doc_idx] = staged.remove(doc_idx);
            let mut seen = HashSet::new();
            mutated_ids.retain(|id| seen.insert(id.clone()));
            ws.history.get_or_create(doc_id).record(
                "Agente: Propriedades da instância".into(),
                "ai_mcp".into(),
                None,
                before,
                after,
                &mutated_ids,
                &[],
            );
            (
                json!({ "updated": true, "nodeId": node_id, "mutatedNodeIds": mutated_ids })
                    .to_string(),
                true,
            )
        }

        "apply_shadcn_theme" => {
            let mut input: ShadcnThemeInput = match serde_json::from_value(args.clone()) {
                Ok(v) => v,
                Err(e) => return (format!("Invalid theme input: {e}"), false),
            };
            // Design mode MCP must NEVER write files to the repository on disk.
            input.sync_to_code = false;
            match apply_theme_to_workspace_as(
                ws,
                &input,
                false,
                Some("Agente: Aplicar tema shadcn".into()),
                "ai_mcp",
            ) {
                Ok((preview, _)) => (
                    json!({
                        "applied": true,
                        "canvasOnly": true,
                        "preview": preview
                    })
                    .to_string(),
                    true,
                ),
                Err(e) => (format!("Theme application failed: {e}"), false),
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
    match commit_ai_ops(ws, doc_id, label, ops) {
        Ok(res) => (json!(res).to_string(), true),
        Err(error) => (error, false),
    }
}

fn commit_ai_ops(
    ws: &mut WorkspaceState,
    doc_id: &str,
    label: String,
    ops: Vec<EditorOp>,
) -> Result<TransactionResponse, String> {
    if !ws.documents.iter().any(|d| d.id == doc_id) {
        return Err(format!("Document '{doc_id}' not found."));
    }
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
    execute_in_workspace(documents, history, &req).map_err(|e| format!("Editor op failed: {e}"))
}

fn write_mcp(stdout: &mut io::Stdout, val: &Value) {
    if let Ok(line) = serde_json::to_string(val) {
        let _ = writeln!(stdout, "{}", line);
        let _ = stdout.flush();
    }
}

#[cfg(test)]
mod editor_tests {
    use super::*;

    #[test]
    fn test_mcp_write_tools_create_layout_and_undo() {
        let mut ws = WorkspaceState::initialize_with_sample();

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

        // 3. Insert a mapped DS component directly into Canvas via MCP
        let (btn_res_str, m_btn) = execute_mcp_tool_on_workspace(
            &mut ws,
            "insert_ds_component",
            &json!({
                "docId": doc_id,
                "parentId": root_frame_id,
                "componentName": "Button",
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
        let (_, m_undo) =
            execute_mcp_tool_on_workspace(&mut ws, "undo_last_batch", &json!({ "docId": doc_id }));
        assert!(m_undo);
        let doc_after = ws.documents.iter().find(|d| d.id == doc_id).unwrap();
        assert!(find_node(doc_after, &created_id).is_none());
    }
}
