//! End-to-end stdio tests using an isolated child test binary. No CLI, internet or
//! external credentials are required.
use super::client::{AcpClientManager, EventEmitter, SessionServers};
use super::protocol::{AcpHarnessConfig, AcpUiEvent};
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
        if let Ok(script @ ("refuse-prompt" | "wait-for-cancel")) =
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
        super::mock_agent::run_mock_acp_agent_stdio();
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
