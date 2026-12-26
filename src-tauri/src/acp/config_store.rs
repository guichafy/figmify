//! Local persistence for non-sensitive ACP settings and pinned `npx` adapter approvals.
//! Never persists API keys, environment maps, `Bypass` permission mode, or raw package paths.

use super::protocol::{AcpHarnessConfig, AgentProvider, PermissionMode};
use crate::error::{AppError, AppResult};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{DateTime, Utc};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

const APP_DATA_DIR: &str = "dev.figmify.app";
const TRUST_FILE_NAME: &str = "acp-adapter-trust-v1.json";
const CONFIG_FILE_NAME: &str = "acp-config-v1.json";
const TRUST_LEDGER_VERSION: u32 = 1;
const MAX_TRUST_ENTRIES: usize = 64;

static TRUST_WRITE_LOCK: Mutex<()> = Mutex::new(());
static CONFIG_WRITE_LOCK: Mutex<()> = Mutex::new(());

fn default_true() -> bool {
    true
}

pub(crate) fn data_file_path(file_name: &str) -> AppResult<PathBuf> {
    let base = dirs::data_local_dir().ok_or_else(|| {
        AppError::InvalidInput("Pasta de dados locais indisponível neste sistema.".into())
    })?;
    Ok(base.join(APP_DATA_DIR).join(file_name))
}

/// Writes via `NamedTempFile::new_in` so Unix files are created with mode `0600`
/// and replaced atomically even when an older file had looser permissions.
pub(crate) fn write_private_atomic(path: &Path, bytes: &[u8]) -> AppResult<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(dir)?;
    let mut tmp = NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path).map_err(|e| AppError::Io(e.error))?;
    Ok(())
}

fn package_hash(package: &str) -> String {
    let digest = Sha256::digest(package.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TrustedAdapterEntry {
    package_spec_hash: String,
    approved_at: DateTime<Utc>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct AdapterTrustLedger {
    version: u32,
    entries: Vec<TrustedAdapterEntry>,
}

pub struct AdapterTrustStore {
    path: PathBuf,
}

impl AdapterTrustStore {
    pub fn default_store() -> AppResult<Self> {
        Ok(Self {
            path: data_file_path(TRUST_FILE_NAME)?,
        })
    }

    pub fn with_path(path: PathBuf) -> Self {
        Self { path }
    }

    fn load(&self) -> AdapterTrustLedger {
        let Ok(bytes) = fs::read(&self.path) else {
            return AdapterTrustLedger::default();
        };
        let Ok(ledger) = serde_json::from_slice::<AdapterTrustLedger>(&bytes) else {
            return AdapterTrustLedger::default();
        };
        if ledger.version != TRUST_LEDGER_VERSION {
            return AdapterTrustLedger::default();
        }
        ledger
    }

    pub fn is_trusted(&self, package: &str) -> bool {
        let expected = package_hash(package);
        self.load()
            .entries
            .iter()
            .any(|entry| entry.package_spec_hash == expected)
    }

    pub fn approve(&self, package: &str) -> AppResult<()> {
        let _guard = TRUST_WRITE_LOCK.lock();
        let mut ledger = self.load();
        ledger.version = TRUST_LEDGER_VERSION;
        let hash = package_hash(package);
        let now = Utc::now();
        if let Some(existing) = ledger
            .entries
            .iter_mut()
            .find(|entry| entry.package_spec_hash == hash)
        {
            existing.approved_at = now;
        } else {
            ledger.entries.push(TrustedAdapterEntry {
                package_spec_hash: hash,
                approved_at: now,
            });
        }
        while ledger.entries.len() > MAX_TRUST_ENTRIES {
            let Some((oldest_idx, _)) = ledger
                .entries
                .iter()
                .enumerate()
                .min_by_key(|(_, entry)| entry.approved_at)
            else {
                break;
            };
            ledger.entries.remove(oldest_idx);
        }
        let bytes = serde_json::to_vec_pretty(&ledger)?;
        write_private_atomic(&self.path, &bytes)
    }
}

/// Separate persistence schema guarantees `env` and `approve_npx_fallback` can never be serialized.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedAcpConfig {
    #[serde(default)]
    provider: Option<AgentProvider>,
    binary: String,
    #[serde(default)]
    args: Vec<String>,
    #[serde(default)]
    permission_mode: Option<PermissionMode>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    agent_type: Option<String>,
    #[serde(default)]
    use_mock_agent: bool,
    #[serde(default = "default_true")]
    attach_mcp_server: bool,
}

pub struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    pub fn default_store() -> AppResult<Self> {
        Ok(Self {
            path: data_file_path(CONFIG_FILE_NAME)?,
        })
    }

    pub fn with_path(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn load(&self) -> Option<AcpHarnessConfig> {
        let bytes = fs::read(&self.path).ok()?;
        let persisted = serde_json::from_slice::<PersistedAcpConfig>(&bytes).ok()?;
        let mut config = AcpHarnessConfig {
            provider: persisted.provider,
            binary: persisted.binary,
            args: persisted.args,
            permission_mode: persisted.permission_mode,
            model: persisted.model,
            agent_type: persisted.agent_type,
            use_mock_agent: persisted.use_mock_agent,
            attach_mcp_server: persisted.attach_mcp_server,
            env: HashMap::new(),
            approve_npx_fallback: false,
        };
        config.reset_bypass();
        Some(config)
    }

    pub fn save(&self, config: &AcpHarnessConfig) -> AppResult<()> {
        let _guard = CONFIG_WRITE_LOCK.lock();
        let permission_mode = config.permission_mode.map(|mode| {
            if mode == PermissionMode::Bypass {
                PermissionMode::Manual
            } else {
                mode
            }
        });
        let persisted = PersistedAcpConfig {
            provider: config.provider,
            binary: config.binary.clone(),
            args: config.args.clone(),
            permission_mode,
            model: config.model.clone(),
            agent_type: config.agent_type.clone(),
            use_mock_agent: config.use_mock_agent,
            attach_mcp_server: config.attach_mcp_server,
        };
        let bytes = serde_json::to_vec_pretty(&persisted)?;
        write_private_atomic(&self.path, &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_store_strips_env_and_downgrades_bypass_on_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILE_NAME);
        let store = ConfigStore::with_path(path.clone());
        let config = AcpHarnessConfig {
            provider: Some(AgentProvider::ClaudeCode),
            binary: String::new(),
            args: vec![],
            permission_mode: Some(PermissionMode::Bypass),
            model: Some("sonnet".into()),
            agent_type: None,
            use_mock_agent: false,
            attach_mcp_server: true,
            env: [("ANTHROPIC_API_KEY".into(), "PRIVATE".into())].into(),
            approve_npx_fallback: true,
        };

        store.save(&config).unwrap();

        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("ANTHROPIC_API_KEY"));
        assert!(!raw.contains("PRIVATE"));
        assert!(!raw.contains("\"env\""));
        assert!(!raw.contains("approveNpxFallback"));
        assert!(!raw.contains("bypass"));
        assert!(raw.contains("\"manual\""));

        let loaded = store.load().unwrap();
        assert_eq!(loaded.provider, Some(AgentProvider::ClaudeCode));
        assert_eq!(loaded.permission_mode, Some(PermissionMode::Manual));
        assert_eq!(loaded.model.as_deref(), Some("sonnet"));
        assert!(loaded.env.is_empty());
        assert!(!loaded.approve_npx_fallback);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
    }

    #[cfg(unix)]
    #[test]
    fn config_store_resets_loose_existing_file_permissions_to_0600() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILE_NAME);
        fs::write(&path, "{}").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();

        ConfigStore::with_path(path.clone())
            .save(&AcpHarnessConfig::default())
            .unwrap();

        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn config_store_handles_corrupt_and_tampered_files_safely() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILE_NAME);
        let store = ConfigStore::with_path(path.clone());

        assert!(store.load().is_none());

        fs::write(&path, "{not valid json").unwrap();
        assert!(store.load().is_none());

        fs::write(
            &path,
            r#"{"provider":"codex","binary":"","args":[],"permissionMode":"bypass","env":{"CODEX_API_KEY":"LEAK"}}"#,
        )
        .unwrap();
        let loaded = store.load().unwrap();
        assert_eq!(loaded.provider, Some(AgentProvider::Codex));
        assert_eq!(loaded.permission_mode, Some(PermissionMode::Manual));
        assert!(loaded.env.is_empty());
        assert!(loaded.attach_mcp_server);
    }

    #[test]
    fn adapter_trust_store_persists_only_sha256_hash_and_timestamp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(TRUST_FILE_NAME);
        let store = AdapterTrustStore::with_path(path.clone());
        let old_pkg = "@agentclientprotocol/claude-agent-acp@0.119.2";
        let new_pkg = "@agentclientprotocol/claude-agent-acp@0.120.0";

        assert!(!store.is_trusted(old_pkg));
        store.approve(old_pkg).unwrap();

        assert!(store.is_trusted(old_pkg));
        assert!(!store.is_trusted(new_pkg));

        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("agentclientprotocol"));
        assert!(!raw.contains("claude-agent-acp"));
        assert!(!raw.contains("0.119.2"));
        assert!(!raw.contains(&dir.path().to_string_lossy().to_string()));

        let parsed: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(parsed["version"], 1);
        let entry = &parsed["entries"][0];
        let obj = entry.as_object().unwrap();
        assert_eq!(obj.len(), 2);
        assert!(obj["packageSpecHash"].is_string());
        assert!(obj["approvedAt"].is_string());

        // Re-approving the same package updates the timestamp instead of duplicating the entry.
        store.approve(old_pkg).unwrap();
        let parsed_after: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(parsed_after["entries"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn adapter_trust_store_ignores_corrupt_ledger() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(TRUST_FILE_NAME);
        fs::write(&path, "corrupt!").unwrap();
        let store = AdapterTrustStore::with_path(path);
        assert!(!store.is_trusted("@agentclientprotocol/codex-acp@2.16.1"));
    }
}
