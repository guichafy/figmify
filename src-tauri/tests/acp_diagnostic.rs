//! Test both stdio transports using the real desktop binary without a developer login.
use figmify_lib::acp::{
    diagnostics::diagnose,
    protocol::{AcpHarnessConfig, AgentProvider},
};

#[tokio::test]
#[ignore = "launches the local simulator and a loopback bridge"]
async fn guided_diagnostic_handshakes_with_acp_and_reads_empty_mcp_workspace() {
    let exe = env!("CARGO_BIN_EXE_figmify");
    let config = AcpHarnessConfig {
        provider: Some(AgentProvider::Custom),
        binary: exe.into(),
        args: vec!["--acp-mock-agent".into()],
        ..Default::default()
    };
    let report = diagnose(config, exe.into()).await.unwrap();
    assert!(report.executable && report.acp);
    assert!(report.mcp_tools.unwrap() > 0);
    assert_eq!(report.version.as_deref(), Some(env!("CARGO_PKG_VERSION")));
    assert_eq!(report.login, None);
    assert!(!serde_json::to_string(&report).unwrap().contains(exe));
}
