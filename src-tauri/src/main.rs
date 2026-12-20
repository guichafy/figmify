// Prevents additional console window on Windows in release
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().collect();

    // Headless stdio mode 1: Built-in ACP v1 Simulator Agent (`--acp-mock-agent`)
    if args.iter().any(|a| a == "--acp-mock-agent") {
        figforge_lib::acp::mock_agent::run_mock_acp_agent_stdio();
    }

    // Headless stdio mode 2: Embedded MCP Context Server (`--mcp-server --snapshot <path>`)
    if args.iter().any(|a| a == "--mcp-server") {
        let snapshot_path = args
            .windows(2)
            .find(|w| w[0] == "--snapshot")
            .map(|w| PathBuf::from(&w[1]))
            .unwrap_or_else(|| std::env::temp_dir().join("figforge-mcp-snapshot.json"));
        figforge_lib::mcp_server::run_mcp_server_stdio(&snapshot_path);
    }

    // Standard Desktop GUI mode
    figforge_lib::run();
}
