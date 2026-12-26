//! Opt-in HTTP transport for the local CLI. Unlike the ACP bridge it has no
//! editing gate, repository tools, Chrome access or fallback to snapshots.
use super::*;
use crate::acp::config_store::{data_file_path, write_private_atomic};
use crate::error::{AppError, AppResult};
use axum::{
    body::to_bytes,
    extract::{Request, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use std::sync::Weak;

const FILE: &str = "mcp-live-v1.json";
const MAX_REQUEST: usize = 64 * 1024;
const ALLOWED: &[&str] = &[
    "list_documents",
    "list_frames",
    "query_nodes",
    "lint_document",
    "render_frame_svg",
    "get_frame_ir",
    "get_implementation_context",
    "get_image_asset",
    "audit_ds_coverage",
    "list_variable_collections",
];

#[derive(Serialize, Deserialize)]
struct Connection {
    port: u16,
    token: String,
}

impl Connection {
    fn read(path: &Path) -> Option<Self> {
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > 1024 {
            return None;
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o077 != 0 {
                return None;
            }
        }
        let info: Self = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        (info.port != 0 && Uuid::parse_str(&info.token).is_ok()).then_some(info)
    }
}

pub(super) struct Server {
    task: tokio::task::JoinHandle<()>,
    path: PathBuf,
    session: Arc<Connection>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
        // An independent window may have enabled its own session since ours.
        if Connection::read(&self.path).is_some_and(|c| c.token == self.session.token) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

struct Endpoint {
    workspace: Weak<Mutex<WorkspaceState>>,
    session: Arc<Connection>,
    pending: tokio::sync::Semaphore,
}

async fn open(workspace: &Arc<Mutex<WorkspaceState>>, path: PathBuf) -> AppResult<Server> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let session = Arc::new(Connection {
        port: listener.local_addr()?.port(),
        token: Uuid::new_v4().to_string(),
    });
    let state = Arc::new(Endpoint {
        workspace: Arc::downgrade(workspace),
        session: session.clone(),
        pending: tokio::sync::Semaphore::new(8),
    });
    let app = Router::new().route("/mcp", post(handle)).with_state(state);
    let file = path.clone();
    let descriptor = serde_json::to_vec(&*session)?;
    tokio::task::spawn_blocking(move || write_private_atomic(&file, &descriptor))
        .await
        .map_err(|_| AppError::InvalidInput("Falha ao configurar a conexão local.".into()))??;
    let task = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    Ok(Server {
        task,
        path,
        session,
    })
}

#[tauri::command]
pub(crate) async fn set_external_mcp(
    state: tauri::State<'_, crate::ManagedAppState>,
    enabled: bool,
) -> AppResult<bool> {
    if !enabled {
        state.workspace.lock().mcp.external = None;
        return Ok(false);
    }
    let _turn = state
        .turn
        .try_lock()
        .map_err(|_| AppError::InvalidInput("Aguarde o fim do turno atual.".into()))?;
    {
        let ws = state.workspace.lock();
        if ws.target_repo_path.is_none() {
            return Err(AppError::InvalidInput("Abra um projeto primeiro.".into()));
        }
        if ws.mcp.external.is_some() {
            return Ok(true);
        }
    }
    let endpoint = open(&state.workspace, data_file_path(FILE)?)
        .await
        .map_err(|_| AppError::InvalidInput("Não foi possível iniciar o servidor local.".into()))?;
    state.workspace.lock().mcp.external = Some(endpoint);
    Ok(true)
}

async fn handle(
    State(state): State<Arc<Endpoint>>,
    request: Request,
) -> Result<Response, StatusCode> {
    let headers = request.headers();
    let host = format!("127.0.0.1:{}", state.session.port);
    let matches_one = |key: &str, value: &str| {
        let mut all = headers.get_all(key).iter();
        all.next().is_some_and(|v| v == value) && all.next().is_none()
    };
    if !matches_one("host", &host)
        || request.uri().authority().is_some()
        || (headers.contains_key("origin") && !matches_one("origin", &format!("http://{host}")))
    {
        return Err(StatusCode::FORBIDDEN);
    }
    if !matches_one("authorization", &format!("Bearer {}", state.session.token)) {
        return Err(StatusCode::UNAUTHORIZED);
    }
    if !headers
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.split(';').next() == Some("application/json"))
    {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    let _permit = state
        .pending
        .try_acquire()
        .map_err(|_| StatusCode::TOO_MANY_REQUESTS)?;
    let bytes = tokio::time::timeout(
        Duration::from_secs(5),
        to_bytes(request.into_body(), MAX_REQUEST),
    )
    .await
    .map_err(|_| StatusCode::REQUEST_TIMEOUT)?
    .map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    let req: Value = serde_json::from_slice(&bytes).map_err(|_| StatusCode::BAD_REQUEST)?;
    let context = state.clone();
    tokio::task::spawn_blocking(move || {
        let ws = context.workspace.upgrade().ok_or(StatusCode::GONE)?;
        let mut ws = ws.lock();
        // A keep-alive connection can outlive the listener or a project switch.
        if !ws.mcp.external.as_ref().is_some_and(|s| Arc::ptr_eq(&s.session,&context.session)) {
            return Err(StatusCode::GONE);
        }
        let method = req["method"].as_str().ok_or(StatusCode::BAD_REQUEST)?;
        if req["jsonrpc"] != "2.0" { return Err(StatusCode::BAD_REQUEST); }
        let Some(id) = req.get("id") else { return Ok(StatusCode::ACCEPTED.into_response()) };
        if !id.is_string() && !id.is_number() { return Err(StatusCode::BAD_REQUEST); }
        let params = &req["params"];
        let result = match method {
            "initialize" => {
                let mut result = initialize_result(params,true);
                result["instructions"] = json!("Read-only design access. List frames, then pass explicit docId and nodeId. No filesystem or browser operations.");
                result
            }
            "ping" => json!({}),
            "tools/list" => {
                let mut tools = schemas_for(Access::ReadOnly);
                tools.as_array_mut().unwrap().retain(|t| t["name"].as_str().is_some_and(|n| ALLOWED.contains(&n)));
                json!({"tools":tools})
            }
            "tools/call" => {
                let name = params["name"].as_str().ok_or(StatusCode::BAD_REQUEST)?;
                let empty = json!({});
                let args = params.get("arguments").unwrap_or(&empty);
                let started = std::time::Instant::now();
                let output = if ALLOWED.contains(&name) {
                    dispatch(&mut ws,name,args,Access::ReadOnly).map(|(body,_)|body)
                } else { Err("Tool unavailable in the read-only session.".into()) };
                activity::record(&mut ws,"external",name,args,started,output.is_ok(),false);
                tool_result(name,output)
            }
            _ => return Ok(Json(json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Unknown method"}})).into_response()),
        };
        Ok(Json(json!({"jsonrpc":"2.0","id":id,"result":result})).into_response())
    }).await.map_err(|_|StatusCode::INTERNAL_SERVER_ERROR)?
}

/// Proxy one explicitly enabled desktop session. Never reconnect a running client
/// to another project, follow redirects or forward local credentials to a proxy.
pub async fn stdio() -> Result<(), &'static str> {
    let path = data_file_path(FILE).map_err(|_| "Pasta de dados indisponível.")?;
    proxy(
        &path,
        TokioBufReader::new(tokio::io::stdin()),
        tokio::io::stdout(),
    )
    .await
}

async fn proxy(
    path: &Path,
    mut input: impl tokio::io::AsyncBufRead + Unpin,
    mut out: impl tokio::io::AsyncWrite + Unpin,
) -> Result<(), &'static str> {
    let info = Connection::read(path).ok_or("Ative o MCP externo nas configurações do Figmify.")?;
    let url = format!("http://127.0.0.1:{}/mcp", info.port);
    let failed = "Sessão MCP local indisponível. Reconecte o cliente.";
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(30))
        .build()
        .map_err(|_| failed)?;
    loop {
        let mut line = Vec::new();
        let n = (&mut input)
            .take(MAX_REQUEST as u64 + 3)
            .read_until(b'\n', &mut line)
            .await
            .map_err(|_| failed)?;
        if n == 0 {
            return Ok(());
        }
        if line.ends_with(b"\n") {
            line.pop();
            if line.ends_with(b"\r") {
                line.pop();
            }
        }
        if line.len() > MAX_REQUEST {
            return Err("Pedido MCP muito grande.");
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        if !Connection::read(path)
            .is_some_and(|current| current.token == info.token && current.port == info.port)
        {
            return Err(failed);
        }
        let response = client
            .post(&url)
            .bearer_auth(&info.token)
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream")
            .body(line)
            .send()
            .await
            .map_err(|_| failed)?;
        if response.status() == StatusCode::ACCEPTED {
            continue;
        }
        if response.status() != StatusCode::OK {
            return Err(failed);
        }
        let reply = response.json::<Value>().await.map_err(|_| failed)?;
        out.write_all(format!("{reply}\n").as_bytes())
            .await
            .map_err(|_| failed)?;
        out.flush().await.map_err(|_| failed)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    #[ignore = "binds a loopback listener"]
    async fn external_session_is_scoped_authenticated_and_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session");
        let ws = Arc::new(Mutex::new(WorkspaceState::initialize_with_sample()));
        assert!(ws.lock().mcp.external.is_none());
        let server = open(&ws, path.clone()).await.unwrap();
        ws.lock().mcp.external = Some(server);
        let info = Connection::read(&path).unwrap();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let url = format!("http://127.0.0.1:{}/mcp", info.port);
        let post = |method: &str, params: Value| {
            client.post(&url).json(&json!({
                "jsonrpc":"2.0", "id":1, "method":method,"params":params
            }))
        };
        let ping = || post("ping", json!({})).bearer_auth(&info.token);
        assert_eq!(
            post("ping", json!({})).send().await.unwrap().status(),
            StatusCode::UNAUTHORIZED
        );
        for (name, value) in [("origin", "null"), ("host", "example.org")] {
            assert_eq!(
                ping().header(name, value).send().await.unwrap().status(),
                StatusCode::FORBIDDEN
            );
        }
        let rpc = |method: &str, args: Value| {
            let request = post(method, args).bearer_auth(&info.token);
            async move { request.send().await.unwrap().json::<Value>().await.unwrap()["result"].clone() }
        };
        let init = rpc("initialize", json!({"protocolVersion":"2025-06-18"})).await;
        assert_eq!(init["protocolVersion"], "2025-06-18");
        let tools = rpc("tools/list", json!({})).await;
        assert_eq!(tools["tools"].as_array().unwrap().len(), ALLOWED.len());
        let input = [
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            json!({"jsonrpc":"2.0","id":"docs","method":"tools/call","params":{"name":"list_documents","arguments":{}}}),
        ].map(|message| message.to_string()).join("\r\n");
        let mut output = Vec::new();
        proxy(&path, input.as_bytes(), &mut output).await.unwrap();
        let output = String::from_utf8(output).unwrap();
        assert!(!output.contains(&info.token));
        let replies: Vec<Value> = output
            .lines()
            .map(|s| serde_json::from_str(s).unwrap())
            .collect();
        assert_eq!(replies.len(), 2);
        assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(replies[1]["id"], "docs");
        assert!(replies[1]["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains(&ws.lock().documents[1].id));
        assert!(proxy(&path, &vec![b' '; MAX_REQUEST + 1][..], Vec::new())
            .await
            .is_err());
        let doc_id = ws.lock().documents[1].id.clone();
        let frames = rpc(
            "tools/call",
            json!({"name":"query_nodes","arguments":{"docId":doc_id,"query":"//FRAME","limit":1}}),
        )
        .await;
        assert!(frames["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("nodeId"));
        for tool in ["update_node", "batch", "save_fig_document", COMPARE_PREVIEW] {
            let result = rpc("tools/call", json!({"name":tool,"arguments":{}})).await;
            assert_eq!(result["isError"], true);
        }
        assert!(ws.lock().history.by_doc.values().all(|h| !h.status().dirty));
        ws.lock().mcp = Default::default();
        assert!(!path.exists());
        if let Ok(reply) = ping().send().await {
            assert!(!reply.status().is_success());
        }
    }
}
