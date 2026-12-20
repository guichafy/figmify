//! Run with cargo test --test devin_acp -- --ignored and an authenticated CLI.
//! Exercises the real handshake and discovery, without sending a prompt.
use figforge_lib::acp::{client::AcpClientManager, inventory, protocol::AcpHarnessConfig};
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
