//! Run with cargo test --test devin_acp -- --ignored and an authenticated CLI.
//! Exercises the real handshake and discovery, without sending a prompt.
use figforge_lib::acp::{
    client::AcpClientManager,
    inventory,
    protocol::{AcpHarnessConfig, PermissionMode},
};
use std::sync::Arc;

#[tokio::test]
#[ignore = "requires an authenticated local Devin installation"]
async fn devin_local_handshake_and_inventory() {
    let root = tempfile::tempdir().unwrap();
    let config = AcpHarnessConfig {
        attach_mcp_server: false,
        ..Default::default()
    };
    let client = AcpClientManager::default();
    let info = client
        .connect(
            config.clone(),
            root.path().into(),
            None,
            None,
            Arc::new(|_| {}),
        )
        .await
        .unwrap();
    assert!(info.connected && !info.is_mock);
    assert!(info.details.model().is_some());
    let resources = serde_json::to_value(inventory::load(&config, &info.cwd).await).unwrap();
    assert!(resources["servers"].is_array());
    assert!(resources["skills"].is_array());
    let status = client.status().await;
    eprintln!(
        "Model {:?}, options {}, commands {:?}, plugins {:?}, usage {:?}, local skills {}, MCPs {}",
        status.details.model(),
        status.details.options.len(),
        status.details.commands.as_ref().map(Vec::len),
        status.details.plugins.as_ref().map(Vec::len),
        status.details.usage,
        resources["skills"].as_array().unwrap().len(),
        resources["servers"].as_array().unwrap().len()
    );
    assert!(status.details.commands.is_some());
    client.disconnect().await;
}

// Start a fresh local process for each mode. Inspect the value the agent
// returned at handshake, without issuing a prompt or approving any tools.
async fn check_permission_mode(requested: PermissionMode, expected: &str) {
    let root = tempfile::tempdir().unwrap();
    let config = AcpHarnessConfig {
        args: vec!["acp".into(), "--process-model".into(), "in-process".into()],
        permission_mode: Some(requested),
        attach_mcp_server: false,
        ..Default::default()
    };
    let client = AcpClientManager::default();
    let result = client
        .connect(config, root.path().into(), None, None, Arc::new(|_| {}))
        .await;
    client.disconnect().await;
    let info = match result {
        Ok(info) => info,
        Err(error)
            if requested == PermissionMode::Smart
                && error
                    .to_string()
                    .contains("Devin não oferece o modo ACP smart") =>
        {
            eprintln!("Smart unavailable. The client rejected the session without falling back.");
            return;
        }
        Err(error) => panic!("Devin handshake for {requested:?} failed: {error}"),
    };
    assert!(info.connected && !info.is_mock);
    let current = info
        .details
        .options
        .iter()
        .find(|option| option.id == "mode")
        .map(|option| option.current.as_str());
    assert_eq!(
        current,
        Some(expected),
        "Unexpected mode negotiated by Devin"
    );
}

#[tokio::test]
#[ignore = "requires an authenticated local Devin installation"]
async fn devin_local_permission_manual() {
    check_permission_mode(PermissionMode::Manual, "accept-edits").await;
}

#[tokio::test]
#[ignore = "requires an authenticated local Devin installation"]
async fn devin_local_permission_edit() {
    check_permission_mode(PermissionMode::Edit, "accept-edits").await;
}

#[tokio::test]
#[ignore = "requires an authenticated local Devin installation"]
async fn devin_local_permission_smart() {
    check_permission_mode(PermissionMode::Smart, "smart").await;
}
