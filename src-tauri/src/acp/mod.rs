pub mod client;
pub mod details;
pub mod inventory;
pub mod mock_agent;
pub mod protocol;

pub(crate) mod files;
mod mock_preview;

#[cfg(test)]
pub(crate) mod tests;

pub const BRIDGE_TOKEN_ENV: &str = "FIGMIFY_MCP_BRIDGE_TOKEN";

pub const DESIGN_PREFIX: &str = "Figmify mode: design\n";
mod mock_design;
