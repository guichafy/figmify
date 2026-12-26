pub mod chat_history;
pub mod client;
pub mod config_store;
pub mod details;
pub mod diagnostics;
pub mod inventory;
pub mod mock_agent;
pub mod protocol;
pub mod providers;
pub mod skills;

pub(crate) mod files;
mod mock_design;
mod mock_preview;
pub(crate) mod turn;

#[cfg(test)]
pub(crate) mod tests;

pub const BRIDGE_TOKEN_ENV: &str = "FIGMIFY_MCP_BRIDGE_TOKEN";

pub const DESIGN_PREFIX: &str = "Figmify mode: design\n";
