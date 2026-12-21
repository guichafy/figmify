// Prevents additional console window on Windows in release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // Headless stdio mode 1: Built-in ACP v1 Simulator Agent (`--acp-mock-agent`)
    if args.iter().any(|a| a == "--acp-mock-agent") {
        figforge_lib::acp::mock_agent::run_mock_acp_agent_stdio();
    }

    // Headless stdio mode 2: Embedded MCP Context & Canvas Write Server (`--mcp-server`)
    if args.iter().any(|a| a == "--mcp-server") {
        let snapshot_path = args
            .windows(2)
            .find(|w| w[0] == "--snapshot")
            .map(|w| PathBuf::from(&w[1]))
            // Without an explicit path the server can still advertise its tools.
            // Never open a shared snapshot left by an unrelated desktop instance.
            .unwrap_or_default();
        let bridge_addr = args
            .windows(2)
            .find(|w| w[0] == "--bridge-addr")
            .map(|w| w[1].clone());
        let bridge_token = std::env::var(figforge_lib::acp::BRIDGE_TOKEN_ENV)
            .ok()
            .or_else(|| {
                args.windows(2)
                    .find(|w| w[0] == "--bridge-token")
                    .map(|w| w[1].clone())
            });
        figforge_lib::mcp_server::run_mcp_server_stdio(
            &snapshot_path,
            bridge_addr,
            bridge_token,
            args.iter().any(|a| a == "--read-only"),
        );
    }

    // Standard Desktop GUI mode
    figforge_lib::run();
}
