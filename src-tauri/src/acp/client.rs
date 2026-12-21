//! Async Tokio Agent Client Protocol (ACP v1) JSON-RPC 2.0 Client over `stdio`.
//!
//! Spawns `devin acp` (or any ACP-compatible agent binary, or Camadigo's built-in `--acp-mock-agent`)
//! as a child process, performs `initialize` -> `session/new` (attaching Camadigo's embedded MCP
//! server), streams `session/update` notifications to the Tauri UI, and handles bidirectional
//! Agent -> Client requests (`session/request_permission`, `fs/read_text_file`, `fs/write_text_file`).

use crate::acp::protocol::{
    AcpHarnessConfig, AcpSessionInfo, AcpUiEvent, JsonRpcOutgoing, JsonRpcResponseOut,
    PermissionOption,
};
use crate::error::{AppError, AppResult};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Weak};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{mpsc, oneshot};

pub type EventEmitter = Arc<dyn Fn(AcpUiEvent) + Send + Sync>;

use super::details::{Change, SessionDetails};
use super::files::read_scoped_file;
pub(crate) use super::files::write_scoped_file;

#[derive(Default)]
struct ToolCall {
    title: Option<String>,
    status: String,
}

#[derive(Default)]
struct Turn {
    cancelled: bool,
    design_only: bool,
    files: BTreeSet<String>,
    tools: HashMap<String, ToolCall>,
}

impl Turn {
    fn record(&mut self, update: &Value) {
        let Some(id) = update["toolCallId"].as_str() else {
            return;
        };
        let call = self.tools.entry(id.to_owned()).or_default();
        if let Some(status) = update["status"].as_str() {
            call.status = status.to_owned();
        }
        if let Some(title) = update["title"].as_str().filter(|t| !t.trim().is_empty()) {
            call.title = Some(title.to_owned());
        }
    }

    // Devin may send only the call ID when requesting permission, even for
    // multiple concurrent calls. Never guess from the most recent tool.
    fn permission_title<'a>(&'a self, tool: &'a Value) -> Option<&'a str> {
        tool["title"]
            .as_str()
            .filter(|t| !t.trim().is_empty())
            .or_else(|| {
                self.tools
                    .get(tool["toolCallId"].as_str()?)?
                    .title
                    .as_deref()
            })
    }

    fn summary(&self) -> Value {
        json!({
            "filesWritten": self.files,
            "completedTools": self.tools.values().filter(|call| call.status == "completed").count(),
            "failedTools": self.tools.values().filter(|call| call.status == "failed").count()
        })
    }
}

struct Permission {
    rpc_id: Value,
    options: Vec<PermissionOption>,
}

#[derive(Default)]
struct State {
    child: Option<Child>,
    info: AcpSessionInfo,
    next_id: u64,
    // Devin sends commands and activated plugins before session/new resolves.
    early_updates: Vec<(String, Change)>,
    // A single foreground turn is valid in ACP v1. Handshakes are also sequential.
    pending: Option<oneshot::Sender<AppResult<Value>>>,
    permissions: HashMap<String, Permission>,
    turn: Option<Turn>,
}

struct Connection {
    state: Mutex<State>,
    cwd: PathBuf,
    stdin_tx: mpsc::UnboundedSender<String>,
    emit: EventEmitter,
}

#[derive(Default)]
pub struct AcpClientManager {
    active: Mutex<Option<Arc<Connection>>>,
}

impl AcpClientManager {
    fn connection(&self) -> AppResult<Arc<Connection>> {
        self.active
            .lock()
            .clone()
            .ok_or_else(|| AppError::Acp("Connect to an ACP agent first".into()))
    }

    pub async fn status(&self) -> AcpSessionInfo {
        self.active
            .lock()
            .as_ref()
            .map(|c| c.state.lock().info.clone())
            .unwrap_or_default()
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
        let cwd = cwd.canonicalize()?;

        let current_exe = std::env::current_exe()
            .map_err(|e| AppError::Acp(format!("Cannot locate current executable path: {}", e)))?;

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
                "Failed to spawn ACP harness '{}': {}. Tip: verify Devin CLI is installed or enable Mock ACP Harness in Settings.",
                program,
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

        let (stdin_tx, stdin_rx) = mpsc::unbounded_channel();
        let connection = Arc::new(Connection {
            state: Mutex::new(State {
                child: Some(child),
                ..State::default()
            }),
            stdin_tx,
            cwd,
            emit: emitter,
        });
        {
            let mut active = self.active.lock();
            if let Some(old) = active.replace(connection.clone()) {
                old.close("ACP connection replaced");
            }
        }

        // Weak references keep the child tied to the manager's lifetime, even on EOF.
        tokio::spawn(writer_loop(stdin, stdin_rx, Arc::downgrade(&connection)));
        tokio::spawn(reader_loop(stdout, Arc::downgrade(&connection)));
        if let Some(mut stream) = stderr {
            // CLI stderr can include environment values, prompts and server tokens.
            tokio::spawn(async move {
                let _ = tokio::io::copy(&mut stream, &mut tokio::io::sink()).await;
            });
        }

        let init = connection.initialize(
            &program,
            current_exe,
            is_mock,
            config.attach_mcp_server,
            mcp_snapshot_path,
            mcp_bridge,
        );
        match tokio::time::timeout(Duration::from_secs(45), init).await {
            Ok(Ok(info)) => Ok(info),
            Ok(Err(error)) => {
                connection.close("ACP handshake failed");
                Err(error)
            }
            Err(_) => {
                connection.close("ACP handshake timed out");
                Err(AppError::Acp(
                    "ACP handshake timed out. Check the CLI and authentication.".into(),
                ))
            }
        }
    }

    pub async fn send_prompt(
        &self,
        prompt_text: String,
        emitter: EventEmitter,
    ) -> AppResult<Value> {
        let conn = self.connection()?;
        let session_id = conn
            .state
            .lock()
            .info
            .session_id
            .clone()
            .ok_or_else(|| AppError::Acp("No active ACP session".into()))?;
        let result = conn
            .rpc(
                "session/prompt",
                json!({
                    "sessionId":session_id, "prompt":[{"type":"text","text":prompt_text}]
                }),
            )
            .await?;
        let stop_reason = result["stopReason"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AppError::Acp("Missing stopReason in ACP response".into()))?;
        emitter(AcpUiEvent::TurnCompleted {
            session_id,
            stop_reason: stop_reason.into(),
        });
        Ok(result)
    }

    pub async fn cancel_turn(&self) -> AppResult<()> {
        let conn = self.connection()?;
        let mut state = conn.state.lock();
        let Some(turn) = &mut state.turn else {
            return Ok(());
        };
        if turn.cancelled {
            return Ok(());
        }
        turn.cancelled = true;
        conn.send(&json!({"jsonrpc":"2.0","method":"session/cancel",
            "params":{"sessionId":state.info.session_id}}))?;
        conn.dismiss_permissions(&mut state);
        let id = state.next_id;
        let weak = Arc::downgrade(&conn);
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(10)).await;
            if let Some(conn) = weak.upgrade() {
                let mut state = conn.state.lock();
                if state.next_id == id && state.turn.is_some() {
                    conn.close_locked(&mut state, "Agent did not acknowledge cancellation");
                }
            }
        });
        Ok(())
    }

    pub async fn respond_permission(
        &self,
        request_id: &str,
        selected_option_id: Option<String>,
    ) -> AppResult<()> {
        let conn = self.connection()?;
        let mut state = conn.state.lock();
        let permission = state
            .permissions
            .get(request_id)
            .ok_or_else(|| AppError::NotFound("Permission request expired".into()))?;
        if let Some(id) = &selected_option_id {
            if !permission.options.iter().any(|o| o.option_id == *id) {
                return Err(AppError::InvalidInput("Unknown permission option".into()));
            }
        }
        conn.permission_response(&permission.rpc_id, selected_option_id)?;
        state.permissions.remove(request_id);
        Ok(())
    }

    pub async fn disconnect(&self) {
        if let Some(conn) = self.active.lock().take() {
            conn.close("ACP session closed");
        }
    }
}

impl Connection {
    async fn initialize(
        &self,
        program: &str,
        current_exe: PathBuf,
        is_mock: bool,
        attach_mcp_server: bool,
        mcp_snapshot_path: Option<PathBuf>,
        mcp_bridge: Option<(String, String)>,
    ) -> AppResult<AcpSessionInfo> {
        // 1. Handshake: `initialize`
        let init_res = self
            .rpc(
                "initialize",
                json!({
                    "protocolVersion": 1,
                    "clientCapabilities": {
                        "fs": {
                            "readTextFile": true,
                            "writeTextFile": true
                        },
                        "terminal": false,
                        "session": {"configOptions":{"boolean":{}}}
                    },
                    "clientInfo": {
                        "name": "camadigo",
                        "title": "Camadigo",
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
            .or_else(|| Some(program.to_string()));
        let agent_version = init_res
            .get("agentInfo")
            .and_then(|a| a.get("version"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let protocol_version = init_res.get("protocolVersion").and_then(|v| v.as_u64());

        if protocol_version != Some(1) {
            return Err(AppError::Acp("Expected ACP protocol version 1".into()));
        }

        // 2. Build embedded MCP server definition for `session/new.mcpServers`
        let mut mcp_servers = Vec::new();
        let mcp_live = attach_mcp_server && mcp_bridge.is_some();
        if attach_mcp_server {
            let mut args = vec!["--mcp-server".to_string()];
            let mut env = Vec::new();
            if let Some((addr, token)) = mcp_bridge {
                args.extend(["--bridge-addr".into(), addr]);
                env.push(json!({"name":super::BRIDGE_TOKEN_ENV, "value":token}));
            } else if let Some(path) = mcp_snapshot_path {
                args.extend(["--snapshot".into(), path.to_string_lossy().into_owned()]);
            } else {
                return Err(AppError::Acp(
                    "Missing MCP bridge or workspace snapshot".into(),
                ));
            }
            mcp_servers.push(json!({
                "name":"figforge-design-studio",
                "command":current_exe.to_string_lossy(),
                "args":args,
                "env":env,
            }));
        }

        // 3. Create ACP session: `session/new`
        let session_res = self
            .rpc(
                "session/new",
                json!({
                    "cwd": self.cwd.to_string_lossy(),
                    "mcpServers": mcp_servers
                }),
            )
            .await?;

        let session_id = session_res
            .get("sessionId")
            .and_then(|v| v.as_str())
            .filter(|id| !id.is_empty())
            .ok_or_else(|| AppError::Acp("Agent session/new response missing 'sessionId'".into()))?
            .to_string();

        let mut details = SessionDetails::new(&init_res, &session_res);
        if attach_mcp_server {
            details.mcp_tools = crate::mcp_server::session_tool_names(mcp_live);
        }
        let mut info = AcpSessionInfo {
            details: Box::new(details),
            connected: true,
            session_id: Some(session_id),
            agent_name,
            agent_version,
            protocol_version,
            cwd: self.cwd.to_string_lossy().into_owned(),
            is_mock,
            mcp_attached: attach_mcp_server,
            mcp_live,
        };

        let mut state = self.state.lock();
        if state.child.is_none() {
            return Err(AppError::Acp(
                "ACP session closed during initialization".into(),
            ));
        }
        for (session, change) in state.early_updates.drain(..) {
            if Some(&session) == info.session_id.as_ref() {
                info.details.apply(change);
            }
        }
        state.info = info.clone();
        (self.emit)(AcpUiEvent::Connected { info: info.clone() });
        Ok(info)
    }

    fn close(&self, reason: &str) {
        self.close_locked(&mut self.state.lock(), reason);
    }

    fn close_locked(&self, state: &mut State, reason: &str) {
        // Child is kill_on_drop. Close only once, so a stale reader cannot disconnect
        // a new session after a reconnect.
        if state.child.take().is_none() {
            return;
        }
        if let Some(tx) = state.pending.take() {
            let _ = tx.send(Err(AppError::Acp(reason.into())));
        }
        state.permissions.clear();
        state.turn = None;
        if state.info.connected {
            state.info = AcpSessionInfo::default();
            (self.emit)(AcpUiEvent::Disconnected {
                reason: reason.into(),
            });
        }
    }

    fn send(&self, msg: &impl serde::Serialize) -> AppResult<()> {
        self.stdin_tx
            .send(serde_json::to_string(msg)?)
            .map_err(|_| AppError::Acp("ACP process stdin closed".into()))
    }

    async fn rpc(&self, method: &str, params: Value) -> AppResult<Value> {
        let (tx, rx) = oneshot::channel();
        {
            let mut state = self.state.lock();
            if state.child.is_none() {
                return Err(AppError::Acp("ACP agent disconnected".into()));
            }
            if state.pending.is_some() {
                return Err(AppError::Acp(
                    "Another ACP request is already in progress".into(),
                ));
            }
            state.next_id += 1;
            let design_only = params["prompt"][0]["text"]
                .as_str()
                .is_some_and(|text| text.starts_with(super::DESIGN_PREFIX));
            self.send(&JsonRpcOutgoing {
                jsonrpc: "2.0",
                id: Some(state.next_id.into()),
                method: method.into(),
                params: Some(params),
            })?;
            if method == "session/prompt" {
                state.turn = Some(Turn {
                    design_only,
                    ..Default::default()
                });
            }
            state.pending = Some(tx);
            // Never copy prompt contents or MCP credentials into the wire inspector.
            (self.emit)(AcpUiEvent::RawWireLog {
                direction: "client->agent".into(),
                payload: format!("#{} {}", state.next_id, method),
            });
        }
        rx.await
            .map_err(|_| AppError::Acp("ACP request interrupted".into()))?
    }

    fn on_response(&self, state: &mut State, msg: Value) {
        if msg["id"].as_u64() != Some(state.next_id) {
            return;
        }
        let Some(tx) = state.pending.take() else {
            return;
        };
        self.dismiss_permissions(state);
        let turn = state.turn.take();
        let response = if let Some(error) = msg.get("error") {
            let message = error["message"].as_str().unwrap_or("Unknown ACP error");
            let hint = if error["code"] == -32000 && message.to_lowercase().contains("auth") {
                " Check Devin CLI authentication."
            } else {
                ""
            };
            Err(AppError::Acp(format!("{message}{hint}")))
        } else if msg["result"].is_object() {
            let mut result = msg["result"].clone();
            if let Some(turn) = turn {
                if turn.cancelled {
                    result["stopReason"] = json!("cancelled");
                }
                result["figforge"] = turn.summary();
            }
            Ok(result)
        } else {
            Err(AppError::Acp("Invalid ACP response".into()))
        };
        (self.emit)(AcpUiEvent::RawWireLog {
            direction: "agent->client".into(),
            payload: format!(
                "#{} {}",
                state.next_id,
                if response.is_ok() { "result" } else { "error" }
            ),
        });
        let _ = tx.send(response);
    }

    fn dismiss_permissions(&self, state: &mut State) {
        for (_, permission) in state.permissions.drain() {
            let _ = self.permission_response(&permission.rpc_id, None);
        }
    }

    fn permission_response(&self, id: &Value, selected: Option<String>) -> AppResult<()> {
        let outcome = match selected {
            Some(option) => json!({"outcome":"selected","optionId":option}),
            None => json!({"outcome":"cancelled"}),
        };
        self.send(&json!({"jsonrpc":"2.0", "id":id, "result":{"outcome":outcome}}))
    }

    fn request_permission(&self, state: &mut State, id: Value, params: &Value) {
        let options: Vec<PermissionOption> =
            serde_json::from_value(params["options"].clone()).unwrap_or_default();
        if options.is_empty() {
            let _ = self.permission_response(&id, None);
            return;
        }
        let key = uuid::Uuid::new_v4().to_string();
        let tool = &params["toolCall"];
        state.permissions.insert(
            key.clone(),
            Permission {
                rpc_id: id,
                options: options.clone(),
            },
        );
        (self.emit)(AcpUiEvent::PermissionRequest {
            request_id: key,
            session_id: state.info.session_id.clone().unwrap_or_default(),
            tool_call_id: tool["toolCallId"].as_str().map(str::to_owned),
            title: state
                .turn
                .as_ref()
                .and_then(|turn| turn.permission_title(tool))
                .unwrap_or("Execução de ferramenta do agente")
                .into(),
            description: tool
                .get("rawInput")
                .map(|input| serde_json::to_string_pretty(input).unwrap_or_default()),
            options,
        });
    }

    fn handle_message(&self, msg: Value) {
        let mut state = self.state.lock();
        if state.child.is_none() {
            return;
        }
        let Some(method) = msg["method"].as_str() else {
            self.on_response(&mut state, msg);
            return;
        };
        let params = &msg["params"];
        let valid_session = state.info.connected
            && params["sessionId"].as_str() == state.info.session_id.as_deref();
        let Some(id) = msg.get("id").cloned() else {
            if method != "session/update" {
                return;
            }
            let update = &params["update"];
            let Some(session) = params["sessionId"].as_str() else {
                return;
            };
            if !state.info.connected {
                if state.early_updates.len() < 64 {
                    if let Some(change) = Change::parse(update) {
                        state.early_updates.push((session.to_owned(), change));
                    }
                }
            } else if valid_session {
                if let Some(change) = Change::parse(update) {
                    state.info.details.apply(change);
                    (self.emit)(AcpUiEvent::SessionChanged {
                        info: state.info.clone(),
                    });
                    return;
                }
                // Do not pass unknown metadata through the turn event channel.
                if !matches!(
                    update["sessionUpdate"].as_str(),
                    Some("tool_call" | "tool_call_update" | "plan" | "agent_message_chunk")
                ) {
                    return;
                }
                if let Some(turn) = &mut state.turn {
                    turn.record(&params["update"]);
                }
                handle_session_update(params, &self.emit);
            }
            return;
        };

        let in_turn = valid_session && state.turn.as_ref().is_some_and(|turn| !turn.cancelled);
        if method == "session/request_permission" {
            if in_turn {
                self.request_permission(&mut state, id, params);
            } else {
                let _ = self.permission_response(&id, None);
            }
            return;
        }

        let result = match method {
            "fs/read_text_file" | "fs/write_text_file" if !in_turn => {
                Err("No matching active session".to_string())
            }
            "fs/read_text_file" => {
                read_scoped_file(&self.cwd, params).map(|content| json!({"content":content}))
            }
            "fs/write_text_file" if state.turn.as_ref().is_some_and(|turn| turn.design_only) => {
                Err("Design turns can only edit the canvas via MCP".into())
            }
            "fs/write_text_file" => match (params["path"].as_str(), params["content"].as_str()) {
                (Some(path), Some(content)) => {
                    write_scoped_file(&self.cwd, path, content).map(|file| {
                        let path = file.to_string_lossy().into_owned();
                        if let Some(turn) = state.turn.as_mut() {
                            turn.files.insert(path.clone());
                        }
                        (self.emit)(AcpUiEvent::FileWritten {
                            path,
                            bytes: content.len(),
                        });
                        json!({})
                    })
                }
                _ => Err("Missing path or content".into()),
            },
            _ => {
                let _ = self.send(&json!({"jsonrpc":"2.0","id":id,
                    "error":{"code":-32601, "message":"Unsupported ACP client method"}}));
                return;
            }
        };
        let (result, error) = match result {
            Ok(val) => (Some(val), None),
            Err(message) => (None, Some(json!({"code":-32000,"message":message}))),
        };
        let _ = self.send(&JsonRpcResponseOut {
            jsonrpc: "2.0",
            id,
            result,
            error,
        });
    }
}

async fn writer_loop(
    mut stdin: ChildStdin,
    mut rx: mpsc::UnboundedReceiver<String>,
    conn: Weak<Connection>,
) {
    while let Some(mut line) = rx.recv().await {
        line.push('\n');
        if stdin.write_all(line.as_bytes()).await.is_err() || stdin.flush().await.is_err() {
            if let Some(conn) = conn.upgrade() {
                conn.close("Failed to send ACP request");
            }
            return;
        }
    }
}

async fn reader_loop(stdout: tokio::process::ChildStdout, conn: Weak<Connection>) {
    let mut lines = BufReader::new(stdout).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let Some(conn) = conn.upgrade() else { return };
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if matches!(
            msg["method"].as_str(),
            Some("fs/read_text_file" | "fs/write_text_file")
        ) {
            // Serialize file callbacks with updates, without blocking the async executor.
            let _ = tokio::task::spawn_blocking(move || conn.handle_message(msg)).await;
        } else {
            conn.handle_message(msg);
        }
    }
    if let Some(conn) = conn.upgrade() {
        conn.close("ACP agent closed stdout. Check CLI arguments and authentication.");
    }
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

    let raw = if update_type == "plan" {
        json!({"entries": update["entries"]})
    } else {
        json!({})
    };
    emitter(AcpUiEvent::SessionUpdate {
        session_id,
        update_type,
        text,
        tool_call_id,
        tool_title,
        tool_status,
        raw,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissions_match_their_own_call_even_after_interleaved_updates() {
        let mut turn = Turn::default();
        turn.record(&json!({"toolCallId":"a","title":"List frames"}));
        turn.record(&json!({"toolCallId":"b","title":"Compose frame"}));
        turn.record(&json!({"toolCallId":"a","status":"in_progress"}));
        assert_eq!(
            turn.permission_title(&json!({"toolCallId":"a"})),
            Some("List frames")
        );
        assert_eq!(
            turn.permission_title(&json!({"toolCallId":"b","title":" " })),
            Some("Compose frame")
        );
        assert_eq!(
            turn.permission_title(&json!({"toolCallId":"b","title":"Edit"})),
            Some("Edit")
        );
        assert!(turn.permission_title(&json!({"toolCallId":"c"})).is_none());
    }
}
