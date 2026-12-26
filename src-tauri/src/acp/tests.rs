//! End-to-end stdio tests using an isolated child test binary. No CLI, internet or
//! external credentials are required.
use super::client::{AcpClientManager, EventEmitter, SessionServers};
use super::config_store::AdapterTrustStore;
use super::protocol::{AcpHarnessConfig, AcpUiEvent, AgentProvider, PermissionMode};
use super::turn::Mode;
use crate::workspace::WorkspaceState;
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;
use tokio::{sync::mpsc, time::timeout};

#[test]
fn stdio_fixture() {
    // A fresh subprocess runs only this test. Separate any libtest progress output
    // from the first NDJSON message.
    if std::env::var_os("FIGMIFY_TEST_STDIO").is_some() {
        println!();
        if let Ok(area @ ("code" | "design")) = std::env::var("FIGMIFY_TEST_STDIO").as_deref() {
            let mut lines = std::io::stdin().lines();
            lines.next().unwrap().unwrap();
            println!("{}", json!({"id":1,"result":{"protocolVersion":1}}));
            let session: serde_json::Value =
                serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap();
            let servers = session["params"]["mcpServers"].as_array().unwrap();
            let read_only = servers[0]["args"]
                .as_array()
                .unwrap()
                .iter()
                .any(|arg| arg == "--read-only");
            assert_eq!(read_only, area == "code");
            if area == "code" {
                assert_eq!(servers.len(), 2);
                assert_eq!(servers[1]["name"], "chrome-devtools");
            } else {
                assert_eq!(servers.len(), 1);
            }
            println!("{}", json!({"id":2,"result":{"sessionId":area}}));
            lines.next();
            return;
        }
        if let Ok(script @ ("refuse-prompt" | "answer-prompt" | "empty-prompt" | "wait-for-cancel")) =
            std::env::var("FIGMIFY_TEST_STDIO").as_deref()
        {
            let mut lines = std::io::stdin().lines();
            let mut next = || lines.next().map(|line| line.unwrap());
            next().unwrap();
            println!("{}", json!({"id":1,"result":{"protocolVersion":1}}));
            next().unwrap();
            println!("{}", json!({"id":2,"result":{"sessionId":"session"}}));
            // Every prompt gets the next id; keep serving until the client hangs up.
            let mut id = 3;
            while let Some(line) = next() {
                if !line.contains("session/prompt") {
                    continue;
                }
                if script == "refuse-prompt" {
                    println!("{}", json!({"id":id,"error":{"code":-32000,"message":"scripted failure"}}));
                } else if script == "empty-prompt" {
                    let update = |update| println!("{}", json!({"method":"session/update","params":{"sessionId":"session","update":update}}));
                    let thought = || json!({"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"PRIVATE THOUGHT"}});
                    update(thought());
                    update(thought());
                    update(json!({"sessionUpdate":"tool_call","toolCallId":"read","title":"Read","kind":"read","status":"completed"}));
                    update(thought());
                    println!("{}", json!({"id":id,"error":{"code":-32021,"message":"The model ended its turn without a response. Send a message to continue."}}));
                } else if script == "answer-prompt" {
                    println!("{}", json!({"id":id,"result":{"stopReason":"end_turn"}}));
                } else {
                    while !next().unwrap().contains("session/cancel") {}
                    println!("{}", json!({"id":id,"result":{"stopReason":"cancelled"}}));
                }
                id += 1;
            }
            return;
        }
        if std::env::var("FIGMIFY_TEST_STDIO").as_deref() == Ok("force-write") {
            // A non-compliant external agent attempts to edit code in a Design turn.
            let mut lines = std::io::stdin().lines();
            for response in [
                json!({"id":1,"result":{"protocolVersion":1}}),
                json!({"id":2,"result":{"sessionId":"session"}}),
                json!({"id":100,"method":"fs/write_text_file","params":{"sessionId":"session","path":"unauthorized.txt","content":"no"}}),
            ] {
                lines.next().unwrap().unwrap();
                println!("{response}");
            }
            let reply = lines.next().unwrap().unwrap();
            assert!(reply.contains("Design turns"));
            println!("{}", json!({"id":3,"result":{"stopReason":"end_turn"}}));
            return;
        }
        if std::env::var("FIGMIFY_TEST_STDIO").as_deref() == Ok("details") {
            let mut lines = std::io::stdin().lines();
            let update = |id: &str, data: serde_json::Value| {
                println!(
                    "{}",
                    json!({"method":"session/update","params":{"sessionId":id,"update":data}})
                );
            };
            lines.next().unwrap().unwrap();
            println!(
                "{}",
                json!({"id":1,"result":{"protocolVersion":1,"agentCapabilities":{"_meta":{"credential":"PRIVATE"}}}})
            );
            lines.next().unwrap().unwrap();
            update(
                "other",
                json!({"sessionUpdate":"usage_update","size":10,"used":2}),
            );
            update(
                "s",
                json!({"sessionUpdate":"available_commands_update","availableCommands":[{"name":"review","_meta":{"cognition.ai/category":"Skills","auth":"PRIVATE"}}]}),
            );
            update(
                "s",
                json!({"sessionUpdate":"session_info_update","_meta":{"cognition.ai/activatedPlugins":[{"name":"p","resources":{"skills":[{"name":"review","path":"PRIVATE"}]}}]}}),
            );
            println!(
                "{}",
                json!({"id":2,"result":{"sessionId":"s","configOptions":[
                {"id":"model","type":"select","currentValue":"m1","options":[{"group":"g","name":"Group","options":[{"value":"m1","name":"Model 1","_meta":{"token":"PRIVATE"}}]}]},
                {"id":"api_key","type":"select","currentValue":"PRIVATE"}]}})
            );
            lines.next().unwrap().unwrap();
            update(
                "s",
                json!({"sessionUpdate":"config_option_update","configOptions":[{"id":"model","type":"select","currentValue":"m2"}]}),
            );
            update(
                "s",
                json!({"sessionUpdate":"available_commands_update","availableCommands":[]}),
            );
            update(
                "s",
                json!({"sessionUpdate":"usage_update","used":250,"size":1000}),
            );
            update(
                "other",
                json!({"sessionUpdate":"usage_update","used":10,"size":12}),
            );
            println!("{}", json!({"id":3,"result":{"stopReason":"end_turn"}}));
            lines.next();
            return;
        }
        if let Ok(variant) = std::env::var("FIGMIFY_TEST_STDIO") {
            if run_provider_fixture(&variant) {
                return;
            }
        }
        super::mock_agent::run_mock_acp_agent_stdio();
    }
}

fn run_provider_fixture(variant: &str) -> bool {
    use std::io::Write;
    let send = |val: serde_json::Value| {
        println!("{val}");
        let _ = std::io::stdout().flush();
    };
    let mut lines = std::io::stdin().lines();
    let mut next_msg = || -> Option<serde_json::Value> {
        let line = lines.next()?.ok()?;
        serde_json::from_str(&line).ok()
    };

    match variant {
        "claude-code-design" => {
            assert!(!std::env::args().any(|arg| arg == "--model"));
            let init = next_msg().unwrap();
            assert_eq!(init["method"], "initialize");
            assert_eq!(init["params"]["clientCapabilities"]["fs"]["writeTextFile"], false);
            send(json!({"id": init["id"], "result": {"protocolVersion": 1}}));

            let new_sess = next_msg().unwrap();
            assert_eq!(new_sess["method"], "session/new");
            let opts = &new_sess["params"]["_meta"]["claudeCode"]["options"];
            assert_eq!(opts["allowDangerouslySkipPermissions"], false);
            assert_eq!(
                opts["disallowedTools"],
                json!(["Bash", "Edit", "Write", "NotebookEdit"])
            );
            send(json!({
                "method": "session/update",
                "params": {
                    "sessionId": "cc-design",
                    "update": {
                        "sessionUpdate": "available_commands_update",
                        "availableCommands": [{"name": "design-check", "description": "Verifica o Canvas"}]
                    }
                }
            }));
            let make_opts = |mode: &str, model: &str| {
                json!([
                    {"id": "mode", "category": "mode", "type": "select", "currentValue": mode, "options": [
                        {"value": "default", "name": "Default"},
                        {"value": "acceptEdits", "name": "Accept edits"},
                        {"value": "auto", "name": "Auto"},
                        {"value": "bypassPermissions", "name": "Bypass"}
                    ]},
                    {"id": "model", "category": "model", "type": "select", "currentValue": model, "options": [
                        {"value": "claude-opus-4", "name": "Opus 4"},
                        {"value": "claude-sonnet-4-6", "name": "Sonnet 4.6"}
                    ]}
                ])
            };
            send(json!({
                "id": new_sess["id"],
                "result": {"sessionId": "cc-design", "configOptions": make_opts("acceptEdits", "claude-opus-4")}
            }));

            let set_mode = next_msg().unwrap();
            assert_eq!(set_mode["method"], "session/set_config_option");
            assert!(set_mode["params"].get("type").is_none());
            assert_eq!(set_mode["params"]["configId"], "mode");
            assert_eq!(set_mode["params"]["value"], "default");
            send(json!({
                "id": set_mode["id"],
                "result": {"configOptions": make_opts("default", "claude-opus-4")}
            }));

            let set_model = next_msg().unwrap();
            assert_eq!(set_model["method"], "session/set_config_option");
            assert!(set_model["params"].get("type").is_none());
            assert_eq!(set_model["params"]["configId"], "model");
            assert_eq!(set_model["params"]["value"], "claude-sonnet-4-6");
            send(json!({
                "id": set_model["id"],
                "result": {"configOptions": make_opts("default", "claude-sonnet-4-6")}
            }));

            let prompt = next_msg().unwrap();
            assert_eq!(prompt["method"], "session/prompt");
            send(json!({
                "id": 99,
                "method": "fs/write_text_file",
                "params": {"sessionId": "cc-design", "path": "unauthorized.txt", "content": "no"}
            }));
            let write_reply = next_msg().unwrap();
            assert!(write_reply["error"]["message"]
                .as_str()
                .unwrap()
                .contains("Design turns"));
            send(json!({"id": prompt["id"], "result": {"stopReason": "end_turn"}}));
            let _ = next_msg();
            true
        }
        "claude-code-code" | "claude-code-code-bypass" => {
            let is_bypass = variant == "claude-code-code-bypass";
            let init = next_msg().unwrap();
            assert_eq!(init["method"], "initialize");
            assert_eq!(init["params"]["clientCapabilities"]["fs"]["writeTextFile"], true);
            send(json!({"id": init["id"], "result": {"protocolVersion": 1}}));

            let new_sess = next_msg().unwrap();
            assert_eq!(new_sess["method"], "session/new");
            if is_bypass {
                assert!(new_sess["params"].get("_meta").is_none());
            } else {
                let opts = &new_sess["params"]["_meta"]["claudeCode"]["options"];
                assert_eq!(opts["allowDangerouslySkipPermissions"], false);
                assert!(opts.get("disallowedTools").is_none());
            }
            let mut mode = "default".to_owned();
            let mut model = "claude-opus-4".to_owned();
            let mut effort = "medium".to_owned();
            let mut fast = false;
            let make_opts = |mode: &str, model: &str, effort: &str, fast: bool| {
                json!([
                    {"id": "mode", "category": "mode", "type": "select", "currentValue": mode, "options": [
                        {"value": "default", "name": "Default"},
                        {"value": "acceptEdits", "name": "Accept edits"},
                        {"value": "auto", "name": "Auto"},
                        {"value": "bypassPermissions", "name": "Bypass"}
                    ]},
                    {"id": "model", "category": "model", "type": "select", "currentValue": model, "options": [
                        {"value": "claude-opus-4", "name": "Opus 4"},
                        {"value": "claude-sonnet-4-6", "name": "Sonnet 4.6"}
                    ]},
                    {"id": "effort", "type": "select", "currentValue": effort, "options": [
                        {"value": "medium", "name": "Medium"},
                        {"value": "high", "name": "High"}
                    ]},
                    {"id": "fast", "type": "boolean", "currentValue": fast}
                ])
            };
            send(json!({
                "id": new_sess["id"],
                "result": {"sessionId": "cc-code", "configOptions": make_opts(&mode, &model, &effort, fast)}
            }));
            while let Some(msg) = next_msg() {
                if msg["method"] == "session/set_config_option" {
                    let config_id = msg["params"]["configId"].as_str().unwrap();
                    match config_id {
                        "mode" => {
                            assert!(msg["params"].get("type").is_none());
                            mode = msg["params"]["value"].as_str().unwrap().to_owned();
                        }
                        "model" => {
                            assert!(msg["params"].get("type").is_none());
                            model = msg["params"]["value"].as_str().unwrap().to_owned();
                        }
                        "effort" => {
                            assert!(msg["params"].get("type").is_none());
                            effort = msg["params"]["value"].as_str().unwrap().to_owned();
                        }
                        "fast" => {
                            assert_eq!(msg["params"]["type"], "boolean");
                            fast = msg["params"]["value"].as_bool().unwrap();
                        }
                        other => panic!("unexpected configId: {other}"),
                    }
                    send(json!({
                        "id": msg["id"],
                        "result": {"configOptions": make_opts(&mode, &model, &effort, fast)}
                    }));
                }
            }
            true
        }
        "codex-auth-design" => {
            assert_eq!(std::env::var("CODEX_API_KEY").as_deref(), Ok("sk-PRIVATE-KEY"));
            assert_eq!(std::env::var("INITIAL_AGENT_MODE").as_deref(), Ok("read-only"));
            let init = next_msg().unwrap();
            assert_eq!(init["method"], "initialize");
            assert_eq!(init["params"]["clientCapabilities"]["fs"]["writeTextFile"], false);
            send(json!({
                "id": init["id"],
                "result": {
                    "protocolVersion": 1,
                    "authMethods": [{"id": "api-key", "name": "API Key"}]
                }
            }));

            let auth = next_msg().unwrap();
            assert_eq!(auth["method"], "authenticate");
            assert_eq!(auth["params"], json!({"methodId": "api-key"}));
            assert!(!auth.to_string().contains("sk-PRIVATE-KEY"));
            send(json!({"id": auth["id"], "result": {}}));

            let new_sess = next_msg().unwrap();
            assert_eq!(new_sess["method"], "session/new");
            assert_eq!(new_sess["params"]["_meta"]["mcpStartupAwaitTimeoutMs"], 5000);
            let make_opts = |mode: &str, model: &str| {
                json!([
                    {"id": "mode", "category": "mode", "type": "select", "currentValue": mode, "options": [
                        {"value": "read-only", "name": "Read only"},
                        {"value": "workspace-write", "name": "Workspace write"},
                        {"value": "agent", "name": "Agent"},
                        {"value": "agent-full-access", "name": "Full access"}
                    ]},
                    {"id": "model", "category": "model", "type": "select", "currentValue": model, "options": [
                        {"value": "gpt-5", "name": "GPT-5"},
                        {"value": "gpt-5-codex", "name": "GPT-5 Codex"}
                    ]}
                ])
            };
            send(json!({
                "id": new_sess["id"],
                "result": {"sessionId": "cx-design", "configOptions": make_opts("workspace-write", "gpt-5")}
            }));

            let set_mode = next_msg().unwrap();
            assert_eq!(set_mode["method"], "session/set_config_option");
            assert!(set_mode["params"].get("type").is_none());
            assert_eq!(set_mode["params"]["value"], "read-only");
            send(json!({
                "id": set_mode["id"],
                "result": {"configOptions": make_opts("read-only", "gpt-5")}
            }));

            let set_model = next_msg().unwrap();
            assert_eq!(set_model["method"], "session/set_config_option");
            assert!(set_model["params"].get("type").is_none());
            assert_eq!(set_model["params"]["value"], "gpt-5-codex");
            send(json!({
                "id": set_model["id"],
                "result": {"configOptions": make_opts("read-only", "gpt-5-codex")}
            }));
            let _ = next_msg();
            true
        }
        "codex-code" | "codex-code-shadcn" => {
            let expected_mode = std::env::var("FIGMIFY_TEST_EXPECTED_MODE").unwrap();
            let init = next_msg().unwrap();
            assert_eq!(init["method"], "initialize");
            assert_eq!(init["params"]["clientCapabilities"]["fs"]["writeTextFile"], true);
            send(json!({"id": init["id"], "result": {"protocolVersion": 1}}));

            let new_sess = next_msg().unwrap();
            assert_eq!(new_sess["method"], "session/new");
            if variant == "codex-code-shadcn" {
                let servers = new_sess["params"]["mcpServers"].as_array().unwrap();
                assert_eq!(servers.len(), 1);
                assert_eq!(servers[0]["name"], "shadcn");
                assert_eq!(new_sess["params"]["_meta"]["mcpStartupAwaitTimeoutMs"], 30000);
            } else {
                assert_eq!(new_sess["params"]["_meta"]["mcpStartupAwaitTimeoutMs"], 5000);
            }
            let make_opts = |mode: &str| {
                json!([
                    {"id": "mode", "category": "mode", "type": "select", "currentValue": mode, "options": [
                        {"value": "read-only", "name": "Read only"},
                        {"value": "workspace-write", "name": "Workspace write"},
                        {"value": "agent", "name": "Agent"},
                        {"value": "agent-full-access", "name": "Full access"}
                    ]},
                    {"id": "model", "category": "model", "type": "select", "currentValue": "gpt-5", "options": [
                        {"value": "gpt-5", "name": "GPT-5"}
                    ]}
                ])
            };
            send(json!({
                "id": new_sess["id"],
                "result": {"sessionId": "cx-code", "configOptions": make_opts("read-only")}
            }));

            let set_mode = next_msg().unwrap();
            assert_eq!(set_mode["method"], "session/set_config_option");
            assert!(set_mode["params"].get("type").is_none());
            assert_eq!(set_mode["params"]["value"], expected_mode);
            send(json!({
                "id": set_mode["id"],
                "result": {"configOptions": make_opts(&expected_mode)}
            }));
            let _ = next_msg();
            true
        }
        "codex-mcp-fail-figmify" | "codex-mcp-fail-devtools" | "codex-mcp-fail-shadcn" => {
            let failing_tool = if variant == "codex-mcp-fail-shadcn" {
                "mcp__shadcn__startup"
            } else if variant == "codex-mcp-fail-figmify" {
                "mcp__figmify__startup"
            } else {
                "mcp__chrome-devtools__startup"
            };
            let init = next_msg().unwrap();
            send(json!({"id": init["id"], "result": {"protocolVersion": 1}}));
            let new_sess = next_msg().unwrap();
            let shadcn = variant == "codex-mcp-fail-shadcn";
            assert_eq!(new_sess["params"]["_meta"]["mcpStartupAwaitTimeoutMs"], if shadcn { 30000 } else { 5000 });
            if shadcn {
                let servers = new_sess["params"]["mcpServers"].as_array().unwrap();
                assert_eq!(servers.len(), 2);
                assert_eq!(servers[0]["name"], "figmify");
                assert_eq!(servers[1]["name"], "shadcn");
            }
            send(json!({
                "method": "session/update",
                "params": {
                    "sessionId": "cx-fail",
                    "update": {
                        "sessionUpdate": "tool_call",
                        "toolCallId": "startup-1",
                        "title": failing_tool,
                        "status": "failed"
                    }
                }
            }));
            let mode = std::env::var("FIGMIFY_TEST_EXPECTED_MODE").unwrap_or_else(|_| "read-only".into());
            send(json!({
                "id": new_sess["id"],
                "result": {
                    "sessionId": "cx-fail",
                    "configOptions": [
                        {"id": "mode", "category": "mode", "type": "select", "currentValue": mode, "options": [
                            {"value": "read-only", "name": "Read only"},
                            {"value": "workspace-write", "name": "Workspace write"}
                        ]}
                    ]
                }
            }));
            let _ = next_msg();
            true
        }
        "custom-agent" => {
            let init = next_msg().unwrap();
            send(json!({"id": init["id"], "result": {"protocolVersion": 1}}));
            let new_sess = next_msg().unwrap();
            assert_eq!(new_sess["method"], "session/new");
            assert!(new_sess["params"].get("_meta").is_none());
            send(json!({
                "id": new_sess["id"],
                "result": {
                    "sessionId": "custom",
                    "modes": {"currentModeId": "ask", "availableModes": [{"id": "ask"}, {"id": "code"}]}
                }
            }));
            while let Some(msg) = next_msg() {
                assert_ne!(msg["method"], "session/set_mode");
                assert_ne!(msg["method"], "session/set_config_option");
                if msg["method"] == "session/prompt" {
                    send(json!({"id": msg["id"], "result": {"stopReason": "end_turn"}}));
                }
            }
            true
        }
        _ => false,
    }
}

pub(crate) fn config() -> AcpHarnessConfig {
    AcpHarnessConfig {
        binary: std::env::current_exe()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
        args: vec![
            "--exact".into(),
            "acp::tests::stdio_fixture".into(),
            "--nocapture".into(),
        ],
        env: [("FIGMIFY_TEST_STDIO".into(), "1".into())].into(),
        ..Default::default()
    }
}

async fn permission(rx: &mut mpsc::UnboundedReceiver<AcpUiEvent>) -> (String, String) {
    let mut transcript = String::new();
    loop {
        match rx.recv().await.expect("event stream closed") {
            AcpUiEvent::PermissionRequest { request_id, .. } => return (request_id, transcript),
            AcpUiEvent::SessionUpdate {
                update_type,
                text: Some(text),
                ..
            } if update_type == "agent_message_chunk" => transcript.push_str(&text),
            AcpUiEvent::RawWireLog { payload, .. } => assert!(!payload.contains("PRIVATE")),
            _ => {}
        }
    }
}

#[tokio::test]
async fn streamed_preview_permission_and_turn_results_roundtrip() {
    timeout(Duration::from_secs(12), async {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().to_owned();
        let ws = WorkspaceState::legacy_fixture();
        let snapshot = repo.join("PRIVATE.json");
        crate::mcp_server::persist_standalone_snapshot(&ws, &snapshot).unwrap();
        let doc = ws.documents.last().unwrap();
        let frame = &doc.pages[0].children[0];
        let prompt = format!(
            "PRIVATE\nFigmify target: {}",
            json!({"docId":doc.id,"nodeId":frame.id})
        );
        let (tx, mut rx) = mpsc::unbounded_channel();
        let emit: EventEmitter = Arc::new(move |event| {
            let _ = tx.send(event);
        });
        let client = Arc::new(AcpClientManager::default());
        let session = client
            .connect(config(), repo.clone(), Some(snapshot), None, emit.clone())
            .await
            .unwrap();
        assert!(session.connected && session.mcp_attached);
        assert_eq!(session.details.model(), Some("figmify-local"));
        assert!(session
            .details
            .mcp_tools
            .iter()
            .any(|name| name == "get_project_skills"));
        assert!(!session
            .details
            .mcp_tools
            .iter()
            .any(|name| name == "compose_frame"));

        // Cancel while Code is rendering its baseline, before session/prompt.
        let preparation = client.cancellation();
        client.cancel_turn().await.unwrap();
        let cancelled = client
            .send_prepared_prompt(
                "Audite a seleção sem editar arquivos.".to_string(),
                emit.clone(),
                &preparation,
            )
            .await
            .unwrap();
        assert_eq!(cancelled["stopReason"], "cancelled");
        assert_eq!(cancelled["figmify"]["completedTools"], 0);

        let review = client
            .send_prompt(
                format!("Audite a seleção sem editar arquivos.\n\n{prompt}"),
                emit.clone(),
            )
            .await
            .unwrap();
        assert_eq!(review["figmify"]["completedTools"], 1);
        assert!(review["figmify"]["filesWritten"]
            .as_array()
            .unwrap()
            .is_empty());
        let mut reviewed = false;
        while let Ok(event) = rx.try_recv() {
            match event {
                AcpUiEvent::SessionUpdate {
                    text: Some(text), ..
                } => reviewed |= text.contains("Revisão local de"),
                AcpUiEvent::RawWireLog { payload, .. } => assert!(!payload.contains("PRIVATE")),
                AcpUiEvent::PermissionRequest { .. } => panic!("review cannot request a write"),
                _ => {}
            }
        }
        assert!(reviewed);

        let start = || {
            let client = client.clone();
            let emit = emit.clone();
            let prompt = prompt.clone();
            tokio::spawn(async move { client.send_prompt(prompt, emit).await })
        };
        let first = start();
        let (key, transcript) = permission(&mut rx).await;
        assert!(transcript.contains("camadas do Figma"));
        assert!(transcript.contains("Olá, Guilherme"));
        assert!(transcript.contains("linear-gradient("));
        assert!(transcript.contains("<path d="));
        assert!(transcript.contains("```html"));
        assert!(transcript.contains("```tsx"));
        assert!(!repo.join("generated").exists());
        assert!(client
            .respond_permission(&key, Some("invalid".into()))
            .await
            .is_err());
        assert!(client
            .send_prompt("duplicate".into(), emit.clone())
            .await
            .is_err());
        client
            .respond_permission(&key, Some("allow-once".into()))
            .await
            .unwrap();
        let result = first.await.unwrap().unwrap();
        assert_eq!(result["stopReason"], "end_turn");
        assert_eq!(result["figmify"]["completedTools"], 2);
        assert_eq!(result["figmify"]["failedTools"], 0);
        let file = result["figmify"]["filesWritten"][0].as_str().unwrap();
        assert!(std::fs::read_to_string(file)
            .unwrap()
            .contains("export function Preview"));

        let second = start();
        let (key, _) = permission(&mut rx).await;
        client.cancel_turn().await.unwrap();
        let result = second.await.unwrap().unwrap();
        assert_eq!(result["stopReason"], "cancelled");
        assert_eq!(result["figmify"]["filesWritten"], json!([]));
        assert!(client.respond_permission(&key, None).await.is_err());

        let last = start();
        permission(&mut rx).await;
        client.disconnect().await;
        assert!(last.await.unwrap().is_err());
        assert!(!client.status().await.connected);
    })
    .await
    .expect("ACP or permission request stalled");
}

#[tokio::test]
async fn unexpected_eof_fails_the_handshake_without_waiting_for_timeout() {
    let mut config = config();
    config.env.clear(); // Fixture returns immediately instead of serving stdio.
    let client = AcpClientManager::default();
    let temp = tempfile::tempdir().unwrap();
    let result = timeout(
        Duration::from_secs(4),
        client.connect(config, temp.path().to_owned(), None, None, Arc::new(|_| {})),
    )
    .await
    .expect("did not release outstanding initialize");
    assert!(result.is_err());
    assert!(!client.status().await.connected);
}

#[tokio::test]
#[ignore = "requires permission to bind a loopback socket"]
async fn preview_uses_the_live_bridge_without_a_snapshot() {
    timeout(Duration::from_secs(12), async {
        let temp = tempfile::tempdir().unwrap();
        let ws = WorkspaceState::initialize_with_sample();
        let doc = ws.documents.last().unwrap();
        let frame = &doc.pages[0].children[0];
        let prompt = format!(
            "Figmify target: {}",
            json!({"docId":doc.id,"nodeId":frame.id})
        );
        let bridge =
            crate::mcp_server::start_live_mcp_bridge(Arc::new(parking_lot::Mutex::new(ws)), |_| {})
                .await
                .unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let emit: EventEmitter = Arc::new(move |event| {
            let _ = tx.send(event);
        });
        let client = AcpClientManager::default();
        client
            .connect(
                config(),
                temp.path().to_owned(),
                None,
                Some((bridge.addr, bridge.token)),
                emit.clone(),
            )
            .await
            .unwrap();
        let prompt = client.send_prompt(prompt, emit);
        let review = async {
            let (key, transcript) = permission(&mut rx).await;
            assert!(transcript.contains("camadas do Figma"));
            client
                .respond_permission(&key, Some("reject-once".into()))
                .await
                .unwrap();
        };
        let (result, ()) = tokio::join!(prompt, review);
        assert_eq!(result.unwrap()["figmify"]["filesWritten"], json!([]));
        assert!(!temp.path().join("generated").exists());
    })
    .await
    .expect("live MCP read stalled");
}

#[tokio::test]
async fn design_turn_blocks_file_writes_even_from_external_agents() {
    timeout(Duration::from_secs(5), async {
        let temp = tempfile::tempdir().unwrap();
        let mut config = config();
        config.attach_mcp_server = false;
        config
            .env
            .insert("FIGMIFY_TEST_STDIO".into(), "force-write".into());
        let client = AcpClientManager::default();
        let emit: EventEmitter = Arc::new(|_| {});
        client
            .connect(config, temp.path().to_owned(), None, None, emit.clone())
            .await
            .unwrap();
        let result = client
            .send_prompt(format!("{}teste", super::DESIGN_PREFIX), emit)
            .await
            .unwrap();
        assert_eq!(result["figmify"]["filesWritten"], json!([]));
        assert!(!temp.path().join("unauthorized.txt").exists());
    })
    .await
    .unwrap();
}

#[tokio::test]
#[ignore = "requires permission to bind a loopback socket"]
async fn design_requires_consent_then_creates_editable_ds_instances_over_mcp() {
    timeout(Duration::from_secs(12), async {
        let temp = tempfile::tempdir().unwrap();
        let ws = WorkspaceState::initialize_with_sample();
        let doc = ws.documents.last().unwrap();
        let frame = &doc.pages[0].children[0];
        let request = format!(
            "{}Pedido do usuário\nCrie uma nova tela de login com senha\n\nFigmify target: {}",
            super::DESIGN_PREFIX,
            json!({"docId":doc.id,"nodeId":frame.id})
        );
        let before = doc.pages[0].children.len();
        let workspace = Arc::new(parking_lot::Mutex::new(ws));
        let bridge = crate::mcp_server::start_live_mcp_bridge(workspace.clone(), |_| {})
            .await
            .unwrap();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let emit: EventEmitter = Arc::new(move |event| {
            let _ = tx.send(event);
        });
        let client = AcpClientManager::default();
        let info = client
            .connect(
                config(),
                temp.path().to_owned(),
                None,
                Some((bridge.addr, bridge.token)),
                emit.clone(),
            )
            .await
            .unwrap();
        assert!(info.mcp_live);
        assert!(info
            .details
            .mcp_tools
            .iter()
            .any(|name| name == "compose_frame"));
        for answer in ["reject-once", "allow-once"] {
            let prompt = client.send_prompt(request.clone(), emit.clone());
            let review = async {
                let (key, transcript) = permission(&mut rx).await;
                assert!(!transcript.contains("```"));
                assert_eq!(
                    workspace.lock().documents.last().unwrap().pages[0]
                        .children
                        .len(),
                    before
                );
                client
                    .respond_permission(&key, Some(answer.into()))
                    .await
                    .unwrap();
            };
            let (result, ()) = tokio::join!(prompt, review);
            let result = result.unwrap();
            assert_eq!(result["figmify"]["failedTools"], 0);
            assert_eq!(result["figmify"]["filesWritten"], json!([]));
        }
        let ws = workspace.lock();
        let frames = &ws.documents.last().unwrap().pages[0].children;
        assert_eq!(frames.len(), before + 1);
        let frame = frames.last().unwrap();
        assert_eq!(frame.name, "Rascunho · Login");
        assert!(frame.children.iter().any(|node| node.node_type == "TEXT"
            && node
                .text
                .as_ref()
                .is_some_and(|text| text.characters == "Login")));
        assert!(
            frame
                .children
                .iter()
                .filter(|node| node.instance_ref.is_some())
                .count()
                >= 3
        );
        assert!(!temp.path().join("generated").exists());
    })
    .await
    .expect("design did not finish");
}

#[tokio::test]
async fn session_details_survive_handshake_updates_and_reset_on_disconnect() {
    let temp = tempfile::tempdir().unwrap();
    let mut config = config();
    config.attach_mcp_server = false;
    config
        .env
        .insert("FIGMIFY_TEST_STDIO".into(), "details".into());
    let (tx, mut rx) = mpsc::unbounded_channel();
    let emit: EventEmitter = Arc::new(move |event| tx.send(event).unwrap());
    let client = AcpClientManager::default();
    let session = client
        .connect(config, temp.path().into(), None, None, emit.clone())
        .await
        .unwrap();
    let info = serde_json::to_value(&session).unwrap();
    assert_eq!(info["details"]["options"][0]["current"], "m1");
    assert_eq!(
        info["details"]["options"][0]["choices"][0]["name"],
        "Model 1"
    );
    assert_eq!(info["details"]["commands"][0]["name"], "review");
    assert_eq!(info["details"]["plugins"][0]["skills"][0], "review");
    assert!(!info.to_string().contains("PRIVATE"));
    client.send_prompt("test".into(), emit).await.unwrap();
    let info = serde_json::to_value(client.status().await).unwrap();
    assert_eq!(info["details"]["options"][0]["current"], "m2");
    assert_eq!(info["details"]["usage"]["used"], 250);
    assert_eq!(info["details"]["usage"]["size"], 1000);
    assert_eq!(info["details"]["commands"], json!([]));
    let mut updated = false;
    while let Ok(event) = rx.try_recv() {
        let value = serde_json::to_value(event).unwrap();
        assert!(!value.to_string().contains("PRIVATE"));
        updated |= value["eventType"] == "session_changed";
    }
    assert!(updated);
    client.disconnect().await;
    let info = serde_json::to_value(client.status().await).unwrap();
    assert!(info["details"]["usage"].is_null());
    assert_eq!(info["details"]["options"], json!([]));
}

#[tokio::test]
#[ignore = "requires permission to bind a loopback socket"]
async fn template_agent_creates_an_editable_archive_only_after_consent() {
    timeout(Duration::from_secs(12), async {
        let studio = crate::workspace::template_studio::Studio::default();
        let workspace = WorkspaceState::empty();
        let mut ds = workspace.active_ds().clone();
        ds.name = "Equipe Azul".into();
        let (tx, mut rx) = mpsc::unbounded_channel();
        let emit: EventEmitter = Arc::new(move |event| {
            let _ = tx.send(event);
        });
        for answer in ["reject-once", "cancel", "allow-once"] {
            let generate = studio.generate(
                config(),
                &ds,
                "Crie uma tela de login com senha",
                emit.clone(),
            );
            let review = async {
                let (key, _) = permission(&mut rx).await;
                if answer == "cancel" {
                    studio.cancel();
                } else {
                    studio
                        .client
                        .respond_permission(&key, Some(answer.into()))
                        .await
                        .unwrap();
                }
            };
            let (result, ()) = tokio::join!(generate, review);
            assert!(!studio.client.status().await.connected);
            if answer != "allow-once" {
                assert!(result.is_err());
            } else {
                let preview = crate::workspace::library::preview(&result.unwrap()).unwrap();
                assert_eq!(preview.frame.name, "Rascunho · Login");
                assert!(preview
                    .frame
                    .children
                    .iter()
                    .any(|n| n.instance_ref.is_some()));
                assert!(preview
                    .frame
                    .children
                    .iter()
                    .any(|n| n.text.as_ref().is_some_and(|t| t.characters == ds.name)));
            }
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn concurrent_canvas_and_code_sessions_keep_separate_tools_and_lifetimes() {
    let folder = tempfile::tempdir().unwrap();
    let code = AcpClientManager::default();
    let canvas = AcpClientManager::default();
    for (area, client) in [("code", &code), ("design", &canvas)] {
        let mut cfg = config();
        cfg.env.insert("FIGMIFY_TEST_STDIO".into(), area.into());
        let read_only = area == "code";
        let servers = SessionServers {
            bridge: Some(("localhost".into(), "PRIVATE".into())),
            read_only,
            devtools: read_only
                .then(|| json!({"name":"chrome-devtools","command":"node","args":[],"env":[]})),
            ..Default::default()
        };
        let info = client
            .connect_with_servers(cfg, folder.path().into(), servers, Arc::new(|_| {}))
            .await
            .unwrap();
        assert_eq!(info.session_id.as_deref(), Some(area));
        assert_eq!(info.devtools_attached, read_only);
        assert_eq!(
            info.details
                .mcp_tools
                .iter()
                .any(|name| name == "compose_frame"),
            !read_only
        );
        assert!(info
            .details
            .mcp_tools
            .iter()
            .any(|name| name == "get_implementation_context"));
    }
    code.disconnect().await;
    assert!(!code.status().await.connected);
    assert!(canvas.status().await.connected);
    canvas.disconnect().await;
}

fn provider_config(provider: AgentProvider, variant: &str) -> AcpHarnessConfig {
    let mut cfg = config();
    cfg.provider = Some(provider);
    cfg.attach_mcp_server = false;
    cfg.env
        .insert("FIGMIFY_TEST_STDIO".into(), variant.into());
    cfg
}

fn temp_trust() -> (tempfile::TempDir, AdapterTrustStore) {
    let dir = tempfile::tempdir().unwrap();
    let store = AdapterTrustStore::with_path(dir.path().join("trust.json"));
    (dir, store)
}

#[tokio::test]
async fn claude_code_design_isolates_writes_and_negotiates_mode_and_model() {
    timeout(Duration::from_secs(8), async {
        let temp = tempfile::tempdir().unwrap();
        let (_trust_dir, trust) = temp_trust();
        let mut cfg = provider_config(AgentProvider::ClaudeCode, "claude-code-design");
        cfg.permission_mode = Some(PermissionMode::Bypass);
        cfg.model = Some("claude-sonnet-4-6".into());

        let client = AcpClientManager::default();
        let info = client
            .connect_for_area(
                cfg,
                Mode::Design,
                temp.path().into(),
                SessionServers::default(),
                &trust,
                Arc::new(|_| {}),
            )
            .await
            .unwrap();
        assert_eq!(info.details.mode(), Some("default"));
        assert_eq!(info.details.model(), Some("claude-sonnet-4-6"));
        let json_info = serde_json::to_value(&info).unwrap();
        assert_eq!(
            json_info["details"]["commands"][0]["description"],
            "Verifica o Canvas"
        );

        let result = client
            .send_prompt("Ajuste o botão".into(), Arc::new(|_| {}))
            .await
            .unwrap();
        assert_eq!(result["figmify"]["filesWritten"], json!([]));
        assert!(!temp.path().join("unauthorized.txt").exists());
        client.disconnect().await;
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn claude_code_code_negotiates_modes_and_updates_inline_config_options() {
    timeout(Duration::from_secs(8), async {
        let temp = tempfile::tempdir().unwrap();
        let (_trust_dir, trust) = temp_trust();
        let mut cfg = provider_config(AgentProvider::ClaudeCode, "claude-code-code");
        cfg.permission_mode = Some(PermissionMode::Edit);

        let (tx, mut rx) = mpsc::unbounded_channel();
        let emit: EventEmitter = Arc::new(move |event| {
            let _ = tx.send(event);
        });
        let client = AcpClientManager::default();
        let info = client
            .connect_for_area(
                cfg,
                Mode::Code,
                temp.path().into(),
                SessionServers::default(),
                &trust,
                emit,
            )
            .await
            .unwrap();
        assert_eq!(info.details.mode(), Some("acceptEdits"));

        assert!(client
            .set_config_option("mode", json!("bypassPermissions"))
            .await
            .is_err());
        assert!(client
            .set_config_option("unknown", json!("value"))
            .await
            .is_err());

        let (info, is_model) = client
            .set_config_option("model", json!("claude-sonnet-4-6"))
            .await
            .unwrap();
        assert!(is_model);
        assert_eq!(info.details.model(), Some("claude-sonnet-4-6"));

        let (info, is_model) = client
            .set_config_option("effort", json!("high"))
            .await
            .unwrap();
        assert!(!is_model);
        assert_eq!(
            info.details
                .options
                .iter()
                .find(|o| o.id == "effort")
                .unwrap()
                .current,
            "high"
        );

        let (info, is_model) = client
            .set_config_option("fast", json!(true))
            .await
            .unwrap();
        assert!(!is_model);
        assert_eq!(
            info.details
                .options
                .iter()
                .find(|o| o.id == "fast")
                .unwrap()
                .current,
            "true"
        );

        let mut saw_session_changed = false;
        while let Ok(evt) = rx.try_recv() {
            if matches!(evt, AcpUiEvent::SessionChanged { .. }) {
                saw_session_changed = true;
            }
        }
        assert!(saw_session_changed);
        client.disconnect().await;

        let (_trust_dir2, trust2) = temp_trust();
        let mut bypass_cfg = provider_config(AgentProvider::ClaudeCode, "claude-code-code-bypass");
        bypass_cfg.permission_mode = Some(PermissionMode::Bypass);
        let bypass_info = client
            .connect_for_area(
                bypass_cfg,
                Mode::Code,
                temp.path().into(),
                SessionServers::default(),
                &trust2,
                Arc::new(|_| {}),
            )
            .await
            .unwrap();
        assert_eq!(bypass_info.details.mode(), Some("bypassPermissions"));
        client.disconnect().await;
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn codex_authenticates_without_leaking_key_and_enforces_design_read_only() {
    timeout(Duration::from_secs(8), async {
        let temp = tempfile::tempdir().unwrap();
        let (_trust_dir, trust) = temp_trust();
        let mut cfg = provider_config(AgentProvider::Codex, "codex-auth-design");
        cfg.permission_mode = Some(PermissionMode::Bypass);
        cfg.model = Some("gpt-5-codex".into());
        cfg.env.insert("CODEX_API_KEY".into(), "sk-PRIVATE-KEY".into());
        // Must be overridden by launch.extra_env INITIAL_AGENT_MODE=read-only in Design.
        cfg.env
            .insert("INITIAL_AGENT_MODE".into(), "agent-full-access".into());

        let (tx, mut rx) = mpsc::unbounded_channel();
        let emit: EventEmitter = Arc::new(move |event| {
            let _ = tx.send(event);
        });
        let client = AcpClientManager::default();
        let info = client
            .connect_for_area(
                cfg,
                Mode::Design,
                temp.path().into(),
                SessionServers::default(),
                &trust,
                emit,
            )
            .await
            .unwrap();
        assert_eq!(info.details.mode(), Some("read-only"));
        assert_eq!(info.details.model(), Some("gpt-5-codex"));

        let mut wire = Vec::new();
        while let Ok(evt) = rx.try_recv() {
            let raw = serde_json::to_value(&evt).unwrap();
            assert!(!raw.to_string().contains("sk-PRIVATE-KEY"));
            if let AcpUiEvent::RawWireLog {
                direction,
                payload,
            } = evt
            {
                if direction == "client->agent" {
                    wire.push(payload);
                }
            }
        }
        assert!(wire.iter().any(|entry| entry == "#2 authenticate"));
        client.disconnect().await;
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn codex_code_negotiates_all_permission_modes() {
    timeout(Duration::from_secs(12), async {
        let temp = tempfile::tempdir().unwrap();
        for (mode, expected) in [
            (PermissionMode::Manual, "workspace-write"),
            (PermissionMode::Edit, "workspace-write"),
            (PermissionMode::Smart, "agent"),
            (PermissionMode::Bypass, "agent-full-access"),
        ] {
            let (_trust_dir, trust) = temp_trust();
            let mut cfg = provider_config(AgentProvider::Codex, "codex-code");
            cfg.permission_mode = Some(mode);
            cfg.env
                .insert("FIGMIFY_TEST_EXPECTED_MODE".into(), expected.into());
            let client = AcpClientManager::default();
            let info = client
                .connect_for_area(
                    cfg,
                    Mode::Code,
                    temp.path().into(),
                    SessionServers::default(),
                    &trust,
                    Arc::new(|_| {}),
                )
                .await
                .unwrap();
            assert_eq!(info.details.mode(), Some(expected));
            client.disconnect().await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn codex_mcp_startup_failures_abort_design_and_downgrade_code() {
    timeout(Duration::from_secs(10), async {
        let temp = tempfile::tempdir().unwrap();

        // Design + figmify startup failure -> hard error
        let (_trust_dir, trust) = temp_trust();
        let mut design_cfg = provider_config(AgentProvider::Codex, "codex-mcp-fail-figmify");
        design_cfg.attach_mcp_server = true;
        design_cfg
            .env
            .insert("FIGMIFY_TEST_EXPECTED_MODE".into(), "read-only".into());
        let client = AcpClientManager::default();
        let err = client
            .connect_for_area(
                design_cfg,
                Mode::Design,
                temp.path().into(),
                SessionServers {
                    bridge: Some(("127.0.0.1:0".into(), "token".into())),
                    ..Default::default()
                },
                &trust,
                Arc::new(|_| {}),
            )
            .await
            .unwrap_err();
        assert!(err.to_string().contains("MCP"));
        assert!(!client.status().await.connected);

        // Code + figmify startup failure -> connects with mcpLive/mcpAttached false + Error event
        let (_trust_dir2, trust2) = temp_trust();
        let mut code_cfg = provider_config(AgentProvider::Codex, "codex-mcp-fail-figmify");
        code_cfg.attach_mcp_server = true;
        code_cfg
            .env
            .insert("FIGMIFY_TEST_EXPECTED_MODE".into(), "workspace-write".into());
        let (tx, mut rx) = mpsc::unbounded_channel();
        let emit: EventEmitter = Arc::new(move |evt| {
            let _ = tx.send(evt);
        });
        let info = client
            .connect_for_area(
                code_cfg,
                Mode::Code,
                temp.path().into(),
                SessionServers {
                    bridge: Some(("127.0.0.1:0".into(), "token".into())),
                    read_only: true,
                    ..Default::default()
                },
                &trust2,
                emit,
            )
            .await
            .unwrap();
        assert!(info.connected);
        assert!(!info.mcp_live);
        assert!(!info.mcp_attached);
        assert!(info.details.mcp_tools.is_empty());
        let mut saw_error = false;
        while let Ok(evt) = rx.try_recv() {
            if matches!(evt, AcpUiEvent::Error { .. }) {
                saw_error = true;
            }
        }
        assert!(saw_error);
        client.disconnect().await;

        // Code + chrome-devtools startup failure -> devtoolsAttached false + Error event
        let (_trust_dir3, trust3) = temp_trust();
        let mut dt_cfg = provider_config(AgentProvider::Codex, "codex-mcp-fail-devtools");
        dt_cfg
            .env
            .insert("FIGMIFY_TEST_EXPECTED_MODE".into(), "workspace-write".into());
        let (tx2, mut rx2) = mpsc::unbounded_channel();
        let emit2: EventEmitter = Arc::new(move |evt| {
            let _ = tx2.send(evt);
        });
        let info2 = client
            .connect_for_area(
                dt_cfg,
                Mode::Code,
                temp.path().into(),
                SessionServers {
                    devtools: Some(json!({"name": "chrome-devtools", "command": "node", "args": [], "env": []})),
                    ..Default::default()
                },
                &trust3,
                emit2,
            )
            .await
            .unwrap();
        assert!(info2.connected);
        assert!(!info2.devtools_attached);
        let mut saw_dt_error = false;
        while let Ok(evt) = rx2.try_recv() {
            if matches!(evt, AcpUiEvent::Error { .. }) {
                saw_dt_error = true;
            }
        }
        assert!(saw_dt_error);
        client.disconnect().await;
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn custom_agent_receives_no_provider_meta_or_mode_negotiation() {
    timeout(Duration::from_secs(8), async {
        let temp = tempfile::tempdir().unwrap();
        let (_trust_dir, trust) = temp_trust();
        let cfg = provider_config(AgentProvider::Custom, "custom-agent");
        let client = AcpClientManager::default();
        let info = client
            .connect_for_area(
                cfg,
                Mode::Code,
                temp.path().into(),
                SessionServers::default(),
                &trust,
                Arc::new(|_| {}),
            )
            .await
            .unwrap();
        assert_eq!(info.session_id.as_deref(), Some("custom"));
        let res = client
            .send_prompt("hello".into(), Arc::new(|_| {}))
            .await
            .unwrap();
        assert_eq!(res["stopReason"], "end_turn");
        client.disconnect().await;
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn shadcn_startup_failure_keeps_the_code_bridge_and_other_tools() {
    let repo = tempfile::tempdir().unwrap();
    let (_dir, trust) = temp_trust();
    let client = AcpClientManager::default();
    let mut cfg = provider_config(AgentProvider::Codex, "codex-mcp-fail-shadcn");
    cfg.attach_mcp_server = true;
    cfg.env.insert(
        "FIGMIFY_TEST_EXPECTED_MODE".into(),
        "workspace-write".into(),
    );
    let (tx, mut rx) = mpsc::unbounded_channel();
    let session = client
        .connect_for_area(
            cfg,
            Mode::Code,
            repo.path().into(),
            SessionServers {
                bridge: Some(("localhost".into(), "test".into())),
                design: vec![json!({"name":"shadcn"})],
                read_only: true,
                ..Default::default()
            },
            &trust,
            Arc::new(move |evt| {
                let _ = tx.send(evt);
            }),
        )
        .await
        .unwrap();
    assert!(session.connected && session.mcp_live && session.design_mcps.is_empty());
    assert!(session
        .details
        .mcp_tools
        .iter()
        .any(|n| n == "get_shadcn_context"));
    assert!(std::iter::from_fn(|| rx.try_recv().ok())
        .any(|evt| matches!(evt, AcpUiEvent::Error { message } if message.contains("shadcn"))));
    client.disconnect().await;
}

#[test]
fn design_servers_require_an_explicit_pinned_local_code_request() {
    use super::providers::design_servers;
    use crate::design_systems::toolkit::{ServerSpec, SERVERS};
    let mut cfg = provider_config(AgentProvider::Devin, "code");
    let offered: Vec<&ServerSpec> = SERVERS.iter().collect();
    let approve = |package: &str| vec![package.to_owned()];
    assert!(design_servers(&[], Mode::Code, &cfg, &offered).unwrap().is_empty());
    for server in &SERVERS {
        let package = approve(server.package);
        let name = server.package.rsplit_once('@').unwrap().0;
        assert!(design_servers(&approve(&format!("{name}@latest")), Mode::Code, &cfg, &offered).is_err());
        assert!(design_servers(&package, Mode::Design, &cfg, &offered).is_err());
        assert!(design_servers(&package, Mode::Code, &cfg, &[]).is_err(), "outside the profile");
        let started = design_servers(&package, Mode::Code, &cfg, &offered).unwrap();
        assert_eq!(started.len(), 1);
        assert_eq!(started[0]["name"], server.id);
        assert_eq!(started[0]["args"][1], server.package);
    }
    let package = approve(SERVERS[0].package);
    for flag in ["--cloud", "--sandbox"] {
        cfg.args = vec![flag.into()];
        assert!(design_servers(&package, Mode::Code, &cfg, &offered).is_err());
    }
    cfg.args.clear();
    cfg.use_mock_agent = true;
    assert!(design_servers(&package, Mode::Code, &cfg, &offered).is_err());
}

#[tokio::test]
async fn shadcn_is_independent_of_figmify_and_not_reused_on_reconnect() {
    let repo = tempfile::tempdir().unwrap();
    let (_dir, trust) = temp_trust();
    let client = AcpClientManager::default();
    for (variant, enabled) in [("codex-code-shadcn", true), ("codex-code", false)] {
        let mut cfg = provider_config(AgentProvider::Codex, variant);
        cfg.env.insert(
            "FIGMIFY_TEST_EXPECTED_MODE".into(),
            "workspace-write".into(),
        );
        let session = client
            .connect_for_area(
                cfg,
                Mode::Code,
                repo.path().into(),
                SessionServers {
                    design: enabled.then(|| json!({"name":"shadcn"})).into_iter().collect(),
                    read_only: true,
                    ..Default::default()
                },
                &trust,
                Arc::new(|_| {}),
            )
            .await
            .unwrap();
        assert_eq!(!session.design_mcps.is_empty(), enabled);
        assert!(!session.mcp_attached && !session.devtools_attached);
        client.disconnect().await;
    }
}
