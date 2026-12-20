//! Async Tokio Agent Client Protocol (ACP v1) JSON-RPC 2.0 Client over `stdio`.
//!
//! Spawns `devin acp` (or any ACP-compatible agent binary, or FigForge's built-in `--acp-mock-agent`)
//! as a child process, performs `initialize` -> `session/new` (attaching FigForge's embedded MCP
//! server), streams `session/update` notifications to the Tauri UI, and handles bidirectional
//! Agent -> Client requests (`session/request_permission`, `fs/read_text_file`, `fs/write_text_file`).

use crate::acp::protocol::{
    AcpHarnessConfig, AcpSessionInfo, AcpUiEvent, JsonRpcOutgoing, JsonRpcResponseOut,
    PermissionOption,
};
use crate::error::{AppError, AppResult};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{mpsc, oneshot};

pub type EventEmitter = Arc<dyn Fn(AcpUiEvent) + Send + Sync>;

struct ActiveAcpProcess {
    stdin_tx: mpsc::UnboundedSender<String>,
    pending_requests: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>,
    pending_permissions: Arc<Mutex<HashMap<String, oneshot::Sender<Option<String>>>>>,
    next_id: Arc<AtomicU64>,
    info: AcpSessionInfo,
    child: Arc<tokio::sync::Mutex<Child>>,
}

pub struct AcpClientManager {
    active: tokio::sync::Mutex<Option<ActiveAcpProcess>>,
}

impl Default for AcpClientManager {
    fn default() -> Self {
        Self {
            active: tokio::sync::Mutex::new(None),
        }
    }
}

impl AcpClientManager {
    pub async fn status(&self) -> AcpSessionInfo {
        let guard = self.active.lock().await;
        if let Some(proc_ref) = guard.as_ref() {
            proc_ref.info.clone()
        } else {
            AcpSessionInfo {
                connected: false,
                session_id: None,
                agent_name: None,
                agent_version: None,
                protocol_version: None,
                cwd: String::new(),
                is_mock: false,
                mcp_attached: false,
            }
        }
    }

    /// Connect to `devin acp` (or mock agent), run `initialize` + `session/new`, and return session info.
    pub async fn connect(
        &self,
        config: AcpHarnessConfig,
        cwd: PathBuf,
        mcp_snapshot_path: Option<PathBuf>,
        mcp_bridge: Option<(String, String)>,
        emitter: EventEmitter,
    ) -> AppResult<AcpSessionInfo> {
        self.disconnect().await;

        let current_exe = std::env::current_exe().map_err(|e| {
            AppError::Acp(format!("Cannot locate current executable path: {}", e))
        })?;

        let (program, args, is_mock) = if config.use_mock_agent {
            (
                current_exe.to_string_lossy().into_owned(),
                vec!["--acp-mock-agent".to_string()],
                true,
            )
        } else {
            let mut full_args = config.args.clone();
            if let Some(model) = &config.model {
                if !model.trim().is_empty() {
                    full_args.push("--model".into());
                    full_args.push(model.trim().to_string());
                }
            }
            if let Some(agent_type) = &config.agent_type {
                if !agent_type.trim().is_empty() {
                    full_args.push("--agent-type".into());
                    full_args.push(agent_type.trim().to_string());
                }
            }
            (config.binary.clone(), full_args, false)
        };

        let mut cmd = Command::new(&program);
        cmd.args(&args)
            .current_dir(&cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        for (k, v) in &config.env {
            if !k.trim().is_empty() {
                cmd.env(k, v);
            }
        }

        let mut child = cmd.spawn().map_err(|e| {
            AppError::Acp(format!(
                "Failed to spawn ACP harness '{} {}': {}. Tip: verify Devin CLI is installed or enable Mock ACP Harness in Settings.",
                program,
                args.join(" "),
                e
            ))
        })?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| AppError::Acp("Child process stdin unavailable".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| AppError::Acp("Child process stdout unavailable".into()))?;
        let stderr = child.stderr.take();

        let (stdin_tx, stdin_rx) = mpsc::unbounded_channel::<String>();
        let pending_requests: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let pending_permissions: Arc<Mutex<HashMap<String, oneshot::Sender<Option<String>>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let next_id = Arc::new(AtomicU64::new(1));

        // Spawn writer task
        let emitter_w = emitter.clone();
        tokio::spawn(async move {
            writer_loop(stdin, stdin_rx, emitter_w).await;
        });

        // Spawn stderr logger task
        if let Some(err_stream) = stderr {
            let emitter_e = emitter.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(err_stream).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    if !line.trim().is_empty() {
                        emitter_e(AcpUiEvent::RawWireLog {
                            direction: "stderr".into(),
                            payload: line,
                        });
                    }
                }
            });
        }

        // Spawn reader/dispatcher task
        let pr_clone = pending_requests.clone();
        let pp_clone = pending_permissions.clone();
        let tx_clone = stdin_tx.clone();
        let cwd_clone = cwd.clone();
        let emitter_r = emitter.clone();
        tokio::spawn(async move {
            reader_loop(stdout, pr_clone, pp_clone, tx_clone, cwd_clone, emitter_r).await;
        });

        // 1. Handshake: `initialize`
        let init_res = send_rpc(
            &stdin_tx,
            &pending_requests,
            &next_id,
            "initialize",
            json!({
                "protocolVersion": 1,
                "clientCapabilities": {
                    "fs": {
                        "readTextFile": true,
                        "writeTextFile": true
                    },
                    "terminal": false
                },
                "clientInfo": {
                    "name": "figforge-studio",
                    "title": "FigForge Studio",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
        )
        .await?;

        let agent_name = init_res
            .get("agentInfo")
            .and_then(|a| a.get("name"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| Some(program.clone()));
        let agent_version = init_res
            .get("agentInfo")
            .and_then(|a| a.get("version"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let protocol_version = init_res.get("protocolVersion").and_then(|v| v.as_u64());

        // 2. Build embedded MCP server definition for `session/new.mcpServers`
        let mut mcp_servers = Vec::new();
        let mut mcp_attached = false;
        if config.attach_mcp_server {
            if let Some(snap_path) = mcp_snapshot_path {
                let mut mcp_args = vec![
                    "--mcp-server".to_string(),
                    "--snapshot".to_string(),
                    snap_path.to_string_lossy().into_owned(),
                ];
                if let Some((addr, token)) = mcp_bridge {
                    mcp_args.push("--bridge-addr".into());
                    mcp_args.push(addr);
                    mcp_args.push("--bridge-token".into());
                    mcp_args.push(token);
                }
                mcp_servers.push(json!({
                    "name": "figforge-design-studio",
                    "command": current_exe.to_string_lossy(),
                    "args": mcp_args,
                    "env": []
                }));
                mcp_attached = true;
            }
        }

        // 3. Create ACP session: `session/new`
        let session_res = send_rpc(
            &stdin_tx,
            &pending_requests,
            &next_id,
            "session/new",
            json!({
                "cwd": cwd.to_string_lossy(),
                "mcpServers": mcp_servers
            }),
        )
        .await?;

        let session_id = session_res
            .get("sessionId")
            .and_then(|v| v.as_str())
            .ok_or_else(|| AppError::Acp("Agent session/new response missing 'sessionId'".into()))?
            .to_string();

        let info = AcpSessionInfo {
            connected: true,
            session_id: Some(session_id),
            agent_name,
            agent_version,
            protocol_version,
            cwd: cwd.to_string_lossy().into_owned(),
            is_mock,
            mcp_attached,
        };

        emitter(AcpUiEvent::Connected { info: info.clone() });

        let mut guard = self.active.lock().await;
        *guard = Some(ActiveAcpProcess {
            stdin_tx,
            pending_requests,
            pending_permissions,
            next_id,
            info: info.clone(),
            child: Arc::new(tokio::sync::Mutex::new(child)),
        });

        Ok(info)
    }

    /// Send a `session/prompt` turn to the active ACP session.
    pub async fn send_prompt(&self, prompt_text: String, emitter: EventEmitter) -> AppResult<Value> {
        let (stdin_tx, pending_requests, next_id, session_id) = {
            let guard = self.active.lock().await;
            let active = guard
                .as_ref()
                .ok_or_else(|| AppError::Acp("No active ACP session. Connect to Devin CLI first.".into()))?;
            let sid = active
                .info
                .session_id
                .clone()
                .ok_or_else(|| AppError::Acp("Missing active ACP session ID".into()))?;
            (
                active.stdin_tx.clone(),
                active.pending_requests.clone(),
                active.next_id.clone(),
                sid,
            )
        };

        let result = send_rpc(
            &stdin_tx,
            &pending_requests,
            &next_id,
            "session/prompt",
            json!({
                "sessionId": session_id,
                "prompt": [
                    {
                        "type": "text",
                        "text": prompt_text
                    }
                ]
            }),
        )
        .await?;

        let stop_reason = result
            .get("stopReason")
            .and_then(|v| v.as_str())
            .unwrap_or("end_turn")
            .to_string();
        emitter(AcpUiEvent::TurnCompleted {
            session_id,
            stop_reason,
        });

        Ok(result)
    }

    /// Send a `session/cancel` notification for an in-flight turn.
    pub async fn cancel_turn(&self) -> AppResult<()> {
        let guard = self.active.lock().await;
        let active = guard
            .as_ref()
            .ok_or_else(|| AppError::Acp("No active ACP session".into()))?;
        let sid = active.info.session_id.clone().unwrap_or_default();
        let notif = JsonRpcOutgoing {
            jsonrpc: "2.0",
            id: None,
            method: "session/cancel".into(),
            params: Some(json!({ "sessionId": sid })),
        };
        let line = serde_json::to_string(&notif)?;
        let _ = active.stdin_tx.send(line);
        Ok(())
    }

    /// Resolve a pending `session/request_permission` prompt from the user UI.
    pub async fn respond_permission(
        &self,
        request_id: &str,
        selected_option_id: Option<String>,
    ) -> AppResult<()> {
        let guard = self.active.lock().await;
        let active = guard
            .as_ref()
            .ok_or_else(|| AppError::Acp("No active ACP session".into()))?;
        let tx = active.pending_permissions.lock().remove(request_id);
        if let Some(sender) = tx {
            let _ = sender.send(selected_option_id);
            Ok(())
        } else {
            Err(AppError::NotFound(format!(
                "No pending permission request with id '{}'",
                request_id
            )))
        }
    }

    pub async fn disconnect(&self) {
        let prev = self.active.lock().await.take();
        if let Some(active) = prev {
            let mut child = active.child.lock().await;
            let _ = child.kill().await;
        }
    }
}

async fn send_rpc(
    stdin_tx: &mpsc::UnboundedSender<String>,
    pending: &Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>,
    next_id: &Arc<AtomicU64>,
    method: &str,
    params: Value,
) -> AppResult<Value> {
    let id = next_id.fetch_add(1, Ordering::SeqCst);
    let (tx, rx) = oneshot::channel();
    pending.lock().insert(id, tx);

    let msg = JsonRpcOutgoing {
        jsonrpc: "2.0",
        id: Some(Value::from(id)),
        method: method.to_string(),
        params: Some(params),
    };
    let line = serde_json::to_string(&msg)?;
    stdin_tx
        .send(line)
        .map_err(|_| AppError::Acp("ACP process stdin channel closed".into()))?;

    let resp = rx
        .await
        .map_err(|_| AppError::Acp(format!("ACP agent disconnected before answering '{}'", method)))?;
    resp.map_err(AppError::Acp)
}

async fn writer_loop(
    mut stdin: ChildStdin,
    mut rx: mpsc::UnboundedReceiver<String>,
    emitter: EventEmitter,
) {
    while let Some(line) = rx.recv().await {
        emitter(AcpUiEvent::RawWireLog {
            direction: "client->agent".into(),
            payload: line.clone(),
        });
        if stdin.write_all(line.as_bytes()).await.is_err() {
            break;
        }
        if stdin.write_all(b"\n").await.is_err() {
            break;
        }
        let _ = stdin.flush().await;
    }
}

async fn reader_loop(
    stdout: tokio::process::ChildStdout,
    pending_requests: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, String>>>>>,
    pending_permissions: Arc<Mutex<HashMap<String, oneshot::Sender<Option<String>>>>>,
    stdin_tx: mpsc::UnboundedSender<String>,
    cwd: PathBuf,
    emitter: EventEmitter,
) {
    let mut lines = BufReader::new(stdout).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        emitter(AcpUiEvent::RawWireLog {
            direction: "agent->client".into(),
            payload: trimmed.to_string(),
        });

        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };

        let has_method = val.get("method").and_then(|v| v.as_str()).is_some();
        let id = val.get("id").cloned();

        if !has_method {
            // Response to a Client -> Agent request
            if let Some(num_id) = id.as_ref().and_then(|v| v.as_u64()) {
                if let Some(sender) = pending_requests.lock().remove(&num_id) {
                    if let Some(err) = val.get("error") {
                        let msg = err
                            .get("message")
                            .and_then(|m| m.as_str())
                            .unwrap_or("Unknown JSON-RPC error")
                            .to_string();
                        let _ = sender.send(Err(msg));
                    } else {
                        let _ = sender.send(Ok(val.get("result").cloned().unwrap_or(Value::Null)));
                    }
                }
            }
            continue;
        }

        let method = val["method"].as_str().unwrap_or("");
        let params = val.get("params").cloned().unwrap_or(Value::Null);

        if id.is_none() {
            // Notification from Agent -> Client (e.g., `session/update`)
            if method == "session/update" {
                handle_session_update(&params, &emitter);
            }
        } else if let Some(req_id) = id {
            // Bidirectional Request from Agent -> Client!
            let tx_resp = stdin_tx.clone();
            let pp = pending_permissions.clone();
            let cwd_ref = cwd.clone();
            let emit = emitter.clone();
            let method_owned = method.to_string();
            tokio::spawn(async move {
                handle_agent_request(req_id, &method_owned, params, tx_resp, pp, cwd_ref, emit).await;
            });
        }
    }

    emitter(AcpUiEvent::Disconnected {
        reason: "ACP agent stdout stream closed".into(),
    });
}

fn handle_session_update(params: &Value, emitter: &EventEmitter) {
    let session_id = params
        .get("sessionId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let update = params.get("update").unwrap_or(params);
    let update_type = update
        .get("sessionUpdate")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown")
        .to_string();

    let text = update
        .get("content")
        .and_then(|c| c.get("text"))
        .and_then(|t| t.as_str())
        .map(|s| s.to_string())
        .or_else(|| {
            update
                .get("entries")
                .and_then(|e| serde_json::to_string(e).ok())
        });

    let tool_call_id = update
        .get("toolCallId")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let tool_title = update
        .get("title")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let tool_status = update
        .get("status")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());

    emitter(AcpUiEvent::SessionUpdate {
        session_id,
        update_type,
        text,
        tool_call_id,
        tool_title,
        tool_status,
        raw: update.clone(),
    });
}

async fn handle_agent_request(
    req_id: Value,
    method: &str,
    params: Value,
    stdin_tx: mpsc::UnboundedSender<String>,
    pending_permissions: Arc<Mutex<HashMap<String, oneshot::Sender<Option<String>>>>>,
    cwd: PathBuf,
    emitter: EventEmitter,
) {
    let response = match method {
        "session/request_permission" => {
            let perm_key = format!("perm-{}", req_id);
            let session_id = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let tool_call = params.get("toolCall").unwrap_or(&Value::Null);
            let tool_call_id = tool_call
                .get("toolCallId")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let title = tool_call
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or("Agent tool execution")
                .to_string();
            let description = tool_call
                .get("rawInput")
                .map(|v| serde_json::to_string_pretty(v).unwrap_or_default());

            let options: Vec<PermissionOption> = params
                .get("options")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|o| {
                            Some(PermissionOption {
                                option_id: o.get("optionId")?.as_str()?.to_string(),
                                name: o.get("name")?.as_str()?.to_string(),
                                kind: o.get("kind")?.as_str()?.to_string(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_else(|| {
                    vec![
                        PermissionOption {
                            option_id: "allow-once".into(),
                            name: "Allow Once".into(),
                            kind: "allow_once".into(),
                        },
                        PermissionOption {
                            option_id: "reject-once".into(),
                            name: "Reject".into(),
                            kind: "reject_once".into(),
                        },
                    ]
                });

            let (tx, rx) = oneshot::channel();
            pending_permissions.lock().insert(perm_key.clone(), tx);

            emitter(AcpUiEvent::PermissionRequest {
                request_id: perm_key,
                session_id,
                tool_call_id,
                title,
                description,
                options,
            });

            match rx.await.ok().flatten() {
                Some(option_id) => JsonRpcResponseOut {
                    jsonrpc: "2.0",
                    id: req_id,
                    result: Some(json!({
                        "outcome": {
                            "outcome": "selected",
                            "optionId": option_id
                        }
                    })),
                    error: None,
                },
                None => JsonRpcResponseOut {
                    jsonrpc: "2.0",
                    id: req_id,
                    result: Some(json!({
                        "outcome": {
                            "outcome": "cancelled"
                        }
                    })),
                    error: None,
                },
            }
        }
        "fs/read_text_file" => {
            let path_str = params.get("path").and_then(|v| v.as_str()).unwrap_or("");
            match resolve_scoped_path(&cwd, path_str).and_then(|p| {
                std::fs::read_to_string(&p).map_err(|e| format!("Read failed: {}", e))
            }) {
                Ok(content) => JsonRpcResponseOut {
                    jsonrpc: "2.0",
                    id: req_id,
                    result: Some(json!({ "content": content })),
                    error: None,
                },
                Err(msg) => JsonRpcResponseOut {
                    jsonrpc: "2.0",
                    id: req_id,
                    result: None,
                    error: Some(json!({ "code": -32000, "message": msg })),
                },
            }
        }
        "fs/write_text_file" => {
            let path_str = params.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let content = params.get("content").and_then(|v| v.as_str()).unwrap_or("");
            match resolve_scoped_path(&cwd, path_str).and_then(|p| {
                if let Some(parent) = p.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("Failed creating parent directory: {}", e))?;
                }
                std::fs::write(&p, content).map_err(|e| format!("Write failed: {}", e))?;
                Ok(p)
            }) {
                Ok(written_path) => {
                    emitter(AcpUiEvent::FileWritten {
                        path: written_path.to_string_lossy().into_owned(),
                        bytes: content.len(),
                    });
                    JsonRpcResponseOut {
                        jsonrpc: "2.0",
                        id: req_id,
                        result: Some(json!({})),
                        error: None,
                    }
                }
                Err(msg) => JsonRpcResponseOut {
                    jsonrpc: "2.0",
                    id: req_id,
                    result: None,
                    error: Some(json!({ "code": -32000, "message": msg })),
                },
            }
        }
        other => JsonRpcResponseOut {
            jsonrpc: "2.0",
            id: req_id,
            result: None,
            error: Some(json!({
                "code": -32601,
                "message": format!("Unsupported client method '{}'", other)
            })),
        },
    };

    if let Ok(line) = serde_json::to_string(&response) {
        let _ = stdin_tx.send(line);
    }
}

/// Ensure agent filesystem operations stay safely within the configured workspace `cwd`.
fn resolve_scoped_path(cwd: &Path, requested: &str) -> Result<PathBuf, String> {
    if requested.trim().is_empty() {
        return Err("Empty path".into());
    }
    let root = cwd
        .canonicalize()
        .map_err(|e| format!("Invalid workspace cwd: {}", e))?;
    let candidate = if Path::new(requested).is_absolute() {
        PathBuf::from(requested)
    } else {
        root.join(requested)
    };

    // Normalize lexical components to prevent `..` escapes even if file does not exist yet
    let mut normalized = PathBuf::new();
    for comp in candidate.components() {
        match comp {
            std::path::Component::ParentDir => {
                normalized.pop();
            }
            std::path::Component::CurDir => {}
            other => normalized.push(other),
        }
    }

    if !normalized.starts_with(&root) {
        return Err(format!(
            "Security block: path '{}' is outside target repository '{}'",
            requested,
            root.display()
        ));
    }
    Ok(normalized)
}
