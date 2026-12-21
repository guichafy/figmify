//! Typed Agent Client Protocol (ACP v1) JSON-RPC 2.0 wire types and UI event models.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    #[default]
    Manual,
    Edit,
    Smart,
    Bypass,
}

impl PermissionMode {
    pub(crate) fn acp_id(self) -> &'static str {
        match self {
            // Devin ACP's "ask" is read-only. Manual needs Code capabilities,
            // with explicit write approval enforced on the client side.
            Self::Manual | Self::Edit => "accept-edits",
            Self::Smart => "smart",
            Self::Bypass => "bypass",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcpHarnessConfig {
    /// Executable name or absolute path (default: "devin")
    pub binary: String,
    /// Subcommand & flags passed before session args (default: ["acp"])
    pub args: Vec<String>,
    #[serde(default)]
    pub permission_mode: Option<PermissionMode>,
    /// Optional model override (passed as `--model <model>` for `devin acp`)
    pub model: Option<String>,
    /// Optional agent type override (passed as `--agent-type <type>` for `devin acp`)
    pub agent_type: Option<String>,
    /// When true, spawns Vibe Web's built-in ACP v1 stdio simulator (uses the real JSON-RPC stdio client)
    pub use_mock_agent: bool,
    /// Pass Vibe Web's embedded MCP server inside `session/new.mcpServers`
    pub attach_mcp_server: bool,
    /// Optional extra environment variables (e.g. WINDSURF_API_KEY)
    pub env: HashMap<String, String>,
}

impl AcpHarnessConfig {
    pub(crate) fn reset_bypass(&mut self) {
        if self.permission_mode == Some(PermissionMode::Bypass) {
            self.permission_mode = Some(PermissionMode::Manual);
        }
    }
}

impl Default for AcpHarnessConfig {
    fn default() -> Self {
        Self {
            binary: "devin".into(),
            args: vec!["acp".into()],
            permission_mode: Some(PermissionMode::Manual),
            model: None,
            agent_type: None,
            use_mock_agent: false,
            attach_mcp_server: true,
            env: HashMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AcpSessionInfo {
    pub connected: bool,
    pub session_id: Option<String>,
    pub agent_name: Option<String>,
    pub agent_version: Option<String>,
    pub protocol_version: Option<u64>,
    pub cwd: String,
    pub is_mock: bool,
    pub mcp_attached: bool,
    #[serde(default)]
    pub mcp_live: bool,
    #[serde(default)]
    pub devtools_attached: bool,
    #[serde(default)]
    pub details: Box<super::details::SessionDetails>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionOption {
    pub option_id: String,
    pub name: String,
    /// allow_once | allow_always | reject_once | reject_always
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "eventType", rename_all = "snake_case")]
pub enum AcpUiEvent {
    Connected {
        info: AcpSessionInfo,
    },
    SessionChanged {
        info: AcpSessionInfo,
    },
    SessionUpdate {
        session_id: String,
        update_type: String,
        text: Option<String>,
        tool_call_id: Option<String>,
        tool_title: Option<String>,
        tool_status: Option<String>,
        raw: Value,
    },
    PermissionRequest {
        request_id: String,
        session_id: String,
        tool_call_id: Option<String>,
        title: String,
        description: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        full_command: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        full_function: Option<String>,
        options: Vec<PermissionOption>,
    },
    FileWritten {
        path: String,
        bytes: usize,
    },
    TurnCompleted {
        session_id: String,
        stop_reason: String,
    },
    RawWireLog {
        direction: String,
        payload: String,
    },
    Disconnected {
        reason: String,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcOutgoing {
    pub jsonrpc: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<Value>,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcResponseOut {
    pub jsonrpc: &'static str,
    pub id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<Value>,
}
