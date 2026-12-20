//! Local Devin CLI discovery. These are configured resources, not evidence
//! that the agent connected to a server or invoked a skill in this session.
use super::protocol::AcpHarnessConfig;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

#[derive(Serialize)]
pub struct Inventory {
    skills: Option<Vec<Skill>>,
    servers: Option<Vec<Server>>,
}

// Deliberately omit URLs, env, paths, command lines, errors and headers.
#[derive(Serialize, Deserialize)]
struct Skill {
    name: String,
    provider: Option<String>,
    #[serde(default)]
    triggers: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Server {
    name: String,
    transport: Option<String>,
    enabled: Option<bool>,
}

pub fn supported(config: &AcpHarnessConfig) -> bool {
    !config.use_mock_agent
        && Path::new(&config.binary)
            .file_name()
            .is_some_and(|s| s == "devin" || s == "devin.exe")
        && config.args.iter().any(|arg| arg == "acp")
        && !config.args.iter().any(|arg| arg == "--cloud")
}

async fn list<T: serde::de::DeserializeOwned>(
    config: &AcpHarnessConfig,
    cwd: &str,
    resource: &str,
) -> Option<Vec<T>> {
    let mut cmd = Command::new(&config.binary);
    // Preserve an explicit CLI config file, but never replay arbitrary ACP flags.
    if let Some(path) = config.args.windows(2).find(|p| p[0] == "--config") {
        cmd.args(path);
    } else if let Some(arg) = config.args.iter().find(|a| a.starts_with("--config=")) {
        cmd.arg(arg);
    }
    let mut child = cmd
        .args([resource, "list", "--json"])
        .current_dir(cwd)
        .envs(&config.env)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .ok()?;
    let mut buf = Vec::new();
    let limit = 4 * 1024 * 1024;
    child
        .stdout
        .take()?
        .take(limit)
        .read_to_end(&mut buf)
        .await
        .ok()?;
    if buf.len() as u64 == limit || !child.wait().await.ok()?.success() {
        return None;
    }
    serde_json::from_slice(&buf).ok()
}

pub async fn load(config: &AcpHarnessConfig, cwd: &str) -> Inventory {
    let deadline = Duration::from_secs(12);
    let (skills, servers) = tokio::join!(
        tokio::time::timeout(deadline, list(config, cwd, "skills")),
        tokio::time::timeout(deadline, list(config, cwd, "mcp")),
    );
    Inventory {
        skills: skills.unwrap_or_default(),
        servers: servers.unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_inventory_is_scoped_and_strips_command_details() {
        let mut config = AcpHarnessConfig::default();
        assert!(supported(&config));
        config.use_mock_agent = true;
        assert!(!supported(&config));
        config.use_mock_agent = false;
        config.binary = "other".into();
        assert!(!supported(&config));
        config.binary = "/bin/devin".into();
        config.args.push("--cloud".into());
        assert!(!supported(&config));
        let inventory = Inventory {
            skills: serde_json::from_str(r#"[{"name":"review","base_dir":"PRIVATE","provider":"devin","triggers":["user"]}]"#).unwrap(),
            servers: serde_json::from_str(r#"[{"name":"repo","enabled":false,"command":"PRIVATE","env":{"TOKEN":"PRIVATE"},"url":"PRIVATE","args":["PRIVATE"]}]"#).unwrap(),
        };
        let value = serde_json::to_value(inventory).unwrap();
        assert!(!value.to_string().contains("PRIVATE"));
        assert_eq!(value["servers"][0]["enabled"], false);
        assert_eq!(value["skills"][0]["name"], "review");
    }
}
