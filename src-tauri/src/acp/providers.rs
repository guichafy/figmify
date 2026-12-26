//! Declarative registry for supported ACP providers (Devin CLI, Claude Code, Codex, Custom).
//! Centralizes binary discovery, permission mode mapping, launch resolution, and neutral labels.

use super::config_store::AdapterTrustStore;
use super::protocol::{AcpHarnessConfig, AgentProvider, PermissionMode};
use super::turn::Mode;
use crate::design_systems::toolkit::ServerSpec;
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const CLAUDE_ACP_NPX_PACKAGE: &str = "@agentclientprotocol/claude-agent-acp@0.119.2";
pub const CODEX_ACP_NPX_PACKAGE: &str = "@agentclientprotocol/codex-acp@2.16.1";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedAgent {
    pub provider: AgentProvider,
    pub ready: bool,
    pub adapter_path: Option<String>,
    pub cli_path: Option<String>,
    pub uses_npx_fallback: bool,
    pub npx_package: Option<String>,
    pub npx_trusted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedLaunch {
    pub program: String,
    pub args: Vec<String>,
    pub extra_env: Vec<(String, String)>,
    pub is_mock: bool,
    pub uses_npx: bool,
    pub npx_package: Option<&'static str>,
}

struct EnvProbe {
    search_dirs: Vec<PathBuf>,
}

impl EnvProbe {
    fn from_system() -> Self {
        let mut search_dirs = Vec::new();
        let mut push_unique = |dir: PathBuf| {
            if !dir.as_os_str().is_empty() && !search_dirs.contains(&dir) {
                search_dirs.push(dir);
            }
        };

        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                push_unique(dir);
            }
        }
        if let Some(home) = dirs::home_dir() {
            push_unique(home.join(".local").join("bin"));
            push_unique(home.join(".devin").join("bin"));
            push_unique(home.join(".claude").join("local"));
            push_unique(home.join(".npm-global").join("bin"));
            #[cfg(windows)]
            {
                if let Some(appdata) = std::env::var_os("APPDATA") {
                    push_unique(PathBuf::from(appdata).join("npm"));
                }
            }
        }
        #[cfg(not(windows))]
        {
            push_unique(PathBuf::from("/opt/homebrew/bin"));
            push_unique(PathBuf::from("/usr/local/bin"));
        }
        Self { search_dirs }
    }

    #[cfg(test)]
    fn with_dirs(search_dirs: Vec<PathBuf>) -> Self {
        Self { search_dirs }
    }

    fn find_binary(&self, names: &[&str]) -> Option<PathBuf> {
        // Outer loop over names keeps preferred adapter binaries ahead of aliases in later dirs.
        for name in names {
            let candidates = candidate_names(name);
            for dir in &self.search_dirs {
                for candidate in &candidates {
                    let full = dir.join(candidate);
                    if is_executable_file(&full) {
                        return Some(full);
                    }
                }
            }
        }
        None
    }
}

fn candidate_names(name: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".exe") || lower.ends_with(".cmd") || lower.ends_with(".bat") {
            vec![name.to_owned()]
        } else {
            vec![
                format!("{name}.exe"),
                format!("{name}.cmd"),
                name.to_owned(),
            ]
        }
    }
    #[cfg(not(windows))]
    {
        vec![name.to_owned()]
    }
}

fn is_executable_file(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

fn path_to_string(path: PathBuf) -> String {
    path.to_string_lossy().into_owned()
}

fn binary_stem_lower(binary: &str) -> Option<String> {
    let trimmed = binary.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Split on both separators so Windows-style paths classify identically on every OS.
    let file_name = trimmed.rsplit(['/', '\\']).next()?;
    if file_name.is_empty() {
        return None;
    }
    let lower = file_name.to_ascii_lowercase();
    let stem = lower
        .strip_suffix(".exe")
        .or_else(|| lower.strip_suffix(".cmd"))
        .or_else(|| lower.strip_suffix(".bat"))
        .unwrap_or(&lower);
    Some(stem.to_owned())
}

pub fn infer_provider(binary: &str, args: &[String]) -> AgentProvider {
    let Some(stem) = binary_stem_lower(binary) else {
        return AgentProvider::Custom;
    };
    match stem.as_str() {
        "devin" if args.iter().any(|arg| arg == "acp") => AgentProvider::Devin,
        "claude-agent-acp" | "claude-code-acp" => AgentProvider::ClaudeCode,
        "codex-acp" => AgentProvider::Codex,
        _ => AgentProvider::Custom,
    }
}

pub fn display_name(provider: AgentProvider) -> &'static str {
    match provider {
        AgentProvider::Devin => "Devin CLI",
        AgentProvider::ClaudeCode => "Claude Code",
        AgentProvider::Codex => "Codex",
        AgentProvider::Custom => "Personalizado",
    }
}

pub fn auth_login_hint(provider: AgentProvider) -> &'static str {
    match provider {
        AgentProvider::Devin => "devin auth login",
        AgentProvider::ClaudeCode => "claude login",
        AgentProvider::Codex => "codex login",
        AgentProvider::Custom => "Verifique a CLI configurada",
    }
}

pub fn has_model_arg(config: &AcpHarnessConfig) -> bool {
    config.effective_provider() == AgentProvider::Devin
        && config
            .args
            .iter()
            .any(|arg| arg == "--model" || arg.starts_with("--model="))
}

fn resolve_devin_binary_with_probe(config: &AcpHarnessConfig, probe: &EnvProbe) -> String {
    let trimmed = config.binary.trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("devin")
        || trimmed.eq_ignore_ascii_case("devin.exe")
    {
        probe
            .find_binary(&["devin"])
            .map(path_to_string)
            .unwrap_or_else(|| "devin".into())
    } else {
        trimmed.to_owned()
    }
}

pub(crate) fn resolve_devin_binary(config: &AcpHarnessConfig) -> String {
    resolve_devin_binary_with_probe(config, &EnvProbe::from_system())
}

pub fn is_devin_cloud(config: &AcpHarnessConfig) -> bool {
    !config.use_mock_agent
        && config.effective_provider() == AgentProvider::Devin
        && config
            .args
            .iter()
            .any(|arg| arg == "--cloud" || arg.starts_with("--cloud="))
}

pub fn is_devin_sandbox(config: &AcpHarnessConfig) -> bool {
    !config.use_mock_agent
        && config.effective_provider() == AgentProvider::Devin
        && config
            .args
            .iter()
            .any(|arg| arg == "--sandbox" || arg.starts_with("--sandbox="))
}

pub fn target_acp_mode(config: &AcpHarnessConfig, area: Mode) -> AppResult<Option<&'static str>> {
    if config.use_mock_agent {
        return Ok(None);
    }
    let requested = config.permission_mode.unwrap_or_default();
    match config.effective_provider() {
        AgentProvider::Devin => {
            if is_devin_cloud(config) || is_devin_sandbox(config) {
                return Ok(None);
            }
            if config
                .args
                .iter()
                .any(|arg| arg == "--permission-mode" || arg.starts_with("--permission-mode="))
            {
                return Err(AppError::Acp(
                    "Selecione o modo de permissão nas configurações e remova --permission-mode dos argumentos."
                        .into(),
                ));
            }
            Ok(Some(match requested {
                // Devin ACP's "ask" is read-only; Manual runs accept-edits with client-side write interception.
                PermissionMode::Manual | PermissionMode::Edit => "accept-edits",
                PermissionMode::Smart => "smart",
                PermissionMode::Bypass => "bypass",
            }))
        }
        AgentProvider::ClaudeCode => match area {
            // Design turns must never gain repository write capabilities, even if Bypass is active.
            Mode::Design => Ok(Some("default")),
            Mode::Code => Ok(Some(match requested {
                PermissionMode::Manual => "default",
                PermissionMode::Edit => "acceptEdits",
                PermissionMode::Smart => "auto",
                PermissionMode::Bypass => "bypassPermissions",
            })),
        },
        AgentProvider::Codex => match area {
            Mode::Design => Ok(Some("read-only")),
            Mode::Code => Ok(Some(match requested {
                PermissionMode::Manual | PermissionMode::Edit => "workspace-write",
                PermissionMode::Smart => "agent",
                PermissionMode::Bypass => "agent-full-access",
            })),
        },
        AgentProvider::Custom => Ok(None),
    }
}

pub fn enforces_manual_write_guard(config: &AcpHarnessConfig, area: Mode) -> bool {
    if config.use_mock_agent || area != Mode::Code {
        return false;
    }
    if is_devin_cloud(config) || is_devin_sandbox(config) {
        return false;
    }
    matches!(
        config.effective_provider(),
        AgentProvider::Devin | AgentProvider::ClaudeCode | AgentProvider::Codex
    ) && config.permission_mode.unwrap_or_default() == PermissionMode::Manual
}

fn detect_agents_with_probe(probe: &EnvProbe, trust: &AdapterTrustStore) -> Vec<DetectedAgent> {
    let npx_available = probe.find_binary(&["npx"]).is_some();

    let devin_adapter = probe.find_binary(&["devin"]).map(path_to_string);
    let devin = DetectedAgent {
        provider: AgentProvider::Devin,
        ready: devin_adapter.is_some(),
        adapter_path: devin_adapter,
        cli_path: None,
        uses_npx_fallback: false,
        npx_package: None,
        npx_trusted: false,
    };

    let claude_adapter = probe
        .find_binary(&["claude-agent-acp", "claude-code-acp"])
        .map(path_to_string);
    let claude_cli = probe.find_binary(&["claude"]).map(path_to_string);
    let claude_uses_npx = claude_adapter.is_none() && npx_available;
    let claude = DetectedAgent {
        provider: AgentProvider::ClaudeCode,
        ready: claude_adapter.is_some() || npx_available,
        adapter_path: claude_adapter,
        cli_path: claude_cli,
        uses_npx_fallback: claude_uses_npx,
        npx_package: Some(CLAUDE_ACP_NPX_PACKAGE.to_owned()),
        npx_trusted: trust.is_trusted(CLAUDE_ACP_NPX_PACKAGE),
    };

    let codex_adapter = probe.find_binary(&["codex-acp"]).map(path_to_string);
    let codex_cli = probe.find_binary(&["codex"]).map(path_to_string);
    let codex_uses_npx = codex_adapter.is_none() && npx_available;
    let codex = DetectedAgent {
        provider: AgentProvider::Codex,
        ready: codex_adapter.is_some() || npx_available,
        adapter_path: codex_adapter,
        cli_path: codex_cli,
        uses_npx_fallback: codex_uses_npx,
        npx_package: Some(CODEX_ACP_NPX_PACKAGE.to_owned()),
        npx_trusted: trust.is_trusted(CODEX_ACP_NPX_PACKAGE),
    };

    vec![devin, claude, codex]
}

pub fn detect_agents(trust: &AdapterTrustStore) -> Vec<DetectedAgent> {
    detect_agents_with_probe(&EnvProbe::from_system(), trust)
}

/// MCP servers of the active Design System. `approvals` are the exact packages that the person
/// authorized for this session.
pub(crate) fn design_servers(
    approvals: &[String],
    area: Mode,
    config: &AcpHarnessConfig,
    offered: &[&ServerSpec],
) -> AppResult<Vec<serde_json::Value>> {
    if approvals.is_empty() {
        return Ok(Vec::new());
    }
    let refused = || {
        AppError::Acp(
            "Confirme os MCPs do Design System ativo em Code, com um agente local.".into(),
        )
    };
    if area != Mode::Code
        || config.use_mock_agent
        || is_devin_cloud(config)
        || is_devin_sandbox(config)
    {
        return Err(refused());
    }
    let npx = EnvProbe::from_system().find_binary(&["npx"]).ok_or_else(|| {
        AppError::Acp("Instale o Node.js com npx para conectar os MCPs do Design System.".into())
    })?;
    let mut servers = Vec::new();
    for package in approvals {
        let server = offered.iter().find(|server| server.package == package).ok_or_else(refused)?;
        let args: Vec<&str> = ["--yes", server.package].into_iter().chain(server.args.iter().copied()).collect();
        servers.push(serde_json::json!({
            "name": server.id, "command": path_to_string(npx.clone()), "args": args, "env": []
        }));
    }
    Ok(servers)
}

fn resolve_adapter_or_npx(
    config: &AcpHarnessConfig,
    probe: &EnvProbe,
    trust: &AdapterTrustStore,
    provider_label: &str,
    adapter_names: &[&str],
    npx_package: &'static str,
) -> AppResult<(String, Vec<String>, bool, Option<&'static str>)> {
    if !config.binary.trim().is_empty() {
        return Ok((
            config.binary.trim().to_owned(),
            config.args.clone(),
            false,
            None,
        ));
    }
    if let Some(adapter) = probe.find_binary(adapter_names) {
        return Ok((path_to_string(adapter), config.args.clone(), false, None));
    }
    let npx = probe.find_binary(&["npx"]).ok_or_else(|| {
        AppError::Acp(format!(
            "Adaptador do {provider_label} ({}) e npx não encontrados nesta máquina.",
            adapter_names[0]
        ))
    })?;
    if !trust.is_trusted(npx_package) {
        return Err(AppError::Acp(format!(
            "Confirme o uso do pacote {npx_package} nas configurações antes de iniciar o {provider_label} via npx."
        )));
    }
    let mut args = Vec::with_capacity(2 + config.args.len());
    args.push("-y".into());
    args.push(npx_package.into());
    args.extend(config.args.iter().cloned());
    Ok((path_to_string(npx), args, true, Some(npx_package)))
}

fn resolve_launch_with_probe(
    config: &AcpHarnessConfig,
    area: Mode,
    current_exe: &Path,
    probe: &EnvProbe,
    trust: &AdapterTrustStore,
) -> AppResult<ResolvedLaunch> {
    if config.use_mock_agent {
        return Ok(ResolvedLaunch {
            program: current_exe.to_string_lossy().into_owned(),
            args: vec!["--acp-mock-agent".into()],
            extra_env: Vec::new(),
            is_mock: true,
            uses_npx: false,
            npx_package: None,
        });
    }

    match config.effective_provider() {
        AgentProvider::Devin => {
            let program = resolve_devin_binary_with_probe(config, probe);
            let mut args = config.args.clone();
            if !is_devin_cloud(config) {
                if !has_model_arg(config) {
                    if let Some(model) = config
                        .model
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    {
                        args.push("--model".into());
                        args.push(model.to_owned());
                    }
                }
                if let Some(agent_type) = config
                    .agent_type
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    args.push("--agent-type".into());
                    args.push(agent_type.to_owned());
                }
            }
            Ok(ResolvedLaunch {
                program,
                args,
                extra_env: Vec::new(),
                is_mock: false,
                uses_npx: false,
                npx_package: None,
            })
        }
        AgentProvider::ClaudeCode => {
            let (program, args, uses_npx, npx_package) = resolve_adapter_or_npx(
                config,
                probe,
                trust,
                "Claude Code",
                &["claude-agent-acp", "claude-code-acp"],
                CLAUDE_ACP_NPX_PACKAGE,
            )?;
            let mut extra_env = Vec::new();
            if !config.env.contains_key("CLAUDE_CODE_EXECUTABLE") {
                if let Some(cli) = probe.find_binary(&["claude"]) {
                    extra_env.push(("CLAUDE_CODE_EXECUTABLE".into(), path_to_string(cli)));
                }
            }
            Ok(ResolvedLaunch {
                program,
                args,
                extra_env,
                is_mock: false,
                uses_npx,
                npx_package,
            })
        }
        AgentProvider::Codex => {
            let (program, args, uses_npx, npx_package) = resolve_adapter_or_npx(
                config,
                probe,
                trust,
                "Codex",
                &["codex-acp"],
                CODEX_ACP_NPX_PACKAGE,
            )?;
            let mut extra_env = Vec::new();
            if !config.env.contains_key("CODEX_PATH") {
                if let Some(cli) = probe.find_binary(&["codex"]) {
                    extra_env.push(("CODEX_PATH".into(), path_to_string(cli)));
                }
            }
            if area == Mode::Design {
                // Enforce read-only at process startup before post-session negotiation runs.
                extra_env.push(("INITIAL_AGENT_MODE".into(), "read-only".into()));
            }
            Ok(ResolvedLaunch {
                program,
                args,
                extra_env,
                is_mock: false,
                uses_npx,
                npx_package,
            })
        }
        AgentProvider::Custom => {
            if config.binary.trim().is_empty() {
                return Err(AppError::Acp(
                    "Informe o caminho do executável ACP personalizado.".into(),
                ));
            }
            Ok(ResolvedLaunch {
                program: config.binary.clone(),
                args: config.args.clone(),
                extra_env: Vec::new(),
                is_mock: false,
                uses_npx: false,
                npx_package: None,
            })
        }
    }
}

pub fn resolve_launch(
    config: &AcpHarnessConfig,
    area: Mode,
    current_exe: &Path,
    trust: &AdapterTrustStore,
) -> AppResult<ResolvedLaunch> {
    resolve_launch_with_probe(config, area, current_exe, &EnvProbe::from_system(), trust)
}

pub(super) fn diagnostic_paths(
    config: &AcpHarnessConfig,
    exe: &Path,
    trust: &AdapterTrustStore,
) -> (super::diagnostics::Diagnostic, Option<PathBuf>) {
    let mut report = super::diagnostics::Diagnostic::default();
    if config.use_mock_agent {
        report.executable = is_executable_file(exe);
        return (report, None);
    }
    let probe = EnvProbe::from_system();
    // Only public install locations can appear verbatim. Never serialize arbitrary PATH entries.
    let mut hidden = 0;
    for path in &probe.search_dirs {
        let known = ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"];
        if let Some(item) = known.iter().find(|name| path == Path::new(name)) {
            report.directories.push(item.to_string());
        } else if let Some(local) = dirs::home_dir().and_then(|home| {
            [".local/bin", ".devin/bin", ".claude/local", ".npm-global/bin"]
                .into_iter().find(|name| path == &home.join(name))
        }) {
            report.directories.push(format!("~/{local}"));
        } else {
            hidden += 1;
        }
    }
    if hidden > 0 {
        report.directories.push(format!("{hidden} pastas privadas omitidas"));
    }
    let provider = config.effective_provider();
    let cli = match provider {
        AgentProvider::Devin => probe.find_binary(&["devin"]),
        AgentProvider::ClaudeCode => probe.find_binary(&["claude"]),
        AgentProvider::Codex => probe.find_binary(&["codex"]),
        AgentProvider::Custom => None,
    };
    if let Ok(launch) = resolve_launch_with_probe(config, Mode::Design, exe, &probe, trust) {
        let path = Path::new(&launch.program);
        report.executable = if path.is_absolute() {
            is_executable_file(path)
        } else {
            path.components().count() == 1 && probe.find_binary(&[&launch.program]).is_some()
        };
    } else if config.binary.trim().is_empty() {
        report.needs_approval = detect_agents_with_probe(&probe,trust).iter()
            .any(|item| item.provider == provider && item.uses_npx_fallback && !item.npx_trusted);
    }
    (report, cli)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn make_fake_bin(dir: &Path, name: &str) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, "#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        }
        path
    }

    fn base_config(provider: Option<AgentProvider>, binary: &str, args: &[&str]) -> AcpHarnessConfig {
        AcpHarnessConfig {
            provider,
            binary: binary.into(),
            args: args.iter().map(|s| (*s).to_owned()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn infer_provider_recognizes_known_binaries_and_windows_suffixes() {
        assert_eq!(
            infer_provider("devin", &["acp".into()]),
            AgentProvider::Devin
        );
        assert_eq!(
            infer_provider(r"C:\bin\devin.exe", &["acp".into(), "--cloud".into()]),
            AgentProvider::Devin
        );
        assert_eq!(infer_provider("devin", &[]), AgentProvider::Custom);
        assert_eq!(
            infer_provider("/opt/bin/claude-agent-acp", &[]),
            AgentProvider::ClaudeCode
        );
        assert_eq!(
            infer_provider("claude-code-acp", &[]),
            AgentProvider::ClaudeCode
        );
        assert_eq!(
            infer_provider("/usr/local/bin/codex-acp", &[]),
            AgentProvider::Codex
        );
        assert_eq!(
            infer_provider("outro-agente", &["acp".into()]),
            AgentProvider::Custom
        );
        assert_eq!(infer_provider("", &[]), AgentProvider::Custom);
    }

    #[test]
    fn target_acp_mode_matches_provider_and_area_matrix() {
        let all_modes = [
            PermissionMode::Manual,
            PermissionMode::Edit,
            PermissionMode::Smart,
            PermissionMode::Bypass,
        ];

        // Devin (Code & Design)
        for (mode, expected) in [
            (PermissionMode::Manual, "accept-edits"),
            (PermissionMode::Edit, "accept-edits"),
            (PermissionMode::Smart, "smart"),
            (PermissionMode::Bypass, "bypass"),
        ] {
            let mut cfg = base_config(Some(AgentProvider::Devin), "devin", &["acp"]);
            cfg.permission_mode = Some(mode);
            assert_eq!(target_acp_mode(&cfg, Mode::Code).unwrap(), Some(expected));
            assert_eq!(target_acp_mode(&cfg, Mode::Design).unwrap(), Some(expected));
            assert_eq!(
                enforces_manual_write_guard(&cfg, Mode::Code),
                mode == PermissionMode::Manual
            );
            assert!(!enforces_manual_write_guard(&cfg, Mode::Design));
        }

        // Devin --cloud / --sandbox / mock -> None
        for args in [&["acp", "--cloud"][..], &["acp", "--cloud=1"][..], &["acp", "--sandbox"][..], &["acp", "--sandbox=1"][..]] {
            let cfg = base_config(Some(AgentProvider::Devin), "devin", args);
            assert_eq!(target_acp_mode(&cfg, Mode::Code).unwrap(), None);
            assert!(!enforces_manual_write_guard(&cfg, Mode::Code));
        }
        let mut mock = base_config(Some(AgentProvider::Devin), "devin", &["acp"]);
        mock.use_mock_agent = true;
        assert_eq!(target_acp_mode(&mock, Mode::Code).unwrap(), None);
        assert!(!enforces_manual_write_guard(&mock, Mode::Code));

        // Devin --permission-mode in args -> Err
        for args in [&["acp", "--permission-mode", "smart"][..], &["acp", "--permission-mode=bypass"][..]] {
            let cfg = base_config(Some(AgentProvider::Devin), "devin", args);
            assert!(target_acp_mode(&cfg, Mode::Code).is_err());
        }

        // ClaudeCode Code & Design
        for (mode, expected_code) in [
            (PermissionMode::Manual, "default"),
            (PermissionMode::Edit, "acceptEdits"),
            (PermissionMode::Smart, "auto"),
            (PermissionMode::Bypass, "bypassPermissions"),
        ] {
            let mut cfg = base_config(Some(AgentProvider::ClaudeCode), "", &[]);
            cfg.permission_mode = Some(mode);
            assert_eq!(
                target_acp_mode(&cfg, Mode::Code).unwrap(),
                Some(expected_code)
            );
            assert_eq!(target_acp_mode(&cfg, Mode::Design).unwrap(), Some("default"));
            assert_eq!(
                enforces_manual_write_guard(&cfg, Mode::Code),
                mode == PermissionMode::Manual
            );
            assert!(!enforces_manual_write_guard(&cfg, Mode::Design));
        }

        // Codex Code & Design
        for (mode, expected_code) in [
            (PermissionMode::Manual, "workspace-write"),
            (PermissionMode::Edit, "workspace-write"),
            (PermissionMode::Smart, "agent"),
            (PermissionMode::Bypass, "agent-full-access"),
        ] {
            let mut cfg = base_config(Some(AgentProvider::Codex), "", &[]);
            cfg.permission_mode = Some(mode);
            assert_eq!(
                target_acp_mode(&cfg, Mode::Code).unwrap(),
                Some(expected_code)
            );
            assert_eq!(
                target_acp_mode(&cfg, Mode::Design).unwrap(),
                Some("read-only")
            );
            assert_eq!(
                enforces_manual_write_guard(&cfg, Mode::Code),
                mode == PermissionMode::Manual
            );
            assert!(!enforces_manual_write_guard(&cfg, Mode::Design));
        }

        // Custom -> None for all modes and areas
        for mode in all_modes {
            let mut cfg = base_config(Some(AgentProvider::Custom), "my-agent", &[]);
            cfg.permission_mode = Some(mode);
            assert_eq!(target_acp_mode(&cfg, Mode::Code).unwrap(), None);
            assert_eq!(target_acp_mode(&cfg, Mode::Design).unwrap(), None);
            assert!(!enforces_manual_write_guard(&cfg, Mode::Code));
        }
    }

    #[test]
    fn resolve_launch_handles_devin_claude_codex_and_custom() {
        let bin_dir = tempfile::tempdir().unwrap();
        let trust_dir = tempfile::tempdir().unwrap();
        let trust = AdapterTrustStore::with_path(trust_dir.path().join("trust.json"));
        let current_exe = Path::new("/app/figmify");

        // Devin local appends --model and --agent-type; --cloud omits them.
        let mut devin = base_config(Some(AgentProvider::Devin), "devin", &["acp"]);
        devin.model = Some("swe-1.5".into());
        devin.agent_type = Some("planner".into());
        let probe_empty = EnvProbe::with_dirs(vec![]);
        let launch = resolve_launch_with_probe(&devin, Mode::Code, current_exe, &probe_empty, &trust).unwrap();
        assert_eq!(launch.program, "devin");
        assert_eq!(
            launch.args,
            vec!["acp", "--model", "swe-1.5", "--agent-type", "planner"]
        );
        assert!(!launch.uses_npx);
        assert!(launch.extra_env.is_empty());

        devin.args.push("--cloud".into());
        let cloud_launch =
            resolve_launch_with_probe(&devin, Mode::Code, current_exe, &probe_empty, &trust).unwrap();
        assert_eq!(cloud_launch.args, vec!["acp", "--cloud"]);

        // ClaudeCode npx fallback requires trust, never appends --model/--agent-type, and injects CLI path.
        let npx_path = make_fake_bin(bin_dir.path(), "npx");
        let claude_cli = make_fake_bin(bin_dir.path(), "claude");
        let probe_npx = EnvProbe::with_dirs(vec![bin_dir.path().to_path_buf()]);
        let mut claude = base_config(Some(AgentProvider::ClaudeCode), "", &[]);
        claude.model = Some("claude-sonnet".into());
        claude.agent_type = Some("ignored".into());

        let err = resolve_launch_with_probe(&claude, Mode::Code, current_exe, &probe_npx, &trust)
            .unwrap_err();
        assert!(err.to_string().contains(CLAUDE_ACP_NPX_PACKAGE));

        trust.approve(CLAUDE_ACP_NPX_PACKAGE).unwrap();
        let launch =
            resolve_launch_with_probe(&claude, Mode::Code, current_exe, &probe_npx, &trust).unwrap();
        assert_eq!(launch.program, npx_path.to_string_lossy());
        assert_eq!(launch.args, vec!["-y", CLAUDE_ACP_NPX_PACKAGE]);
        assert!(launch.uses_npx);
        assert_eq!(launch.npx_package, Some(CLAUDE_ACP_NPX_PACKAGE));
        assert_eq!(
            launch.extra_env,
            vec![(
                "CLAUDE_CODE_EXECUTABLE".into(),
                claude_cli.to_string_lossy().into_owned()
            )]
        );

        // Explicit CLAUDE_CODE_EXECUTABLE in config.env prevents overriding.
        claude
            .env
            .insert("CLAUDE_CODE_EXECUTABLE".into(), "/custom/claude".into());
        let launch_no_override =
            resolve_launch_with_probe(&claude, Mode::Code, current_exe, &probe_npx, &trust).unwrap();
        assert!(launch_no_override.extra_env.is_empty());

        // Codex injects CODEX_PATH when present and INITIAL_AGENT_MODE=read-only in Design mode.
        let codex_cli = make_fake_bin(bin_dir.path(), "codex");
        let mut codex = base_config(Some(AgentProvider::Codex), "", &[]);
        codex.model = Some("gpt-5".into());
        codex.agent_type = Some("ignored".into());

        assert!(
            resolve_launch_with_probe(&codex, Mode::Design, current_exe, &probe_npx, &trust).is_err()
        );
        trust.approve(CODEX_ACP_NPX_PACKAGE).unwrap();
        let design_launch =
            resolve_launch_with_probe(&codex, Mode::Design, current_exe, &probe_npx, &trust).unwrap();
        assert_eq!(design_launch.program, npx_path.to_string_lossy());
        assert_eq!(design_launch.args, vec!["-y", CODEX_ACP_NPX_PACKAGE]);
        assert_eq!(design_launch.npx_package, Some(CODEX_ACP_NPX_PACKAGE));
        assert_eq!(
            design_launch.extra_env,
            vec![
                ("CODEX_PATH".into(), codex_cli.to_string_lossy().into_owned()),
                ("INITIAL_AGENT_MODE".into(), "read-only".into()),
            ]
        );
        let code_launch =
            resolve_launch_with_probe(&codex, Mode::Code, current_exe, &probe_npx, &trust).unwrap();
        assert_eq!(
            code_launch.extra_env,
            vec![("CODEX_PATH".into(), codex_cli.to_string_lossy().into_owned())]
        );

        // Local adapter takes precedence over npx and needs no npx approval.
        let local_bin_dir = tempfile::tempdir().unwrap();
        let local_claude = make_fake_bin(local_bin_dir.path(), "claude-agent-acp");
        let local_probe = EnvProbe::with_dirs(vec![local_bin_dir.path().to_path_buf()]);
        let fresh_trust = AdapterTrustStore::with_path(trust_dir.path().join("fresh.json"));
        let local_launch = resolve_launch_with_probe(
            &base_config(Some(AgentProvider::ClaudeCode), "", &[]),
            Mode::Code,
            current_exe,
            &local_probe,
            &fresh_trust,
        )
        .unwrap();
        assert_eq!(local_launch.program, local_claude.to_string_lossy());
        assert!(!local_launch.uses_npx);
        assert_eq!(local_launch.npx_package, None);

        // Custom preserves binary/args verbatim and never uses npx.
        let mut custom = base_config(
            Some(AgentProvider::Custom),
            "my-acp-bin",
            &["--custom", "flag"],
        );
        custom.model = Some("ignored".into());
        custom.agent_type = Some("ignored".into());
        let custom_launch =
            resolve_launch_with_probe(&custom, Mode::Code, current_exe, &probe_npx, &fresh_trust)
                .unwrap();
        assert_eq!(custom_launch.program, "my-acp-bin");
        assert_eq!(custom_launch.args, vec!["--custom", "flag"]);
        assert!(!custom_launch.uses_npx);
        assert!(custom_launch.extra_env.is_empty());

        // Mock agent always resolves to current_exe with --acp-mock-agent.
        custom.use_mock_agent = true;
        let mock_launch =
            resolve_launch_with_probe(&custom, Mode::Code, current_exe, &probe_npx, &fresh_trust)
                .unwrap();
        assert!(mock_launch.is_mock);
        assert_eq!(mock_launch.program, "/app/figmify");
        assert_eq!(mock_launch.args, vec!["--acp-mock-agent"]);
    }

    #[test]
    fn detect_agents_prefers_primary_adapter_and_reports_npx_trust() {
        let dir1 = tempfile::tempdir().unwrap();
        let dir2 = tempfile::tempdir().unwrap();
        let trust_dir = tempfile::tempdir().unwrap();
        let trust = AdapterTrustStore::with_path(trust_dir.path().join("trust.json"));

        make_fake_bin(dir1.path(), "claude-code-acp");
        let preferred = make_fake_bin(dir2.path(), "claude-agent-acp");
        make_fake_bin(dir1.path(), "npx");
        trust.approve(CODEX_ACP_NPX_PACKAGE).unwrap();

        let probe = EnvProbe::with_dirs(vec![dir1.path().to_path_buf(), dir2.path().to_path_buf()]);
        let detected = detect_agents_with_probe(&probe, &trust);
        assert_eq!(detected.len(), 3);

        assert_eq!(detected[0].provider, AgentProvider::Devin);
        assert!(!detected[0].ready);
        assert!(!detected[0].uses_npx_fallback);

        assert_eq!(detected[1].provider, AgentProvider::ClaudeCode);
        assert!(detected[1].ready);
        assert_eq!(
            detected[1].adapter_path.as_deref(),
            Some(preferred.to_string_lossy().as_ref())
        );
        assert!(!detected[1].uses_npx_fallback);

        assert_eq!(detected[2].provider, AgentProvider::Codex);
        assert!(detected[2].ready);
        assert!(detected[2].adapter_path.is_none());
        assert!(detected[2].uses_npx_fallback);
        assert_eq!(
            detected[2].npx_package.as_deref(),
            Some(CODEX_ACP_NPX_PACKAGE)
        );
        assert!(detected[2].npx_trusted);
    }

    #[test]
    fn labels_and_auth_hints_cover_all_providers() {
        assert_eq!(display_name(AgentProvider::Devin), "Devin CLI");
        assert_eq!(display_name(AgentProvider::ClaudeCode), "Claude Code");
        assert_eq!(display_name(AgentProvider::Codex), "Codex");
        assert_eq!(display_name(AgentProvider::Custom), "Personalizado");

        assert_eq!(auth_login_hint(AgentProvider::Devin), "devin auth login");
        assert_eq!(auth_login_hint(AgentProvider::ClaudeCode), "claude login");
        assert_eq!(auth_login_hint(AgentProvider::Codex), "codex login");
        assert_eq!(
            auth_login_hint(AgentProvider::Custom),
            "Verifique a CLI configurada"
        );
    }

    #[test]
    fn has_model_arg_prevents_duplicate_devin_model_flag() {
        let trust_dir = tempfile::tempdir().unwrap();
        let trust = AdapterTrustStore::with_path(trust_dir.path().join("trust.json"));
        let probe = EnvProbe::with_dirs(vec![]);
        let current_exe = Path::new("/app/figmify");

        for args in [
            &["acp", "--model", "swe-1"][..],
            &["acp", "--model=swe-1"][..],
        ] {
            let mut devin = base_config(Some(AgentProvider::Devin), "devin", args);
            devin.model = Some("swe-2".into());
            assert!(has_model_arg(&devin));
            let launch =
                resolve_launch_with_probe(&devin, Mode::Code, current_exe, &probe, &trust).unwrap();
            assert_eq!(launch.args, args);
        }

        let devin_plain = base_config(Some(AgentProvider::Devin), "devin", &["acp"]);
        assert!(!has_model_arg(&devin_plain));

        let claude = base_config(Some(AgentProvider::ClaudeCode), "", &["--model", "x"]);
        assert!(!has_model_arg(&claude));
        let codex = base_config(Some(AgentProvider::Codex), "", &["--model=x"]);
        assert!(!has_model_arg(&codex));
        let custom = base_config(Some(AgentProvider::Custom), "my-agent", &["--model", "x"]);
        assert!(!has_model_arg(&custom));
    }

    #[test]
    fn resolve_devin_binary_probes_empty_and_bare_devin_names() {
        let bin_dir = tempfile::tempdir().unwrap();
        let devin_bin = make_fake_bin(bin_dir.path(), "devin");
        let probe = EnvProbe::with_dirs(vec![bin_dir.path().to_path_buf()]);
        let empty_probe = EnvProbe::with_dirs(vec![]);

        for binary in ["", "   ", "devin", "DEVIN", "devin.exe"] {
            let cfg = base_config(Some(AgentProvider::Devin), binary, &["acp"]);
            assert_eq!(
                resolve_devin_binary_with_probe(&cfg, &probe),
                devin_bin.to_string_lossy()
            );
            assert_eq!(resolve_devin_binary_with_probe(&cfg, &empty_probe), "devin");
        }

        let explicit = base_config(Some(AgentProvider::Devin), "/custom/path/devin", &["acp"]);
        assert_eq!(
            resolve_devin_binary_with_probe(&explicit, &probe),
            "/custom/path/devin"
        );
    }
}
