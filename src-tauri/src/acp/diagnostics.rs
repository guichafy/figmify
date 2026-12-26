//! A disposable ACP client and a separate read-only MCP bridge. No project, events or inference.
use super::{
    client::{AcpClientManager, SessionServers},
    config_store::AdapterTrustStore,
    protocol::{AcpHarnessConfig, AgentProvider, PermissionMode},
    providers,
    turn::Mode,
};
use crate::{
    error::{AppError, AppResult},
    mcp_server::{start_guarded_mcp_bridge, LiveBridgeEndpoint},
    workspace::WorkspaceState,
    ManagedAppState,
};
use parking_lot::Mutex;
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::{atomic::AtomicBool, Arc},
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::Command,
    time::timeout,
};

#[derive(Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Diagnostic {
    pub directories: Vec<String>,
    pub executable: bool,
    pub login: Option<bool>,
    pub acp: bool,
    pub version: Option<String>,
    pub mcp_tools: Option<usize>,
    pub needs_approval: bool,
}

fn unavailable() -> AppError {
    AppError::Acp("Não foi possível preparar o diagnóstico local.".into())
}

fn version(raw: &str) -> Option<String> {
    let v = raw.trim_start_matches('v').split(['-', '+']).next()?;
    let parts = v.split('.').collect::<Vec<_>>();
    ((2..=4).contains(&parts.len())
        && parts
            .iter()
            .all(|n| !n.is_empty() && n.len() <= 5 && n.bytes().all(|c| c.is_ascii_digit())))
    .then(|| v.to_string())
}

async fn check_login(config: &AcpHarnessConfig, cli: &Path, dir: &Path) -> Option<bool> {
    let args = match config.effective_provider() {
        AgentProvider::Devin | AgentProvider::ClaudeCode => ["auth", "status"],
        AgentProvider::Codex => ["login", "status"],
        AgentProvider::Custom => return None,
    };
    let mut command = Command::new(cli);
    command
        .args(args)
        .current_dir(dir)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let status = timeout(Duration::from_secs(6), command.status())
        .await
        .ok()?
        .ok()?;
    match status.code() {
        Some(0) => Some(true),
        Some(1) => Some(false),
        _ => None,
    }
}

async fn probe_mcp(exe: &Path, dir: &Path, bridge: &LiveBridgeEndpoint) -> Option<usize> {
    let mut child = Command::new(exe)
        .args(["--mcp-server", "--read-only", "--bridge-addr", &bridge.addr])
        .env(super::BRIDGE_TOKEN_ENV, &bridge.token)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .ok()?;
    let mut stdin = child.stdin.take()?;
    let mut output = BufReader::new(child.stdout.take()?).lines();
    let messages = [
        json!({"id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"figmify","version":"1"}}}),
        json!({"method":"notifications/initialized"}),
        json!({"id":2,"method":"tools/list","params":{}}),
        json!({"id":3,"method":"tools/call","params":{"name":"list_frames","arguments":{}}}),
    ];
    let mut count = None;
    for mut message in messages {
        message["jsonrpc"] = json!("2.0");
        stdin
            .write_all(format!("{message}\n").as_bytes())
            .await
            .ok()?;
        let Some(id) = message["id"].as_u64() else {
            continue;
        };
        let reply: Value = serde_json::from_str(&output.next_line().await.ok()??).ok()?;
        if reply["id"] != id || reply.get("error").is_some() {
            return None;
        }
        let result = &reply["result"];
        match id {
            1 => {
                result["protocolVersion"].as_str()?;
            }
            2 => {
                let tools = result["tools"].as_array()?;
                if !tools.iter().any(|t| t["name"] == "list_frames")
                    || tools.iter().any(|t| t["name"] == "compose_frame")
                {
                    return None;
                }
                count = Some(tools.len());
            }
            _ => {
                if result["isError"] == true || result["content"][0]["text"] != "[]" {
                    return None;
                }
            }
        }
    }
    drop(stdin);
    child
        .wait()
        .await
        .ok()?
        .success()
        .then_some(count)
        .flatten()
}

pub async fn diagnose(mut config: AcpHarnessConfig, exe: PathBuf) -> AppResult<Diagnostic> {
    config.approve_npx_fallback = false;
    config.permission_mode = Some(PermissionMode::Manual);
    config.attach_mcp_server = true;
    let (dir, trust, mut report, cli) = tokio::task::spawn_blocking({
        let config = config.clone();
        let exe = exe.clone();
        move || {
            let dir = tempfile::tempdir().map_err(|_| unavailable())?;
            let trust = AdapterTrustStore::default_store().map_err(|_| unavailable())?;
            let (report, cli) = providers::diagnostic_paths(&config, &exe, &trust);
            Ok::<_, AppError>((dir, trust, report, cli))
        }
    })
    .await
    .map_err(|_| unavailable())??;
    let bridge = start_guarded_mcp_bridge(
        Arc::new(Mutex::new(WorkspaceState::empty())),
        |_| {},
        Arc::new(AtomicBool::new(false)),
    )
    .await
    .map_err(|_| unavailable())?;
    report.mcp_tools = timeout(Duration::from_secs(8), probe_mcp(&exe, dir.path(), &bridge))
        .await
        .ok()
        .flatten();
    if let Some(cli) = cli {
        report.login = check_login(&config, &cli, dir.path()).await;
    }
    if !report.executable || report.needs_approval {
        return Ok(report);
    }
    let client = AcpClientManager::default();
    let servers = SessionServers {
        bridge: Some((bridge.addr.clone(), bridge.token.clone())),
        read_only: true,
        ..Default::default()
    };
    let connection = client.connect_for_area(
        config,
        Mode::Design,
        dir.path().to_owned(),
        servers,
        &trust,
        Arc::new(|_| {}),
    );
    if let Ok(Ok(info)) = timeout(Duration::from_secs(30), connection).await {
        report.acp = info.connected && info.protocol_version == Some(1) && info.mcp_live;
        report.version = info.agent_version.as_deref().and_then(version);
    }
    client.disconnect().await;
    Ok(report)
}

#[tauri::command]
pub(crate) async fn diagnose_agent(
    config: AcpHarnessConfig,
    state: tauri::State<'_, ManagedAppState>,
) -> AppResult<Diagnostic> {
    let _turn = state.reserve_turn()?;
    diagnose(config, std::env::current_exe().map_err(|_| unavailable())?).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_is_numeric_only() {
        assert_eq!(version("v1.2.3-alpha").as_deref(), Some("1.2.3"));
        for raw in ["1.2.3 text", "1.2.3/extra", "other", "1..3", "123456789"] {
            assert!(version(raw).is_none());
        }
    }
}
