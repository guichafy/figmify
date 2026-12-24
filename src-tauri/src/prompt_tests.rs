//! How a request to the agent ends: whatever happens, the Canvas stops accepting edits and the
//! next request is accepted.
use super::*;
use std::time::Duration;
use tokio::time::timeout;

async fn connected(script: &str, repo: &std::path::Path) -> Arc<ManagedAppState> {
    let mut config = acp::tests::config();
    config.env.insert("FIGMIFY_TEST_STDIO".into(), script.into());
    let mut workspace = WorkspaceState::empty();
    workspace.target_repo_path = Some(repo.to_path_buf());
    workspace.acp_config = config.clone();
    let state = Arc::new(ManagedAppState {
        workspace: Arc::new(Mutex::new(workspace)),
        design: AcpClientManager::default(),
        code: AcpClientManager::default(),
        dev_server: dev_server::DevServerManager::default(),
        workbench_preview: storybook::preview::WorkbenchPreviewManager::default(),
        preview: code_browser::PreviewSlot::default(),
        reference_cache: visual_review::ReferenceCache::default(),
        visual_gate: visual_review::Gate::default(),
        canvas_write: Arc::new(AtomicBool::new(false)),
        turn: tokio::sync::Mutex::new(()),
        mcp_bridge: Default::default(),
        code_bridge: Default::default(),
    });
    let servers = SessionServers {
        bridge: Some(("http://127.0.0.1:1".into(), "token".into())),
        ..Default::default()
    };
    let trust_dir = tempfile::tempdir().unwrap();
    let trust = acp::config_store::AdapterTrustStore::with_path(trust_dir.path().join("trust.json"));
    state
        .design
        .connect_for_area(
            config,
            Mode::Design,
            repo.to_path_buf(),
            servers,
            &trust,
            silent(),
        )
        .await
        .unwrap();
    state
}

fn silent() -> EventEmitter {
    Arc::new(|_| {})
}

async fn ask(state: Arc<ManagedAppState>) -> AppResult<Value> {
    let prompt = send_prompt(&state, Mode::Design, "Crie um botão".into(), None, None, None, None, None, silent());
    timeout(Duration::from_secs(20), prompt).await.expect("the request never ended")
}

async fn until_editable(state: &ManagedAppState) {
    timeout(Duration::from_secs(10), async {
        while !state.canvas_write.load(Ordering::Acquire) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the Canvas never became editable");
}

fn idle(state: &ManagedAppState) -> bool {
    !state.canvas_write.load(Ordering::Acquire) && state.turn.try_lock().is_ok()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_error_closes_the_canvas_and_frees_the_turn() {
    let repo = tempfile::tempdir().unwrap();
    let state = connected("refuse-prompt", repo.path()).await;
    for _ in 0..2 {
        let error = ask(state.clone()).await.unwrap_err().to_string();
        assert!(error.contains("scripted failure"), "{error}");
        assert!(idle(&state));
    }
    state.design.disconnect().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn cancelling_a_running_request_closes_the_canvas_at_once() {
    let repo = tempfile::tempdir().unwrap();
    let state = connected("wait-for-cancel", repo.path()).await;
    for _ in 0..2 {
        let running = tokio::spawn(ask(state.clone()));
        until_editable(&state).await;
        let second = ask(state.clone()).await.unwrap_err().to_string();
        assert!(second.contains("Já existe uma execução"), "{second}");
        assert!(state.canvas_write.load(Ordering::Acquire), "a refused request must not revoke");

        cancel_turn(&state, Mode::Design).await.unwrap();
        assert!(!state.canvas_write.load(Ordering::Acquire));
        assert_eq!(running.await.unwrap().unwrap()["stopReason"], "cancelled");
        assert!(idle(&state));
    }
    state.design.disconnect().await;
}

// The guard is held across the await on purpose: cancelling does not need the workspace.
#[allow(clippy::await_holding_lock)]
#[tokio::test(flavor = "multi_thread")]
async fn cancelling_while_the_request_is_prepared_never_sends_it() {
    let repo = tempfile::tempdir().unwrap();
    let state = connected("wait-for-cancel", repo.path()).await;
    // Preparation needs the workspace, so holding it keeps the request before the send.
    let workspace = state.workspace.clone();
    let held = workspace.lock();
    let running = tokio::spawn(ask(state.clone()));
    std::thread::sleep(Duration::from_millis(300));
    cancel_turn(&state, Mode::Design).await.unwrap();
    drop(held);
    // The agent answers a prompt only after a cancel notification, so a sent one would hang here.
    assert_eq!(running.await.unwrap().unwrap()["stopReason"], "cancelled");
    assert!(idle(&state));
    state.design.disconnect().await;
}
