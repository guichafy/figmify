//! Async Tokio Agent Client Protocol (ACP v1) JSON-RPC 2.0 Client over `stdio`.
//!
//! Spawns `devin acp` (or any ACP-compatible agent binary, or Figmify's built-in `--acp-mock-agent`)
//! as a child process, performs `initialize` -> `session/new` (attaching Figmify's embedded MCP
//! server), streams `session/update` notifications to the Tauri UI, and handles bidirectional
//! Agent -> Client requests (`session/request_permission`, `fs/read_text_file`, `fs/write_text_file`).

use crate::acp::protocol::{
    AcpHarnessConfig, AcpSessionInfo, AcpUiEvent, AgentProvider, JsonRpcOutgoing,
    JsonRpcResponseOut, PermissionMode, PermissionOption,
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

use super::config_store::AdapterTrustStore;
use super::details::{Change, SessionDetails};
use super::files::{folded_name, read_scoped_file};
pub(crate) use super::files::write_scoped_file;
use super::providers::{
    auth_login_hint, display_name, enforces_manual_write_guard, resolve_launch, target_acp_mode,
};
use super::turn::Mode;

#[derive(Default)]
struct ToolCall {
    title: Option<String>,
    kind: Option<String>,
    status: String,
    edits_files: bool,
    input: Option<PermissionInput>,
}

// Never cache the original arguments, environment or file contents.
#[derive(Clone)]
struct PermissionInput {
    description: String,
    full_command: Option<String>,
    full_function: Option<String>,
}

const PERMISSION_INPUT_LIMIT: usize = 4096;
const COMMAND_LIMIT: usize = 256 * 1024;

fn contains_secret(text: &str) -> bool {
    static SECRET: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r#"(?i)bearer\s+|(?:token|secret|api[_-]?key|password|credential|authorization|cookie|headers?|env)["']?\s*[:=]|-----BEGIN [^\n]*PRIVATE KEY|://[^/\s:@]+:[^/\s@]+@"#,
        ).unwrap()
    });
    SECRET.is_match(text)
}

fn env_file(fields: &serde_json::Map<String, Value>) -> bool {
    ["file_path", "path"].iter().any(|key| {
        fields
            .get(*key)
            .and_then(Value::as_str)
            .and_then(|path| path.rsplit(['/', '\\']).next())
            .map(folded_name)
            .is_some_and(|name| name == ".ENV" || name.starts_with(".ENV."))
    })
}

fn private_argument(name: &str) -> bool {
    let name = name.to_ascii_lowercase().replace([' ', '-', '_', '.'], "");
    matches!(name.as_str(), "auth" | "key" | "keys" | "passwd")
        || name.starts_with("env")
        || name.ends_with("token")
        || [
            "header",
            "cookie",
            "secret",
            "password",
            "passphrase",
            "apikey",
            "accesskey",
            "privatekey",
            "credential",
            "authorization",
            "bearer",
        ]
        .iter()
        .any(|key| name.contains(key))
}

fn permission_input(input: &Value) -> Option<PermissionInput> {
    // Bound the traversal as well as the displayed text. ACP inputs can contain
    // whole files, image data, nested MCP arguments, or environment maps.
    fn project(input: &Value, depth: usize, left: &mut usize) -> Value {
        if depth == 0 || *left < 64 {
            return json!("…");
        }
        *left -= 16;
        match input {
            Value::Object(fields) => {
                let env_file = env_file(fields);
                let mut result = serde_json::Map::new();
                for (name, value) in fields {
                    if name.len() > 96 || *left < 64 + name.len() * 6 {
                        result.insert("…".into(), json!(true));
                        break;
                    }
                    *left -= 16 + name.len() * 6;
                    let arg = if private_argument(name)
                        || (env_file && !matches!(name.as_str(), "file_path" | "path"))
                    {
                        json!("[oculto]")
                    } else {
                        project(value, depth - 1, left)
                    };
                    result.insert(name.clone(), arg);
                }
                Value::Object(result)
            }
            Value::Array(items) => {
                let mut result = Vec::new();
                for value in items {
                    if *left < 64 || depth == 1 {
                        result.push(json!("…"));
                        break;
                    }
                    result.push(project(value, depth - 1, left));
                }
                Value::Array(result)
            }
            Value::String(text) => {
                let mut preview: String = text.chars().take(768).collect();
                if contains_secret(&preview) {
                    return json!("[oculto]");
                }
                if preview.len() < text.len() {
                    preview.push('…');
                }
                let size = serde_json::to_string(&preview).unwrap().len();
                if size > *left {
                    return json!("…");
                }
                *left -= size;
                Value::String(preview)
            }
            _ => {
                *left -= 32;
                input.clone()
            }
        }
    }

    if input.is_null() {
        return None;
    }
    let mut left = PERMISSION_INPUT_LIMIT - 128;
    let mut projected = project(input, 5, &mut left);
    // Only top-level executable text is eligible. Check beyond the preview boundary
    // before retaining anything, even if the preview budget ran out earlier.
    let full_command = if !input["command"].is_null() {
        expand_command(&mut projected, input, "command", "comando")
    } else {
        expand_command(&mut projected, input, "cmd", "comando")
    };
    let full_function = expand_string(&mut projected, input, "function", "função");
    let pretty = serde_json::to_string_pretty(&projected).ok()?;
    let description = if pretty.len() <= PERMISSION_INPUT_LIMIT {
        pretty
    } else {
        projected.to_string()
    };
    Some(PermissionInput {
        description,
        full_command,
        full_function,
    })
}

fn expand_string(projected: &mut Value, input: &Value, field: &str, label: &str) -> Option<String> {
    let text = input[field].as_str()?;
    if input.as_object().is_some_and(env_file) {
        projected[field] = json!("[oculto]");
    } else if text.len() > COMMAND_LIMIT {
        projected[field] = json!(format!("[{label} acima de 256 KiB]"));
    } else if contains_secret(text) {
        projected[field] = json!("[oculto]");
    } else if projected[field].as_str() != Some(text) {
        return Some(text.to_owned());
    }
    None
}

fn format_command_array(items: &[Value]) -> Option<Result<String, ()>> {
    if items.is_empty() {
        return None;
    }
    let mut joined = String::new();
    for (idx, item) in items.iter().enumerate() {
        let arg = item.as_str()?;
        if idx > 0 {
            joined.push(' ');
        }
        let needs_quotes = arg.is_empty()
            || arg.chars().any(|c| {
                c.is_whitespace()
                    || matches!(
                        c,
                        '\'' | '"' | '\\' | '$' | '`' | ';' | '&' | '|' | '<' | '>' | '(' | ')'
                    )
            });
        if needs_quotes {
            let escaped = arg.replace('\'', "'\\''");
            joined.push('\'');
            joined.push_str(&escaped);
            joined.push('\'');
        } else {
            joined.push_str(arg);
        }
        if joined.len() > COMMAND_LIMIT {
            return Some(Err(()));
        }
    }
    Some(Ok(joined))
}

fn expand_command(projected: &mut Value, input: &Value, field: &str, label: &str) -> Option<String> {
    match &input[field] {
        Value::String(text) => {
            if input.as_object().is_some_and(env_file) {
                projected[field] = json!("[oculto]");
            } else if text.len() > COMMAND_LIMIT {
                projected[field] = json!(format!("[{label} acima de 256 KiB]"));
            } else if contains_secret(text) {
                projected[field] = json!("[oculto]");
            } else if projected[field].as_str() != Some(text.as_str()) {
                return Some(text.clone());
            }
            None
        }
        Value::Array(items) => {
            let formatted = format_command_array(items)?;
            if input.as_object().is_some_and(env_file) {
                projected[field] = json!("[oculto]");
                return None;
            }
            match formatted {
                Err(()) => {
                    projected[field] = json!(format!("[{label} acima de 256 KiB]"));
                    None
                }
                Ok(text) if contains_secret(&text) => {
                    projected[field] = json!("[oculto]");
                    None
                }
                Ok(text) => {
                    let array_truncated = projected[field].as_array().is_none_or(|proj| {
                        proj.len() != items.len()
                            || proj
                                .iter()
                                .zip(items.iter())
                                .any(|(p, orig)| p.as_str() != orig.as_str())
                    });
                    if array_truncated || text.len() > 768 {
                        Some(text)
                    } else {
                        None
                    }
                }
            }
        }
        _ => None,
    }
}

fn is_devtools_evaluate_script(title: &str) -> bool {
    let trimmed = title.trim();
    trimmed == "evaluate_script"
        || (trimmed.contains("evaluate_script")
            && (trimmed.contains("chrome-devtools") || trimmed.contains("chrome_devtools")))
}

fn has_non_empty_env(env: &HashMap<String, String>, keys: &[&str]) -> bool {
    keys.iter()
        .any(|key| env.get(*key).is_some_and(|val| !val.trim().is_empty()))
}

fn is_auth_error(error: &Value, message: &str) -> bool {
    if error["authRequired"].as_bool() == Some(true)
        || error["data"]["authRequired"].as_bool() == Some(true)
    {
        return true;
    }
    let lower = message.to_lowercase();
    if [
        "unauthenticated",
        "unauthorized",
        "authentication",
        "not logged in",
        "login required",
        "sign in",
        "api key",
        "api_key",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
    {
        return true;
    }
    lower
        .split(|c: char| !c.is_alphanumeric())
        .any(|word| matches!(word, "auth" | "login"))
}

const FIGMIFY_STARTUP: &str = "mcp__figmify__startup";
const DEVTOOLS_STARTUP: &str = "mcp__chrome-devtools__startup";

fn is_mcp_startup_title(title: &str) -> bool {
    matches!(title, FIGMIFY_STARTUP | DEVTOOLS_STARTUP)
        || title
            .strip_prefix("mcp__")
            .and_then(|title| title.strip_suffix("__startup"))
            .is_some_and(crate::design_systems::toolkit::is_server)
}

#[derive(Default)]
struct Turn {
    cancelled: bool,
    /// The last update was reasoning. The interface is told when it starts, not at every piece.
    thinking: bool,
    design_only: bool,
    files: BTreeSet<String>,
    tools: HashMap<String, ToolCall>,
}

impl Turn {
    fn record(&mut self, update: &Value) {
        if !matches!(
            update["sessionUpdate"].as_str(),
            None | Some("tool_call" | "tool_call_update")
        ) {
            return;
        }
        let Some(id) = update["toolCallId"].as_str() else {
            return;
        };
        let call = self.tools.entry(id.to_owned()).or_default();
        if let Some(kind) = update["kind"].as_str() {
            call.kind = Some(kind.to_owned());
            call.edits_files = matches!(kind, "edit" | "delete" | "move");
        }
        if update["locations"]
            .as_array()
            .is_some_and(|locations| !locations.is_empty())
            && !matches!(call.kind.as_deref(), Some("read" | "search" | "fetch"))
        {
            call.edits_files = true;
        }
        if let Some(status) = update["status"].as_str() {
            call.status = status.to_owned();
        }
        if let Some(title) = update["title"].as_str().filter(|t| !t.trim().is_empty()) {
            call.title = Some(title.to_owned());
        }
        if matches!(call.status.as_str(), "completed" | "failed" | "cancelled") {
            call.input = None;
        } else if let Some(input) = permission_input(&update["rawInput"]) {
            call.input = Some(input);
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
            "changedFiles": !self.files.is_empty() || self.tools.values().any(|call| call.edits_files && call.status == "completed"),
            "completedTools": self.tools.values().filter(|call| call.status == "completed").count(),
            "failedTools": self.tools.values().filter(|call| call.status == "failed").count()
        })
    }
}

struct Permission {
    rpc_id: Value,
    options: Vec<PermissionOption>,
    write: Option<(String, String)>,
}

#[derive(Default)]
struct State {
    child: Option<Child>,
    info: AcpSessionInfo,
    next_id: u64,
    // Devin sends commands and activated plugins before session/new resolves.
    early_updates: Vec<(String, Change)>,
    // Codex reports MCP startup failures as tool calls before session/new resolves.
    early_mcp_failures: Vec<(String, String)>,
    early_tool_titles: HashMap<(String, String), String>,
    last_rpc_error_code: Option<i64>,
    // A single foreground turn is valid in ACP v1. Handshakes are also sequential.
    pending: Option<oneshot::Sender<AppResult<Value>>>,
    permissions: HashMap<String, Permission>,
    turn: Option<Turn>,
}

struct Connection {
    state: Mutex<State>,
    cwd: PathBuf,
    provider: AgentProvider,
    area: Mode,
    target_mode: Option<&'static str>,
    manual_write_guard: bool,
    stdin_tx: mpsc::UnboundedSender<String>,
    emit: EventEmitter,
}

#[derive(Default)]
pub(crate) struct SessionServers {
    pub snapshot: Option<PathBuf>,
    pub bridge: Option<(String, String)>,
    pub read_only: bool,
    pub devtools: Option<Value>,
    /// MCP servers of the active Design System, authorized for this session.
    pub design: Vec<Value>,
}

#[derive(Default)]
pub struct AcpClientManager {
    active: Mutex<Option<Arc<Connection>>>,
    cancellations: tokio::sync::watch::Sender<()>,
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
        self.connect_with_servers(
            config,
            cwd,
            SessionServers {
                snapshot: mcp_snapshot_path,
                bridge: mcp_bridge,
                ..Default::default()
            },
            emitter,
        )
        .await
    }

    pub(crate) async fn connect_with_servers(
        &self,
        config: AcpHarnessConfig,
        cwd: PathBuf,
        servers: SessionServers,
        emitter: EventEmitter,
    ) -> AppResult<AcpSessionInfo> {
        let trust = AdapterTrustStore::default_store()?;
        self.connect_for_area(config, Mode::Code, cwd, servers, &trust, emitter)
            .await
    }

    pub(crate) async fn connect_for_area(
        &self,
        config: AcpHarnessConfig,
        area: Mode,
        cwd: PathBuf,
        servers: SessionServers,
        trust: &AdapterTrustStore,
        emitter: EventEmitter,
    ) -> AppResult<AcpSessionInfo> {
        let cwd = cwd.canonicalize()?;
        let provider = config.effective_provider();
        let target_mode = target_acp_mode(&config, area)?;
        let manual_write_guard = enforces_manual_write_guard(&config, area);
        let permission_mode = config.permission_mode;

        let current_exe = std::env::current_exe()
            .map_err(|e| AppError::Acp(format!("Cannot locate current executable path: {}", e)))?;

        let launch = resolve_launch(&config, area, &current_exe, trust)?;
        let has_codex_api_key = provider == AgentProvider::Codex
            && has_non_empty_env(&config.env, &["CODEX_API_KEY", "OPENAI_API_KEY"]);
        let requested_model = if !launch.is_mock && provider != AgentProvider::Devin {
            config
                .model
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        } else {
            None
        };

        let mut cmd = Command::new(&launch.program);
        cmd.args(&launch.args)
            .current_dir(&cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        // Apply user env first so provider safety overrides (e.g. INITIAL_AGENT_MODE=read-only) always win.
        for (k, v) in &config.env {
            if !k.trim().is_empty() {
                cmd.env(k, v);
            }
        }
        for (k, v) in &launch.extra_env {
            if !k.trim().is_empty() {
                cmd.env(k, v);
            }
        }

        let mut child = cmd.spawn().map_err(|e| {
            AppError::Acp(format!(
                "Failed to spawn ACP harness '{}' ({}): {}. Tip: verify {} is installed or enable Mock ACP Harness in Settings.",
                launch.program,
                display_name(provider),
                e,
                display_name(provider),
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
            provider,
            area,
            target_mode,
            manual_write_guard,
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
            &launch.program,
            current_exe,
            launch.is_mock,
            config.attach_mcp_server,
            permission_mode,
            has_codex_api_key,
            requested_model,
            servers,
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
        self.send_prepared_prompt(prompt_text, emitter, &self.cancellation())
            .await
    }

    pub(crate) fn cancellation(&self) -> tokio::sync::watch::Receiver<()> {
        self.cancellations.subscribe()
    }

    pub(crate) async fn send_prepared_prompt(
        &self,
        prompt_text: String,
        emitter: EventEmitter,
        cancel: &tokio::sync::watch::Receiver<()>,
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
            .rpc_unless_cancelled(
                "session/prompt",
                json!({
                    "sessionId":session_id, "prompt":[{"type":"text","text":prompt_text}]
                }),
                Some(cancel),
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
        self.cancellations.send_replace(());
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
        let request_id = request_id.to_owned();
        // An approved write can hit the filesystem. Resolve under the connection
        // lock on a worker so cancellation cannot transfer approval to a new turn.
        tokio::task::spawn_blocking(move || conn.respond(&request_id, selected_option_id))
            .await
            .map_err(|e| AppError::Acp(e.to_string()))?
    }

    pub async fn set_config_option(
        &self,
        config_id: &str,
        value: Value,
    ) -> AppResult<(AcpSessionInfo, bool)> {
        let conn = self.connection()?;
        let (session_id, is_model, params) = {
            let state = conn.state.lock();
            let session_id = state
                .info
                .session_id
                .clone()
                .filter(|_| state.info.connected)
                .ok_or_else(|| AppError::Acp("No active ACP session".into()))?;
            if state.turn.is_some() {
                return Err(AppError::Acp(
                    "Aguarde o turno atual terminar antes de alterar opções da sessão.".into(),
                ));
            }
            if state.info.details.is_mode_option(config_id) {
                return Err(AppError::Acp(
                    "O modo de permissão só pode ser alterado nas configurações.".into(),
                ));
            }
            let setting = state
                .info
                .details
                .option(config_id)
                .ok_or_else(|| AppError::InvalidInput(format!("Opção de sessão desconhecida: {config_id}")))?;
            let is_model = state.info.details.is_model_option(config_id);
            let params = if setting.option_type == "boolean" {
                let bool_val = value
                    .as_bool()
                    .ok_or_else(|| AppError::InvalidInput("Valor booleano esperado.".into()))?;
                json!({
                    "sessionId": session_id,
                    "configId": config_id,
                    "type": "boolean",
                    "value": bool_val
                })
            } else {
                let str_val = value
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| AppError::InvalidInput("Valor textual esperado.".into()))?;
                if !setting.choices.is_empty()
                    && !setting.choices.iter().any(|choice| choice.value == str_val)
                {
                    return Err(AppError::InvalidInput(format!(
                        "Valor inválido para a opção {config_id}."
                    )));
                }
                // ACP v1 select config options are untagged (no "type": "id").
                json!({
                    "sessionId": session_id,
                    "configId": config_id,
                    "value": str_val
                })
            };
            (session_id, is_model, params)
        };

        let response = conn.rpc("session/set_config_option", params).await?;
        let mut state = conn.state.lock();
        if !state.info.connected || state.info.session_id.as_deref() != Some(session_id.as_str()) {
            return Err(AppError::Acp("ACP session changed while updating option".into()));
        }
        state.info.details.apply_options_response(&response);
        let info = state.info.clone();
        (conn.emit)(AcpUiEvent::SessionChanged { info: info.clone() });
        Ok((info, is_model))
    }

    pub async fn disconnect(&self) {
        if let Some(conn) = self.active.lock().take() {
            conn.close("ACP session closed");
        }
    }
}

impl Connection {
    fn respond(&self, request_id: &str, selected_option_id: Option<String>) -> AppResult<()> {
        let mut state = self.state.lock();
        let permission = state
            .permissions
            .get(request_id)
            .ok_or_else(|| AppError::NotFound("Permission request expired".into()))?;
        if let Some(id) = &selected_option_id {
            if !permission.options.iter().any(|o| o.option_id == *id) {
                return Err(AppError::InvalidInput("Unknown permission option".into()));
            }
        }
        let permission = state.permissions.remove(request_id).unwrap();
        if let Some((path, content)) = permission.write {
            let result = if selected_option_id.as_deref() == Some("write_once") {
                self.write_file(&mut state, &path, &content)
            } else {
                Err("File write rejected by user".into())
            };
            return self.respond_file(permission.rpc_id, result);
        }
        self.permission_response(&permission.rpc_id, selected_option_id)
    }

    #[allow(clippy::too_many_arguments)]
    async fn initialize(
        &self,
        program: &str,
        current_exe: PathBuf,
        is_mock: bool,
        attach_mcp_server: bool,
        permission_mode: Option<PermissionMode>,
        has_codex_api_key: bool,
        requested_model: Option<String>,
        servers: SessionServers,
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
                            "writeTextFile": self.area == Mode::Code
                        },
                        "terminal": false,
                        "session": {"configOptions":{"boolean":{}}}
                    },
                    "clientInfo": {
                        "name": "figmify",
                        "title": "Figmify",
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

        // Authenticate Codex via env-backed api-key method without placing the key on the wire.
        let offers_api_key_auth = init_res["authMethods"]
            .as_array()
            .is_some_and(|methods| {
                methods
                    .iter()
                    .any(|method| method["id"].as_str() == Some("api-key"))
            });
        if !is_mock && has_codex_api_key && offers_api_key_auth {
            self.rpc("authenticate", json!({"methodId": "api-key"}))
                .await?;
        }

        // 2. Build embedded MCP server definition for `session/new.mcpServers`
        let mut mcp_servers = Vec::new();
        let mut mcp_live = attach_mcp_server && servers.bridge.is_some();
        let mut mcp_attached = attach_mcp_server;
        let read_only_mcp = servers.read_only;
        if attach_mcp_server {
            let mut args = vec!["--mcp-server".to_string()];
            let mut env = Vec::new();
            if read_only_mcp {
                args.push("--read-only".into());
            }
            if let Some((addr, token)) = servers.bridge {
                args.extend(["--bridge-addr".into(), addr]);
                env.push(json!({"name":super::BRIDGE_TOKEN_ENV, "value":token}));
            } else if let Some(path) = servers.snapshot {
                args.extend(["--snapshot".into(), path.to_string_lossy().into_owned()]);
            } else {
                return Err(AppError::Acp(
                    "Missing MCP bridge or workspace snapshot".into(),
                ));
            }
            mcp_servers.push(json!({
                "name":"figmify",
                "command":current_exe.to_string_lossy(),
                "args":args,
                "env":env,
            }));
        }

        let mut devtools_attached = servers.devtools.is_some();
        mcp_servers.extend(servers.devtools);
        let mut design_mcps: Vec<String> = Vec::new();
        if self.area == Mode::Code && !is_mock {
            let names = servers.design.iter().filter_map(|server| server["name"].as_str());
            design_mcps.extend(names.map(str::to_owned));
            mcp_servers.extend(servers.design);
        }

        // 3. Create ACP session: `session/new`
        let mut session_params = json!({
            "cwd": self.cwd.to_string_lossy(),
            "mcpServers": mcp_servers
        });
        if !is_mock {
            let meta = match (self.provider, self.area) {
                (AgentProvider::ClaudeCode, Mode::Design) => Some(json!({
                    "claudeCode": {
                        "options": {
                            "allowDangerouslySkipPermissions": false,
                            "disallowedTools": ["Bash", "Edit", "Write", "NotebookEdit"]
                        }
                    }
                })),
                (AgentProvider::ClaudeCode, Mode::Code)
                    if permission_mode != Some(PermissionMode::Bypass) =>
                {
                    Some(json!({
                        "claudeCode": {
                            "options": {
                                "allowDangerouslySkipPermissions": false
                            }
                        }
                    }))
                }
                (AgentProvider::Codex, _) => Some(json!({
                    "mcpStartupAwaitTimeoutMs": if design_mcps.is_empty() { 5000 } else { 30_000 }
                })),
                _ => None,
            };
            if let Some(meta) = meta {
                session_params["_meta"] = meta;
            }
        }
        let session_res = self.rpc("session/new", session_params).await?;

        let session_id = session_res
            .get("sessionId")
            .and_then(|v| v.as_str())
            .filter(|id| !id.is_empty())
            .ok_or_else(|| AppError::Acp("Agent session/new response missing 'sessionId'".into()))?
            .to_string();

        let mut details = SessionDetails::new(&init_res, &session_res);
        {
            let mut state = self.state.lock();
            for (session, change) in state.early_updates.drain(..) {
                if session == session_id {
                    details.apply(change);
                }
            }
            // Abort Design before mode negotiation. Keep all startup reports until
            // negotiation completes since later notifications may still arrive.
            if mcp_attached && self.area == Mode::Design && state.early_mcp_failures.iter()
                .any(|(session, title)| session == &session_id && title == FIGMIFY_STARTUP)
            {
                return Err(AppError::Acp(
                    "O servidor MCP do Figmify não iniciou nesta sessão de Design. Reconecte ou verifique o agente configurado."
                        .into(),
                ));
            }
        }

        if let Some(requested) = self.target_mode {
            if details.mode() != Some(requested) {
                if !details.offers_mode(requested) {
                    let offered = details.mode_choices();
                    let label = display_name(self.provider);
                    let detail = if offered.is_empty() {
                        String::new()
                    } else {
                        format!(" (disponíveis: {})", offered.join(", "))
                    };
                    return Err(AppError::Acp(format!(
                        "{label} não oferece o modo ACP {requested}{detail}. Escolha outro modo nas configurações."
                    )));
                }
                // Keep the session unavailable until the agent confirms the change.
                if let Some(opt_id) = details.mode_option_id().map(str::to_owned) {
                    let res = self
                        .rpc(
                            "session/set_config_option",
                            json!({"sessionId": session_id, "configId": opt_id, "value": requested}),
                        )
                        .await?;
                    details.apply_options_response(&res);
                } else {
                    self.rpc(
                        "session/set_mode",
                        json!({"sessionId": session_id, "modeId": requested}),
                    )
                    .await?;
                }
            }
        }

        if let Some(model) = requested_model {
            if details.model() != Some(model.as_str()) {
                let result = if let Some(opt_id) = details.model_option_id().map(str::to_owned) {
                    self.rpc(
                        "session/set_config_option",
                        json!({"sessionId": session_id, "configId": opt_id, "value": model}),
                    )
                    .await
                } else {
                    self.rpc(
                        "session/set_model",
                        json!({"sessionId": session_id, "modelId": model}),
                    )
                    .await
                };
                match result {
                    Ok(res) => {
                        details.apply_options_response(&res);
                    }
                    Err(err) => {
                        if self.state.lock().last_rpc_error_code == Some(-32602) {
                            return Err(AppError::Acp(format!(
                                "O modelo '{model}' não está disponível na sessão de {}. Escolha outro modelo nas configurações.",
                                display_name(self.provider)
                            )));
                        }
                        return Err(err);
                    }
                }
            }
        }

        if mcp_attached {
            details.mcp_tools = if mcp_live && read_only_mcp {
                crate::mcp_server::code_tool_names()
            } else {
                crate::mcp_server::session_tool_names(mcp_live)
            };
        }

        let mut startup_errors = Vec::new();
        let mut state = self.state.lock();
        if state.child.is_none() {
            return Err(AppError::Acp(
                "ACP session closed during initialization".into(),
            ));
        }
        for (session, change) in state.early_updates.drain(..) {
            if session == session_id {
                details.apply(change);
            }
        }
        let failed: BTreeSet<_> = state.early_mcp_failures.drain(..)
            .filter_map(|(session, title)| (session == session_id).then_some(title))
            .collect();
        state.early_tool_titles.clear();

        if mcp_attached && failed.contains(FIGMIFY_STARTUP) {
            mcp_attached = false;
            mcp_live = false;
            details.mcp_tools.clear();
            if self.area == Mode::Design {
                return Err(AppError::Acp(
                    "O servidor MCP do Figmify não iniciou nesta sessão de Design. Reconecte ou verifique o agente configurado."
                        .into(),
                ));
            }
            startup_errors.push(
                "O servidor MCP do Figmify não iniciou nesta sessão de Code. Ferramentas de leitura do Figma ficarão indisponíveis."
                    .to_owned(),
            );
        }
        design_mcps.retain(|name| {
            let started = !failed.contains(&format!("mcp__{name}__startup"));
            if !started {
                startup_errors.push(format!("O MCP {name} não iniciou. Confira o npx e a conexão de rede antes de reconectar."));
            }
            started
        });
        if devtools_attached && failed.contains(DEVTOOLS_STARTUP) {
            devtools_attached = false;
            startup_errors.push(
                "O servidor Chrome DevTools MCP não iniciou nesta sessão. A inspeção do navegador compartilhado ficará indisponível."
                    .to_owned(),
            );
        }

        let info = AcpSessionInfo {
            details: Box::new(details),
            connected: true,
            session_id: Some(session_id),
            agent_name,
            agent_version,
            protocol_version,
            cwd: self.cwd.to_string_lossy().into_owned(),
            is_mock,
            mcp_attached,
            mcp_live,
            devtools_attached,
            design_mcps,
        };
        self.check_mode(&info)?;
        state.info = info.clone();
        drop(state);
        (self.emit)(AcpUiEvent::Connected { info: info.clone() });
        for message in startup_errors {
            (self.emit)(AcpUiEvent::Error { message });
        }
        Ok(info)
    }

    fn check_mode(&self, info: &AcpSessionInfo) -> AppResult<()> {
        if let Some(requested) = self.target_mode {
            if info.details.mode() != Some(requested) {
                let label = display_name(self.provider);
                return Err(AppError::Acp(format!(
                    "{label} não confirmou o modo ACP {requested}. Reconecte ou escolha outro modo antes de enviar."
                )));
            }
        }
        Ok(())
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
        self.rpc_unless_cancelled(method, params, None).await
    }

    async fn rpc_unless_cancelled(
        &self,
        method: &str,
        params: Value,
        cancel: Option<&tokio::sync::watch::Receiver<()>>,
    ) -> AppResult<Value> {
        let (tx, rx) = oneshot::channel();
        {
            let mut state = self.state.lock();
            // Check under the same lock as cancel_turn and session/prompt.
            // A cancellation during visual preparation must not start an edit.
            if cancel.is_some_and(|c| c.has_changed().unwrap_or(true)) {
                return Ok(json!({"stopReason":"cancelled","figmify":Turn::default().summary()}));
            }
            if state.child.is_none() {
                return Err(AppError::Acp("ACP agent disconnected".into()));
            }
            if state.pending.is_some() {
                return Err(AppError::Acp(
                    "Another ACP request is already in progress".into(),
                ));
            }
            if method == "session/prompt" {
                self.check_mode(&state.info)?;
            }
            state.next_id += 1;
            state.last_rpc_error_code = None;
            let design_only = self.area == Mode::Design
                || params["prompt"][0]["text"]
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
            let code = error["code"].as_i64();
            state.last_rpc_error_code = code;
            let message = error["message"].as_str().unwrap_or("Unknown ACP error");
            // Devin reports it as a protocol error, but the session is fine and keeps the context.
            // The code is the same for every failure of the agent, so only the text tells it apart.
            if message.contains("ended its turn without a response") {
                if let Some(turn) = &turn {
                    let reason = if turn.cancelled { "cancelled" } else { "empty_response" };
                    let _ = tx.send(Ok(json!({"stopReason": reason, "figmify": turn.summary()})));
                    return;
                }
            }
            let hint = if is_auth_error(error, message) {
                format!(
                    " Verifique a autenticação de {} ({}).",
                    display_name(self.provider),
                    auth_login_hint(self.provider)
                )
            } else {
                String::new()
            };
            Err(AppError::Acp(format!("{message}{hint}")))
        } else if msg["result"].is_object() {
            let mut result = msg["result"].clone();
            if let Some(turn) = turn {
                if turn.cancelled {
                    result["stopReason"] = json!("cancelled");
                }
                result["figmify"] = turn.summary();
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
            if permission.write.is_some() {
                let _ = self.respond_file(permission.rpc_id, Err("File write cancelled".into()));
            } else {
                let _ = self.permission_response(&permission.rpc_id, None);
            }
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
        let input = permission_input(&tool["rawInput"]).or_else(|| {
            let turn = state.turn.as_ref()?;
            turn.tools.get(tool["toolCallId"].as_str()?)?.input.clone()
        });
        let title = state
            .turn
            .as_ref()
            .and_then(|turn| turn.permission_title(tool))
            .unwrap_or("Execução de ferramenta do agente")
            .to_owned();
        let (description, full_command, full_function) = match input {
            Some(input) => (
                Some(input.description),
                input.full_command,
                input.full_function.filter(|_| is_devtools_evaluate_script(&title)),
            ),
            None => (None, None, None),
        };
        state.permissions.insert(
            key.clone(),
            Permission {
                rpc_id: id,
                options: options.clone(),
                write: None,
            },
        );
        (self.emit)(AcpUiEvent::PermissionRequest {
            request_id: key,
            session_id: state.info.session_id.clone().unwrap_or_default(),
            tool_call_id: tool["toolCallId"].as_str().map(str::to_owned),
            title,
            description,
            full_command,
            full_function,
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
                if let Some(change) = Change::parse(update) {
                    if state.early_updates.len() < 64 {
                        state.early_updates.push((session.to_owned(), change));
                    }
                } else if matches!(
                    update["sessionUpdate"].as_str(),
                    Some("tool_call" | "tool_call_update")
                ) {
                    let tool_id = update["toolCallId"].as_str().map(str::to_owned);
                    let raw_title = update["title"].as_str().map(str::trim);
                    let resolved_title = match raw_title {
                        Some(title) if is_mcp_startup_title(title) => {
                            if let Some(id) = tool_id.clone() {
                                if state.early_tool_titles.len() < 64 {
                                    state
                                        .early_tool_titles
                                        .insert((session.to_owned(), id), title.to_owned());
                                }
                            }
                            Some(title.to_owned())
                        }
                        _ => tool_id
                            .as_ref()
                            .and_then(|id| {
                                state
                                    .early_tool_titles
                                    .get(&(session.to_owned(), id.clone()))
                            })
                            .cloned(),
                    };
                    if update["status"].as_str() == Some("failed") {
                        if let Some(title) = resolved_title {
                            if state.early_mcp_failures.len() < 16 {
                                state.early_mcp_failures.push((session.to_owned(), title));
                            }
                        }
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
                // The text of the reasoning stays here. A long silence is worth telling apart
                // from a stuck agent, but the text is neither an answer nor meant for the chat.
                if update["sessionUpdate"] == "agent_thought_chunk" {
                    if let Some(turn) = state.turn.as_mut().filter(|turn| !turn.thinking) {
                        turn.thinking = true;
                        (self.emit)(AcpUiEvent::SessionUpdate {
                            session_id: session.to_owned(),
                            update_type: "agent_thought_chunk".into(),
                            text: None,
                            tool_call_id: None,
                            tool_title: None,
                            tool_status: None,
                            raw: json!({}),
                        });
                    }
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
                    turn.thinking = false;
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
            "fs/write_text_file"
                if self.area == Mode::Design
                    || state.turn.as_ref().is_some_and(|turn| turn.design_only) =>
            {
                Err("Design turns can only edit the canvas via MCP".into())
            }
            "fs/write_text_file" => match (params["path"].as_str(), params["content"].as_str()) {
                (Some(path), Some(content)) if self.manual_write_guard => {
                    match self.request_write(&mut state, &id, path, content) {
                        Ok(()) => return,
                        Err(message) => Err(message),
                    }
                }
                (Some(path), Some(content)) => self.write_file(&mut state, path, content),
                _ => Err("Missing path or content".into()),
            },
            _ => {
                let _ = self.send(&json!({"jsonrpc":"2.0","id":id,
                    "error":{"code":-32601, "message":"Unsupported ACP client method"}}));
                return;
            }
        };
        let _ = self.respond_file(id, result);
    }

    fn request_write(
        &self,
        state: &mut State,
        id: &Value,
        path: &str,
        content: &str,
    ) -> Result<(), String> {
        let target = super::files::scoped_path(&self.cwd, path)?;
        let pending_bytes: usize = state
            .permissions
            .values()
            .filter_map(|p| p.write.as_ref())
            .map(|(_, text)| text.len())
            .sum();
        if pending_bytes.saturating_add(content.len()) > 16 * 1024 * 1024 {
            return Err("Too much pending file content for manual approval".into());
        }
        let key = uuid::Uuid::new_v4().to_string();
        let options = vec![PermissionOption {
            option_id: "write_once".into(),
            kind: "allow_once".into(),
            name: "Permitir uma vez".into(),
        }];
        let action = if target.exists() {
            "Substituir"
        } else {
            "Criar"
        };
        let relative = target
            .strip_prefix(&self.cwd)
            .map_err(|_| "Invalid file path")?;
        state.permissions.insert(
            key.clone(),
            Permission {
                rpc_id: id.clone(),
                options: options.clone(),
                write: Some((path.to_owned(), content.to_owned())),
            },
        );
        (self.emit)(AcpUiEvent::PermissionRequest {
            request_id: key,
            session_id: state.info.session_id.clone().unwrap_or_default(),
            tool_call_id: None,
            title: format!("{action} {}?", relative.display()),
            full_command: None,
            full_function: None,
            description: Some(format!(
                "Gravação ACP · {} bytes · {} linhas",
                content.len(),
                content.lines().count()
            )),
            options,
        });
        Ok(())
    }

    fn write_file(&self, state: &mut State, path: &str, content: &str) -> Result<Value, String> {
        let turn = state
            .turn
            .as_mut()
            .filter(|turn| !turn.cancelled && !turn.design_only)
            .ok_or("No active code turn")?;
        // Resolve again after approval so a new symlink cannot redirect a write.
        let file = write_scoped_file(&self.cwd, path, content)?;
        let path = file.to_string_lossy().into_owned();
        turn.files.insert(path.clone());
        (self.emit)(AcpUiEvent::FileWritten {
            path,
            bytes: content.len(),
        });
        Ok(json!({}))
    }

    fn respond_file(&self, id: Value, result: Result<Value, String>) -> AppResult<()> {
        let (result, error) = match result {
            Ok(val) => (Some(val), None),
            Err(message) => (None, Some(json!({"code":-32000,"message":message}))),
        };
        self.send(&JsonRpcResponseOut {
            jsonrpc: "2.0",
            id,
            result,
            error,
        })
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
    fn preview_only_follows_file_writes_and_successful_edit_tools() {
        let mut turn = Turn::default();
        turn.record(&json!({"toolCallId":"read", "kind":"read", "status":"completed"}));
        turn.record(&json!({"toolCallId":"rejected", "kind":"edit", "status":"failed"}));
        turn.record(&json!({"toolCallId":"edit", "kind":"edit", "status":"in_progress"}));
        assert_eq!(turn.summary()["changedFiles"], false);
        turn.record(&json!({"toolCallId":"edit", "status":"completed"}));
        assert_eq!(turn.summary()["changedFiles"], true);
        let mut write = Turn::default();
        write.files.insert("index.html".into());
        assert_eq!(write.summary()["changedFiles"], true);
    }

    #[test]
    fn permission_modes_apply_only_to_local_devin_and_bypass_does_not_follow_a_repo_switch() {
        let mut config = AcpHarnessConfig::default();
        assert_eq!(
            target_acp_mode(&config, Mode::Code).unwrap(),
            Some("accept-edits")
        );
        assert!(enforces_manual_write_guard(&config, Mode::Code));
        config.permission_mode = Some(PermissionMode::Bypass);
        assert_eq!(target_acp_mode(&config, Mode::Code).unwrap(), Some("bypass"));
        assert!(!enforces_manual_write_guard(&config, Mode::Code));
        config.reset_bypass();
        assert_eq!(config.permission_mode, Some(PermissionMode::Manual));
        config.permission_mode = Some(PermissionMode::Edit);
        config.reset_bypass();
        assert_eq!(config.permission_mode, Some(PermissionMode::Edit));
        for flag in ["--cloud", "--sandbox", "--cloud=true"] {
            config.args.push(flag.into());
            assert_eq!(target_acp_mode(&config, Mode::Code).unwrap(), None);
            config.args.pop();
        }
        config.args.push("--permission-mode=dangerous".into());
        assert!(target_acp_mode(&config, Mode::Code).is_err());
        config.use_mock_agent = true;
        assert_eq!(target_acp_mode(&config, Mode::Code).unwrap(), None);
        config.use_mock_agent = false;
        config.binary = "another-agent".into();
        assert_eq!(target_acp_mode(&config, Mode::Code).unwrap(), None);
    }

    #[test]
    fn manual_approvals_are_scoped_to_one_pending_write_and_expire_on_cancel() {
        let root = tempfile::tempdir().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let (stdin_tx, mut stdin) = mpsc::unbounded_channel();
        let conn = Connection {
            state: Mutex::new(State {
                turn: Some(Turn::default()),
                ..Default::default()
            }),
            cwd: root.path().canonicalize().unwrap(),
            provider: AgentProvider::Devin,
            area: Mode::Code,
            target_mode: Some("accept-edits"),
            manual_write_guard: true,
            stdin_tx,
            emit: Arc::new(move |event| tx.send(event).unwrap()),
        };
        let request = |id, n: &str| {
            conn.request_write(&mut conn.state.lock(), &json!(id), n, "<p>ok</p>")
                .unwrap();
            loop {
                if let AcpUiEvent::PermissionRequest {
                    request_id, title, ..
                } = rx.try_recv().unwrap()
                {
                    assert!(title.contains(n));
                    return request_id;
                }
            }
        };
        let a = request(1, "a.html");
        let b = request(2, "b.html");
        assert!(!conn.cwd.join("a.html").exists());
        assert!(conn.respond(&a, Some("always".into())).is_err());
        conn.respond(&b, None).unwrap();
        assert!(stdin.try_recv().unwrap().contains("rejected"));
        assert!(!conn.cwd.join("b.html").exists());
        conn.respond(&a, Some("write_once".into())).unwrap();
        assert_eq!(
            std::fs::read_to_string(conn.cwd.join("a.html")).unwrap(),
            "<p>ok</p>"
        );
        assert!(conn.respond(&a, Some("write_once".into())).is_err());
        let c = request(3, "c.html");
        conn.dismiss_permissions(&mut conn.state.lock());
        assert!(conn.respond(&c, Some("write_once".into())).is_err());
        assert!(!conn.cwd.join("c.html").exists());
        assert!(conn
            .request_write(&mut conn.state.lock(), &json!(4), "../outside.html", "")
            .is_err());
    }

    #[test]
    fn simulated_bypass_requires_an_explicit_acp_confirmation() {
        let conn = Connection {
            state: Mutex::default(),
            cwd: PathBuf::new(),
            provider: AgentProvider::Devin,
            area: Mode::Code,
            target_mode: Some("bypass"),
            manual_write_guard: false,
            stdin_tx: mpsc::unbounded_channel().0,
            emit: Arc::new(|_| {}),
        };
        let mut info = AcpSessionInfo::default();
        for mode in ["accept-edits", "smart", "bypass", "ask"] {
            info.details.apply(Change::Mode(mode.into()));
            assert_eq!(conn.check_mode(&info).is_ok(), mode == "bypass");
        }
    }

    fn permission_event(turn: Turn, tool: Value) -> AcpUiEvent {
        let (tx, rx) = std::sync::mpsc::channel();
        let conn = Connection {
            state: Mutex::default(),
            cwd: PathBuf::new(),
            provider: AgentProvider::Devin,
            area: Mode::Code,
            target_mode: None,
            manual_write_guard: false,
            stdin_tx: mpsc::unbounded_channel().0,
            emit: Arc::new(move |event| tx.send(event).unwrap()),
        };
        let mut state = State {
            turn: Some(turn),
            ..Default::default()
        };
        conn.request_permission(
            &mut state,
            json!(1),
            &json!({
                "toolCall":tool,
                "options":[{"optionId":"allow","kind":"allow_once","name":"Allow"}]
            }),
        );
        rx.try_recv().unwrap()
    }

    fn permission_description(turn: Turn, tool: Value) -> Option<Value> {
        let AcpUiEvent::PermissionRequest { description, .. } = permission_event(turn, tool) else {
            panic!("expected a permission request");
        };
        description.map(|text| {
            assert!(text.len() <= PERMISSION_INPUT_LIMIT);
            serde_json::from_str(&text).unwrap()
        })
    }

    #[test]
    fn long_command_matches_the_pending_call_and_preserves_the_entire_script() {
        let command = format!(
            "python3 - <<'PY'\n# {}\nprint('fim')\nPY",
            "ação 🎨".repeat(900)
        );
        let mut turn = Turn::default();
        turn.record(&json!({"toolCallId":"a", "rawInput":{"command":"older"}}));
        turn.record(
            &json!({"toolCallId":"a", "rawInput":{"command":command, "env":{"KEY":"PRIVATE"}}}),
        );
        turn.record(&json!({"toolCallId":"b", "rawInput":{"command":"other".repeat(200)}}));
        turn.record(&json!({"toolCallId":"a", "status":"pending"}));
        let event =
            serde_json::to_value(permission_event(turn, json!({"toolCallId":"a"}))).unwrap();
        let summary = event["description"].as_str().unwrap();
        assert!(summary.contains('…') && summary.len() <= PERMISSION_INPUT_LIMIT);
        assert!(!summary.contains("fim") && !event.to_string().contains("PRIVATE"));
        assert_eq!(
            event["full_command"].as_str().map(str::len),
            Some(command.len())
        );
        assert_eq!(event["full_command"], command);
    }

    #[test]
    fn long_command_does_not_survive_replacement_or_completion() {
        let cached = json!({"toolCallId":"a","rawInput":{"command":"echo cached".repeat(200)}});
        for status in ["completed", "cancelled", "failed"] {
            let mut turn = Turn::default();
            turn.record(&cached);
            turn.record(&json!({"toolCallId":"a", "status":status}));
            let event =
                serde_json::to_value(permission_event(turn, json!({"toolCallId":"a"}))).unwrap();
            assert!(event.get("full_command").is_none());
        }
        for command in ["date".to_owned(), "echo direct".repeat(200)] {
            let mut turn = Turn::default();
            turn.record(&cached);
            let tool = json!({"toolCallId":"a", "rawInput":{"command":command}});
            let event = serde_json::to_value(permission_event(turn, tool)).unwrap();
            assert!(!event.to_string().contains("cached"));
            assert_eq!(
                event["full_command"].as_str(),
                (command.len() > 768).then_some(command.as_str())
            );
        }
    }

    #[test]
    fn long_command_checks_sensitive_arguments_past_the_preview_boundary() {
        let prefix = "x".repeat(770);
        for input in [
            json!({"command": format!("echo {prefix}\nAPI_KEY=PRIVATE build")}),
            json!({"command": format!("cat {prefix} PRIVATE"), "path":"dir/.env.test"}),
            json!({"headers": {"command": format!("cat {prefix} PRIVATE")}}),
        ] {
            let tool = json!({"toolCallId":"a","rawInput":input});
            let event = serde_json::to_value(permission_event(Turn::default(), tool)).unwrap();
            assert!(event.get("full_command").is_none());
            assert!(event["description"].as_str().unwrap().contains("[oculto]"));
            assert!(!event.to_string().contains("PRIVATE"));
        }
    }

    #[test]
    fn long_command_reports_an_oversize_input_instead_of_offering_a_partial_script() {
        let command = "x".repeat(COMMAND_LIMIT + 1);
        let input = permission_input(&json!({"command":command})).unwrap();
        assert!(input.full_command.is_none());
        assert!(input.description.contains("acima de 256 KiB"));
    }

    #[test]
    fn devtools_function_preserves_the_script_for_only_the_matching_request() {
        let title = "Calling evaluate_script from chrome-devtools";
        let script = format!(
            "() => {{\n// {}\nreturn document.title;\n}}",
            "revisão 🎨".repeat(600)
        );
        let update = json!({"toolCallId":"js","title":title,
            "rawInput":{"function":script,"pageId":1,"waitForStableDom":false}});
        let mut turn = Turn::default();
        turn.record(&update);
        turn.record(&json!({"toolCallId":"other","rawInput":{"command":"date"}}));
        let event =
            serde_json::to_value(permission_event(turn, json!({"toolCallId":"js"}))).unwrap();
        let summary = event["description"].as_str().unwrap();
        assert!(summary.contains('…') && !summary.contains("document.title"));
        assert!(summary.len() <= PERMISSION_INPUT_LIMIT);
        assert_eq!(
            event["full_function"].as_str().map(str::len),
            Some(script.len())
        );
        assert_eq!(event["full_function"], script);
        assert!(event.get("full_command").is_none());

        let direct =
            json!({"toolCallId":"js", "title":"evaluate_script", "rawInput":{"function":script}});
        let direct = serde_json::to_value(permission_event(Turn::default(), direct)).unwrap();
        assert_eq!(direct["full_function"], script);

        let mut turn = Turn::default();
        turn.record(&update);
        let tool = json!({"toolCallId":"js","rawInput":{"function":"() => scrollY"}});
        let replaced = serde_json::to_value(permission_event(turn, tool)).unwrap();
        assert!(replaced.get("full_function").is_none());
        assert!(!replaced.to_string().contains("document.title"));
    }

    #[test]
    fn devtools_function_is_not_exposed_for_other_tools_or_hidden_inputs() {
        let script = format!("() => {{ /* {} */ return 1 }}", "x".repeat(900));
        let title = "Calling evaluate_script from chrome-devtools";
        for (name, input) in [
            (
                "Calling other from chrome-devtools",
                json!({"function":script}),
            ),
            (
                title,
                json!({"function": format!("{script}\nconst apiKey = 'PRIVATE'")}),
            ),
            (title, json!({"function":script,"file_path":".env.local"})),
            (title, json!({"headers":{"function":script}})),
            (title, json!({"function":"x".repeat(COMMAND_LIMIT + 1)})),
        ] {
            let event = serde_json::to_value(permission_event(
                Turn::default(),
                json!({
                    "toolCallId":"direct", "title":name, "rawInput":input
                }),
            ))
            .unwrap();
            assert!(event.get("full_function").is_none());
            assert!(!event.to_string().contains("PRIVATE"));
            if name == title {
                let summary = event["description"].as_str().unwrap();
                assert!(summary.contains("[oculto]") || summary.contains("acima de 256 KiB"));
            }
        }
    }

    #[test]
    fn id_only_permissions_use_the_latest_arguments_for_that_call_and_turn() {
        let mut turn = Turn::default();
        turn.record(&json!({"sessionUpdate":"tool_call", "toolCallId":"a",
            "rawInput":{"file_path":"old.tsx","content":"old"}}));
        let expected = json!({"file_path":"src/A.tsx","content":"Olá!"});
        turn.record(
            &json!({"sessionUpdate":"tool_call_update", "toolCallId":"a","rawInput":expected}),
        );
        turn.record(&json!({"sessionUpdate":"tool_call","toolCallId":"b",
            "rawInput":{"file_path":"src/B.tsx"}}));
        turn.record(
            &json!({"sessionUpdate":"tool_call_update","toolCallId":"a","status":"pending"}),
        );
        let tool = json!({"toolCallId":"a"});
        assert_eq!(permission_description(turn, tool.clone()), Some(expected));
        assert!(permission_description(Turn::default(), tool).is_none());
    }

    #[test]
    fn direct_permission_arguments_override_cached_data_and_have_the_same_redactions() {
        let mut turn = Turn::default();
        let input = json!({
            "file_path":"old.tsx","env":{"FOO":"PRIVATE"},
            "args":[{"headers":{"X-Key":"PRIVATE"},"apiKey":"PRIVATE","key":"PRIVATE",
                "access_token":"PRIVATE","password":"PRIVATE","command":"API_KEY=PRIVATE build"}],
        });
        turn.record(&json!({"sessionUpdate":"tool_call","toolCallId":"a","rawInput":input}));
        let cached = &turn.tools["a"].input.as_ref().unwrap().description;
        assert!(cached.contains("old.tsx") && !cached.contains("PRIVATE"));
        let mut direct = input;
        direct["file_path"] = json!("new.tsx");
        let details =
            permission_description(turn, json!({"toolCallId":"a","rawInput":direct})).unwrap();
        assert_eq!(details["file_path"], "new.tsx");
        assert!(!details.to_string().contains("PRIVATE"));
        // File systems that ignore case, or HFS+ for the last one, open the same files for these.
        for name in [".env.local", ".ENV", ".Env.Local", "\u{200d}.env"] {
            let env = json!({"file_path":format!("/project/{name}"),"content":"FOO=PRIVATE"});
            assert!(!permission_input(&env).unwrap().description.contains("PRIVATE"), "{name}");
        }
    }

    #[test]
    fn permission_previews_bound_large_inputs_and_release_finished_payloads() {
        let mut turn = Turn::default();
        let input = json!({"file_path":"src/App.tsx", "content":"🎨".repeat(100_000)});
        turn.record(&json!({"sessionUpdate":"tool_call","toolCallId":"a","rawInput":input}));
        let preview = &turn.tools["a"].input.as_ref().unwrap().description;
        assert!(preview.len() <= PERMISSION_INPUT_LIMIT);
        assert!(preview.contains("src/App.tsx") && preview.contains('…'));
        let nested = json!(vec![vec![vec![1; 128]; 32]; 8]);
        assert!(permission_input(&nested).unwrap().description.len() <= PERMISSION_INPUT_LIMIT);
        turn.record(&json!({"toolCallId":"a","status":"completed"}));
        turn.record(&json!({"toolCallId":"b","status":"failed","rawInput":{"path":"x"}}));
        assert_eq!(turn.summary()["completedTools"], 1);
        assert_eq!(turn.summary()["failedTools"], 1);
        assert!(turn.tools.values().all(|call| call.input.is_none()));
        assert!(permission_description(turn, json!({"toolCallId":"a"})).is_none());
    }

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

    #[test]
    fn permission_input_formats_command_arrays_and_cmd_strings_with_redaction() {
        let short_arr = permission_input(&json!({"command": ["npm", "test", "--", "a b"]})).unwrap();
        assert!(short_arr.full_command.is_none());
        let long_arg = "x".repeat(800);
        let long_arr = permission_input(&json!({"command": ["echo", long_arg]})).unwrap();
        assert_eq!(
            long_arr.full_command.as_deref(),
            Some(format!("echo {long_arg}").as_str())
        );

        let prefix = "x".repeat(770);
        let cmd = permission_input(&json!({"cmd": format!("echo {prefix}")})).unwrap();
        assert_eq!(
            cmd.full_command.as_deref(),
            Some(format!("echo {prefix}").as_str())
        );
        assert!(cmd.description.contains('…'));

        for input in [
            json!({"command": ["echo", prefix, "API_KEY=PRIVATE"]}),
            json!({"cmd": format!("echo {prefix}\nAPI_KEY=PRIVATE build")}),
            json!({"command": ["cat", prefix], "path": ".env.local"}),
        ] {
            let parsed = permission_input(&input).unwrap();
            assert!(parsed.full_command.is_none());
            assert!(parsed.description.contains("[oculto]"));
            assert!(!parsed.description.contains("PRIVATE"));
        }

        let big_arr = permission_input(&json!({"command": ["echo", "x".repeat(COMMAND_LIMIT + 1)]}))
            .unwrap();
        assert!(big_arr.full_command.is_none());
        assert!(big_arr.description.contains("acima de 256 KiB"));

        let big_cmd = permission_input(&json!({"cmd": "x".repeat(COMMAND_LIMIT + 1)})).unwrap();
        assert!(big_cmd.full_command.is_none());
        assert!(big_cmd.description.contains("acima de 256 KiB"));
    }

    #[test]
    fn devtools_evaluate_script_matches_all_provider_naming_patterns() {
        let script = format!("() => {{ /* {} */ return document.title; }}", "x".repeat(900));
        for title in [
            "evaluate_script",
            "Calling evaluate_script from chrome-devtools",
            "mcp__chrome-devtools__evaluate_script",
            "chrome-devtools/evaluate_script",
            "chrome_devtools__evaluate_script",
        ] {
            let event = serde_json::to_value(permission_event(
                Turn::default(),
                json!({"toolCallId": "js", "title": title, "rawInput": {"function": script}}),
            ))
            .unwrap();
            assert_eq!(event["full_function"], script, "title={title}");
        }
    }

    #[test]
    fn turn_record_counts_direct_completed_locations_without_marking_reads_as_edits() {
        let mut turn = Turn::default();
        turn.record(&json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "patch1",
            "status": "completed",
            "locations": [{"path": "src/App.tsx"}]
        }));
        assert_eq!(turn.summary()["completedTools"], 1);
        assert_eq!(turn.summary()["changedFiles"], true);

        let mut reads = Turn::default();
        for kind in ["read", "search", "fetch"] {
            reads.record(&json!({
                "sessionUpdate": "tool_call",
                "toolCallId": kind,
                "kind": kind,
                "status": "completed",
                "locations": [{"path": "src/App.tsx"}]
            }));
        }
        reads.record(&json!({
            "sessionUpdate": "tool_call",
            "toolCallId": "read-later",
            "kind": "read"
        }));
        reads.record(&json!({
            "sessionUpdate": "tool_call_update",
            "toolCallId": "read-later",
            "status": "completed",
            "locations": [{"path": "src/App.tsx"}]
        }));
        assert_eq!(reads.summary()["completedTools"], 4);
        assert_eq!(reads.summary()["changedFiles"], false);
    }

    #[test]
    fn on_response_appends_provider_auth_hint_for_auth_errors() {
        for (provider, expected_hint) in [
            (AgentProvider::Devin, "devin auth login"),
            (AgentProvider::ClaudeCode, "claude login"),
            (AgentProvider::Codex, "codex login"),
            (AgentProvider::Custom, "Verifique a CLI configurada"),
        ] {
            let conn = Connection {
                state: Mutex::default(),
                cwd: PathBuf::new(),
                provider,
                area: Mode::Code,
                target_mode: None,
                manual_write_guard: false,
                stdin_tx: mpsc::unbounded_channel().0,
                emit: Arc::new(|_| {}),
            };
            let (tx, mut rx) = oneshot::channel();
            let mut state = State {
                next_id: 7,
                pending: Some(tx),
                ..Default::default()
            };
            conn.on_response(
                &mut state,
                json!({"id": 7, "error": {"code": -32000, "message": "Authentication required"}}),
            );
            let err = rx.try_recv().unwrap().unwrap_err().to_string();
            assert!(err.contains(expected_hint), "provider={provider:?} err={err}");
            assert_eq!(state.last_rpc_error_code, Some(-32000));
        }

        // Structured authRequired flag and specific auth phrases receive hints;
        // generic -32000 failures and non-auth words containing "auth" do not.
        for error in [
            json!({"code": -32000, "data": {"authRequired": true}, "message": "Sign in"}),
            json!({"code": -32000, "authRequired": true, "message": "Error"}),
            json!({"code": -32000, "message": "Not logged in"}),
            json!({"code": -32000, "message": "Invalid api_key"}),
            json!({"code": -32000, "message": "Auth required"}),
        ] {
            let conn = Connection {
                state: Mutex::default(),
                cwd: PathBuf::new(),
                provider: AgentProvider::ClaudeCode,
                area: Mode::Code,
                target_mode: None,
                manual_write_guard: false,
                stdin_tx: mpsc::unbounded_channel().0,
                emit: Arc::new(|_| {}),
            };
            let (tx, mut rx) = oneshot::channel();
            let mut state = State {
                next_id: 9,
                pending: Some(tx),
                ..Default::default()
            };
            conn.on_response(&mut state, json!({"id": 9, "error": error}));
            let err = rx.try_recv().unwrap().unwrap_err().to_string();
            assert!(err.contains("claude login"), "error={error} err={err}");
        }

        for error in [
            json!({"code": -32000, "message": "scripted failure"}),
            json!({"code": -32000, "message": "author not found"}),
            json!({"code": -32000, "message": "authority mismatch"}),
            json!({"code": -32000, "message": "rate limit exceeded"}),
        ] {
            let conn = Connection {
                state: Mutex::default(),
                cwd: PathBuf::new(),
                provider: AgentProvider::ClaudeCode,
                area: Mode::Code,
                target_mode: None,
                manual_write_guard: false,
                stdin_tx: mpsc::unbounded_channel().0,
                emit: Arc::new(|_| {}),
            };
            let (tx, mut rx) = oneshot::channel();
            let mut state = State {
                next_id: 11,
                pending: Some(tx),
                ..Default::default()
            };
            conn.on_response(&mut state, json!({"id": 11, "error": error}));
            let err = rx.try_recv().unwrap().unwrap_err().to_string();
            assert!(!err.contains("claude login"), "error={error} err={err}");
            assert_eq!(state.last_rpc_error_code, Some(-32000));
        }
    }
}
