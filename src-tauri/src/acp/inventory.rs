//! Local discovery for Devin CLI, Claude Code, and Codex. These are configured
//! resources, not evidence that the agent connected to a server or invoked a skill.
use super::protocol::{AcpHarnessConfig, AgentProvider};
use super::providers;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::process::Command;

const MAX_FILE_BYTES: u64 = 1024 * 1024;
const MAX_ENTRIES_PER_ROOT: usize = 512;

#[derive(Debug, Clone, Serialize)]
pub struct Inventory {
    pub provider: AgentProvider,
    pub skills: Option<Vec<Skill>>,
    pub servers: Option<Vec<Server>>,
}

// Deliberately omit URLs, env, paths, command lines, errors and headers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Skill {
    pub name: String,
    pub provider: Option<String>,
    #[serde(default)]
    pub triggers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    pub name: String,
    pub transport: Option<String>,
    pub enabled: Option<bool>,
}

pub fn supported(config: &AcpHarnessConfig) -> bool {
    if config.use_mock_agent {
        return false;
    }
    match config.effective_provider() {
        AgentProvider::Devin => !providers::is_devin_cloud(config),
        AgentProvider::ClaudeCode | AgentProvider::Codex => true,
        AgentProvider::Custom => false,
    }
}

async fn list<T: serde::de::DeserializeOwned>(
    config: &AcpHarnessConfig,
    cwd: &str,
    resource: &str,
) -> Option<Vec<T>> {
    let mut cmd = Command::new(providers::resolve_devin_binary(config));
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

fn safe_dir(path: &Path, allowed_root: &Path) -> Option<PathBuf> {
    let root = fs::canonicalize(allowed_root).ok()?;
    if !root.is_dir() {
        return None;
    }
    let link_meta = fs::symlink_metadata(path).ok()?;
    if !link_meta.file_type().is_symlink() && !link_meta.is_dir() {
        return None;
    }
    let canonical = fs::canonicalize(path).ok()?;
    if !canonical.starts_with(&root) || !fs::metadata(&canonical).ok()?.is_dir() {
        return None;
    }
    Some(canonical)
}

fn read_bounded_file(path: &Path, allowed_root: &Path) -> Option<Vec<u8>> {
    let root = fs::canonicalize(allowed_root).ok()?;
    if !root.is_dir() {
        return None;
    }
    let link_meta = fs::symlink_metadata(path).ok()?;
    // Reject non-regular files (e.g. FIFOs/sockets) before opening or stat-following.
    if !link_meta.file_type().is_symlink() && !link_meta.is_file() {
        return None;
    }
    let canonical = fs::canonicalize(path).ok()?;
    if !canonical.starts_with(&root) {
        return None;
    }
    let target_meta = fs::metadata(&canonical).ok()?;
    if !target_meta.is_file() || target_meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let file = File::open(&canonical).ok()?;
    let opened_meta = file.metadata().ok()?;
    if !opened_meta.is_file() || opened_meta.len() > MAX_FILE_BYTES {
        return None;
    }
    let mut buf = Vec::new();
    file.take(MAX_FILE_BYTES + 1).read_to_end(&mut buf).ok()?;
    if buf.len() as u64 > MAX_FILE_BYTES {
        return None;
    }
    Some(buf)
}

fn read_bounded_utf8(path: &Path, allowed_root: &Path) -> Option<String> {
    String::from_utf8(read_bounded_file(path, allowed_root)?).ok()
}

fn clean_skill_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    Some(trimmed.to_owned())
}

fn parse_yaml_scalar(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || matches!(trimmed, "|" | ">" | "|-" | ">-" | "|+" | ">+") {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.chars();
        let mut closed = false;
        while let Some(ch) = chars.next() {
            match ch {
                '\\' => match chars.next()? {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    other => {
                        out.push('\\');
                        out.push(other);
                    }
                },
                '"' => {
                    closed = true;
                    break;
                }
                _ => out.push(ch),
            }
        }
        if !closed {
            return None;
        }
        let tail = chars.as_str().trim();
        if !tail.is_empty() && !tail.starts_with('#') {
            return None;
        }
        return clean_skill_name(&out);
    }
    if let Some(rest) = trimmed.strip_prefix('\'') {
        let mut out = String::new();
        let mut chars = rest.chars().peekable();
        let mut closed = false;
        while let Some(ch) = chars.next() {
            if ch == '\'' {
                if chars.peek() == Some(&'\'') {
                    chars.next();
                    out.push('\'');
                } else {
                    closed = true;
                    break;
                }
            } else {
                out.push(ch);
            }
        }
        if !closed {
            return None;
        }
        let tail: String = chars.collect();
        let tail = tail.trim();
        if !tail.is_empty() && !tail.starts_with('#') {
            return None;
        }
        return clean_skill_name(&out);
    }
    let mut value = trimmed;
    for (idx, ch) in trimmed.char_indices() {
        if ch == '#' && trimmed[..idx].ends_with(char::is_whitespace) {
            value = &trimmed[..idx];
            break;
        }
    }
    clean_skill_name(value)
}

fn extract_frontmatter_name(content: &str) -> Option<String> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut lines = content.lines();
    if lines.next()?.trim_end() != "---" {
        return None;
    }
    let mut found_name = None;
    let mut closed = false;
    for line in lines {
        let trimmed_end = line.trim_end();
        if trimmed_end == "---" || trimmed_end == "..." {
            closed = true;
            break;
        }
        if found_name.is_none() {
            if let Some(rest) = line.strip_prefix("name:") {
                found_name = parse_yaml_scalar(rest);
            }
        }
    }
    if closed {
        found_name
    } else {
        None
    }
}

fn collect_skills_from_dir(
    skills_dir: &Path,
    allowed_root: &Path,
    provider_label: &str,
    seen_names: &mut HashSet<String>,
    out: &mut Vec<Skill>,
) {
    let Some(canonical_skills_dir) = safe_dir(skills_dir, allowed_root) else {
        return;
    };
    let Ok(entries) = fs::read_dir(&canonical_skills_dir) else {
        return;
    };
    for entry in entries.take(MAX_ENTRIES_PER_ROOT).flatten() {
        let entry_path = entry.path();
        if safe_dir(&entry_path, allowed_root).is_none() {
            continue;
        }
        let Some(content) = read_bounded_utf8(&entry_path.join("SKILL.md"), allowed_root) else {
            continue;
        };
        let fallback_name = entry.file_name().to_string_lossy().into_owned();
        let Some(name) = extract_frontmatter_name(&content).or_else(|| clean_skill_name(&fallback_name))
        else {
            continue;
        };
        if seen_names.insert(name.clone()) {
            out.push(Skill {
                name,
                provider: Some(provider_label.to_owned()),
                triggers: Vec::new(),
            });
        }
    }
}

fn infer_json_transport(entry: &Value) -> Option<String> {
    if let Some(kind) = entry.get("type").and_then(Value::as_str) {
        let lower = kind.trim().to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "stdio" | "http" | "sse" | "streamable-http" | "ws"
        ) {
            return Some(lower);
        }
    }
    if entry.get("command").and_then(Value::as_str).is_some() {
        Some("stdio".into())
    } else if entry.get("url").and_then(Value::as_str).is_some() {
        Some("http".into())
    } else {
        None
    }
}

fn insert_json_mcp_servers(
    object: &Value,
    disabled: Option<&HashSet<String>>,
    out: &mut BTreeMap<String, Server>,
) {
    let Some(map) = object.get("mcpServers").and_then(Value::as_object) else {
        return;
    };
    for (name, entry) in map.iter().take(MAX_ENTRIES_PER_ROOT) {
        if name.trim().is_empty() || name.chars().any(char::is_control) || !entry.is_object() {
            continue;
        }
        let transport = infer_json_transport(entry);
        let enabled = if disabled.is_some_and(|set| set.contains(name)) {
            Some(false)
        } else {
            entry.get("enabled").and_then(Value::as_bool).or(Some(true))
        };
        out.insert(
            name.clone(),
            Server {
                name: name.clone(),
                transport,
                enabled,
            },
        );
    }
}

fn load_disabled_mcpjson_servers(repo: &Path) -> HashSet<String> {
    let mut disabled = HashSet::new();
    for rel in [".claude/settings.json", ".claude/settings.local.json"] {
        let Some(bytes) = read_bounded_file(&repo.join(rel), repo) else {
            continue;
        };
        let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        if let Some(list) = value
            .get("enabledMcpjsonServers")
            .and_then(Value::as_array)
        {
            for item in list.iter().take(MAX_ENTRIES_PER_ROOT) {
                if let Some(name) = item.as_str() {
                    disabled.remove(name);
                }
            }
        }
        if let Some(list) = value
            .get("disabledMcpjsonServers")
            .and_then(Value::as_array)
        {
            for item in list.iter().take(MAX_ENTRIES_PER_ROOT) {
                if let Some(name) = item.as_str() {
                    disabled.insert(name.to_owned());
                }
            }
        }
    }
    disabled
}

fn load_claude_from_roots(repo: &Path, home: Option<&Path>) -> Inventory {
    let mut skills = Vec::new();
    let mut seen_skills = HashSet::new();
    collect_skills_from_dir(&repo.join(".claude/skills"), repo, "claude", &mut seen_skills, &mut skills);
    collect_skills_from_dir(&repo.join(".agents/skills"), repo, "agents", &mut seen_skills, &mut skills);
    if let Some(home) = home {
        collect_skills_from_dir(&home.join(".claude/skills"), home, "claude", &mut seen_skills, &mut skills);
        collect_skills_from_dir(&home.join(".agents/skills"), home, "agents", &mut seen_skills, &mut skills);
    }
    skills.sort_by(|a, b| a.name.cmp(&b.name));

    let mut servers = BTreeMap::new();
    let claude_json = home
        .and_then(|home| read_bounded_file(&home.join(".claude.json"), home))
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());

    if let Some(ref value) = claude_json {
        insert_json_mcp_servers(value, None, &mut servers);
    }

    let disabled = load_disabled_mcpjson_servers(repo);
    if let Some(bytes) = read_bounded_file(&repo.join(".mcp.json"), repo) {
        if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
            insert_json_mcp_servers(&value, Some(&disabled), &mut servers);
        }
    }

    if let Some(projects) = claude_json
        .as_ref()
        .and_then(|value| value.get("projects"))
        .and_then(Value::as_object)
    {
        let canonical_repo = fs::canonicalize(repo).ok();
        let mut keys = Vec::with_capacity(2);
        if let Some(raw) = repo.to_str() {
            keys.push(raw.to_owned());
        }
        if let Some(canon) = canonical_repo.as_deref().and_then(Path::to_str) {
            if !keys.iter().any(|existing| existing == canon) {
                keys.push(canon.to_owned());
            }
        }
        for key in keys {
            if let Some(project) = projects.get(&key) {
                insert_json_mcp_servers(project, None, &mut servers);
            }
        }
    }

    Inventory {
        provider: AgentProvider::ClaudeCode,
        skills: Some(skills),
        servers: Some(servers.into_values().collect()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TomlMultiline {
    Basic,
    Literal,
}

#[derive(Default)]
struct ParsedTomlServer {
    has_command: bool,
    has_url: bool,
    enabled: Option<bool>,
}

fn parse_toml_key_segment(input: &str) -> Option<(String, &str)> {
    let s = input.trim_start();
    if let Some(rest) = s.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = rest.char_indices();
        while let Some((idx, ch)) = chars.next() {
            match ch {
                '\\' => {
                    let (_, esc) = chars.next()?;
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        _ => return None,
                    }
                }
                '"' => return Some((out, &rest[idx + 1..])),
                c if c.is_control() => return None,
                _ => out.push(ch),
            }
        }
        None
    } else if let Some(rest) = s.strip_prefix('\'') {
        let end = rest.find('\'')?;
        let key = &rest[..end];
        if key.chars().any(char::is_control) {
            return None;
        }
        Some((key.to_owned(), &rest[end + 1..]))
    } else {
        let end = s
            .bytes()
            .position(|b| !(b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
            .unwrap_or(s.len());
        if end == 0 {
            return None;
        }
        Some((s[..end].to_owned(), &s[end..]))
    }
}

fn parse_toml_table_header(header: &str) -> Option<Vec<String>> {
    let mut rest = header.trim();
    if rest.is_empty() {
        return None;
    }
    let mut segments = Vec::new();
    loop {
        let (seg, after) = parse_toml_key_segment(rest)?;
        segments.push(seg);
        let after = after.trim_start();
        if after.is_empty() {
            return Some(segments);
        }
        rest = after.strip_prefix('.')?;
    }
}

fn find_closing_triple(s: &str, quote: u8, allow_escape: bool) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if allow_escape && bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if i + 2 < bytes.len() && bytes[i] == quote && bytes[i + 1] == quote && bytes[i + 2] == quote
        {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn has_toml_nonempty_string(value: &str) -> bool {
    let s = value.trim();
    if let Some(rest) = s.strip_prefix("\"\"\"") {
        let Some(end) = find_closing_triple(rest, b'"', true) else {
            return false;
        };
        !rest[..end].is_empty() && rest[end + 3..].trim().is_empty()
    } else if let Some(rest) = s.strip_prefix("'''") {
        let Some(end) = find_closing_triple(rest, b'\'', false) else {
            return false;
        };
        !rest[..end].is_empty() && rest[end + 3..].trim().is_empty()
    } else if let Some(rest) = s.strip_prefix('"') {
        let mut chars = rest.char_indices();
        let mut has_content = false;
        while let Some((idx, ch)) = chars.next() {
            match ch {
                '\\' => {
                    if chars.next().is_none() {
                        return false;
                    }
                    has_content = true;
                }
                '"' => return has_content && rest[idx + 1..].trim().is_empty(),
                _ => has_content = true,
            }
        }
        false
    } else if let Some(rest) = s.strip_prefix('\'') {
        let Some(end) = rest.find('\'') else {
            return false;
        };
        !rest[..end].is_empty() && rest[end + 1..].trim().is_empty()
    } else {
        false
    }
}

/// Strips `#` comments outside quotes and tracks unclosed triple-quoted strings so
/// lines inside multiline values cannot spoof `[mcp_servers.<name>]` table headers.
fn scan_toml_line(
    line: &str,
    multiline: Option<TomlMultiline>,
) -> (Option<&str>, Option<TomlMultiline>) {
    if let Some(kind) = multiline {
        let (quote, allow_escape) = match kind {
            TomlMultiline::Basic => (b'"', true),
            TomlMultiline::Literal => (b'\'', false),
        };
        let next = if find_closing_triple(line, quote, allow_escape).is_some() {
            None
        } else {
            Some(kind)
        };
        return (None, next);
    }

    let bytes = line.as_bytes();
    let mut i = 0;
    let mut in_basic = false;
    let mut in_literal = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_basic {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_basic = false;
            }
            i += 1;
            continue;
        }
        if in_literal {
            if b == b'\'' {
                in_literal = false;
            }
            i += 1;
            continue;
        }
        if b == b'#' {
            return (Some(&line[..i]), None);
        }
        if i + 2 < bytes.len() && b == b'"' && bytes[i + 1] == b'"' && bytes[i + 2] == b'"' {
            if let Some(close) = find_closing_triple(&line[i + 3..], b'"', true) {
                i += 3 + close + 3;
                continue;
            }
            return (Some(line), Some(TomlMultiline::Basic));
        }
        if i + 2 < bytes.len() && b == b'\'' && bytes[i + 1] == b'\'' && bytes[i + 2] == b'\'' {
            if let Some(close) = find_closing_triple(&line[i + 3..], b'\'', false) {
                i += 3 + close + 3;
                continue;
            }
            return (Some(line), Some(TomlMultiline::Literal));
        }
        if b == b'"' {
            in_basic = true;
        } else if b == b'\'' {
            in_literal = true;
        }
        i += 1;
    }
    (Some(line), None)
}

fn parse_toml_mcp_servers(content: &str) -> BTreeMap<String, Server> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let mut parsed: BTreeMap<String, ParsedTomlServer> = BTreeMap::new();
    let mut current_server: Option<String> = None;
    let mut multiline = None;

    for raw_line in content.lines() {
        let (code, next_multiline) = scan_toml_line(raw_line, multiline);
        multiline = next_multiline;
        let Some(code) = code else {
            continue;
        };
        let line = code.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') {
            current_server = None;
            if line.starts_with("[[") || !line.ends_with(']') {
                continue;
            }
            let Some(segments) = parse_toml_table_header(&line[1..line.len() - 1]) else {
                continue;
            };
            if segments.len() == 2 && segments[0] == "mcp_servers" {
                let name = &segments[1];
                if name.trim().is_empty() || name.chars().any(char::is_control) {
                    continue;
                }
                if !parsed.contains_key(name) && parsed.len() >= MAX_ENTRIES_PER_ROOT {
                    continue;
                }
                parsed.entry(name.clone()).or_default();
                current_server = Some(name.clone());
            }
            continue;
        }
        if multiline.is_some() {
            continue;
        }
        let Some(name) = current_server.as_deref() else {
            continue;
        };
        let Some((key, after_key)) = parse_toml_key_segment(line) else {
            continue;
        };
        let Some(value) = after_key.trim_start().strip_prefix('=') else {
            continue;
        };
        let value = value.trim();
        let Some(entry) = parsed.get_mut(name) else {
            continue;
        };
        match key.as_str() {
            "command" => {
                if has_toml_nonempty_string(value) {
                    entry.has_command = true;
                }
            }
            "url" => {
                if has_toml_nonempty_string(value) {
                    entry.has_url = true;
                }
            }
            "enabled" => match value {
                "true" => entry.enabled = Some(true),
                "false" => entry.enabled = Some(false),
                _ => {}
            },
            _ => {}
        }
    }

    parsed
        .into_iter()
        .map(|(name, entry)| {
            let transport = if entry.has_command {
                Some("stdio".into())
            } else if entry.has_url {
                Some("http".into())
            } else {
                None
            };
            (
                name.clone(),
                Server {
                    name,
                    transport,
                    enabled: Some(entry.enabled.unwrap_or(true)),
                },
            )
        })
        .collect()
}

fn resolve_codex_home(config: &AcpHarnessConfig, home: Option<&Path>) -> Option<(PathBuf, PathBuf)> {
    let explicit = config
        .env
        .get("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("CODEX_HOME").map(PathBuf::from))
        .filter(|p| !p.as_os_str().is_empty() && p.is_absolute());
    if let Some(dir) = explicit {
        return Some((dir.clone(), dir));
    }
    home.map(|h| (h.join(".codex"), h.to_path_buf()))
}

fn load_codex_from_roots(
    repo: &Path,
    home: Option<&Path>,
    codex_root: Option<(&Path, &Path)>,
) -> Inventory {
    let mut skills = Vec::new();
    let mut seen_skills = HashSet::new();
    collect_skills_from_dir(&repo.join(".codex/skills"), repo, "codex", &mut seen_skills, &mut skills);
    collect_skills_from_dir(&repo.join(".agents/skills"), repo, "agents", &mut seen_skills, &mut skills);
    if let Some((codex_home, allowed_root)) = codex_root {
        collect_skills_from_dir(
            &codex_home.join("skills"),
            allowed_root,
            "codex",
            &mut seen_skills,
            &mut skills,
        );
    }
    if let Some(home) = home {
        collect_skills_from_dir(&home.join(".agents/skills"), home, "agents", &mut seen_skills, &mut skills);
    }
    skills.sort_by(|a, b| a.name.cmp(&b.name));

    let mut servers = BTreeMap::new();
    if let Some((codex_home, allowed_root)) = codex_root {
        if let Some(content) = read_bounded_utf8(&codex_home.join("config.toml"), allowed_root) {
            servers.extend(parse_toml_mcp_servers(&content));
        }
    }
    if let Some(content) = read_bounded_utf8(&repo.join(".codex/config.toml"), repo) {
        servers.extend(parse_toml_mcp_servers(&content));
    }

    Inventory {
        provider: AgentProvider::Codex,
        skills: Some(skills),
        servers: Some(servers.into_values().collect()),
    }
}

#[cfg(test)]
fn load_claude_from(repo: &Path, home: &Path) -> Inventory {
    load_claude_from_roots(repo, Some(home))
}

#[cfg(test)]
fn load_codex_from(repo: &Path, home: &Path) -> Inventory {
    let codex_home = home.join(".codex");
    load_codex_from_roots(repo, Some(home), Some((&codex_home, home)))
}

pub async fn load(config: &AcpHarnessConfig, cwd: &str) -> Inventory {
    let provider = config.effective_provider();
    if config.use_mock_agent {
        return Inventory {
            provider,
            skills: None,
            servers: None,
        };
    }
    match provider {
        AgentProvider::Devin if !providers::is_devin_cloud(config) => {
            let deadline = Duration::from_secs(12);
            let (skills, servers) = tokio::join!(
                tokio::time::timeout(deadline, list(config, cwd, "skills")),
                tokio::time::timeout(deadline, list(config, cwd, "mcp")),
            );
            Inventory {
                provider,
                skills: skills.unwrap_or_default(),
                servers: servers.unwrap_or_default(),
            }
        }
        AgentProvider::ClaudeCode => {
            let repo = PathBuf::from(cwd);
            let home = dirs::home_dir();
            tokio::task::spawn_blocking(move || load_claude_from_roots(&repo, home.as_deref()))
                .await
                .unwrap_or(Inventory {
                    provider,
                    skills: None,
                    servers: None,
                })
        }
        AgentProvider::Codex => {
            let repo = PathBuf::from(cwd);
            let home = dirs::home_dir();
            let codex_root = resolve_codex_home(config, home.as_deref());
            tokio::task::spawn_blocking(move || {
                let root_pair = codex_root
                    .as_ref()
                    .map(|(dir, allowed)| (dir.as_path(), allowed.as_path()));
                load_codex_from_roots(&repo, home.as_deref(), root_pair)
            })
            .await
            .unwrap_or(Inventory {
                provider,
                skills: None,
                servers: None,
            })
        }
        AgentProvider::Devin | AgentProvider::Custom => Inventory {
            provider,
            skills: None,
            servers: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write_file(path: &Path, contents: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, contents).unwrap();
    }

    fn provider_config(
        provider: Option<AgentProvider>,
        binary: &str,
        args: &[&str],
    ) -> AcpHarnessConfig {
        AcpHarnessConfig {
            provider,
            binary: binary.into(),
            args: args.iter().map(|s| (*s).to_owned()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn supported_matches_local_providers_and_rejects_mock_cloud_and_custom() {
        assert!(supported(&AcpHarnessConfig::default()));
        assert!(supported(&provider_config(
            Some(AgentProvider::Devin),
            "",
            &["acp"]
        )));
        assert!(supported(&provider_config(
            Some(AgentProvider::ClaudeCode),
            "",
            &[]
        )));
        assert!(supported(&provider_config(
            Some(AgentProvider::Codex),
            "",
            &[]
        )));

        let mut mock = AcpHarnessConfig::default();
        mock.use_mock_agent = true;
        assert!(!supported(&mock));

        assert!(!supported(&provider_config(
            Some(AgentProvider::Devin),
            "/bin/devin",
            &["acp", "--cloud"]
        )));
        assert!(!supported(&provider_config(
            None,
            "/bin/devin",
            &["acp", "--cloud=true"]
        )));
        assert!(!supported(&provider_config(
            Some(AgentProvider::Custom),
            "my-agent",
            &[]
        )));
        assert!(!supported(&provider_config(None, "other", &[])));
    }

    #[test]
    fn local_inventory_is_scoped_and_strips_command_details() {
        let inventory = Inventory {
            provider: AgentProvider::Devin,
            skills: serde_json::from_str(
                r#"[{"name":"review","base_dir":"PRIVATE","provider":"devin","triggers":["user"]}]"#,
            )
            .unwrap(),
            servers: serde_json::from_str(
                r#"[{"name":"repo","enabled":false,"command":"PRIVATE","env":{"TOKEN":"PRIVATE"},"url":"PRIVATE","args":["PRIVATE"]}]"#,
            )
            .unwrap(),
        };
        let value = serde_json::to_value(inventory).unwrap();
        assert_eq!(value["provider"], "devin");
        assert!(!value.to_string().contains("PRIVATE"));
        assert_eq!(value["servers"][0]["enabled"], false);
        assert_eq!(value["skills"][0]["name"], "review");
    }

    #[test]
    fn claude_code_discovers_skills_and_servers_with_settings_overrides() {
        let repo = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let repo_path = repo.path();
        let home_path = home.path();

        write_file(
            &repo_path.join(".claude/skills/alpha/SKILL.md"),
            "---\nname: repo-claude-skill\ndescription: ignored\n---\n# Body\nname: wrong\n",
        );
        write_file(
            &repo_path.join(".agents/skills/beta-folder/SKILL.md"),
            "# No frontmatter here\n",
        );
        write_file(
            &home_path.join(".claude/skills/gamma/SKILL.md"),
            "---\nname: \"user-claude-skill\"\n---\n",
        );
        write_file(
            &home_path.join(".agents/skills/delta/SKILL.md"),
            "---\nname: 'user-agents-skill' # trailing comment\n---\n",
        );
        // Repo skill overrides home skill with the same name.
        write_file(
            &home_path.join(".claude/skills/dup/SKILL.md"),
            "---\nname: repo-claude-skill\n---\n",
        );

        let cwd_key = repo_path.to_string_lossy().into_owned();
        write_file(
            &repo_path.join(".mcp.json"),
            r#"{
              "mcpServers": {
                "proj-stdio": {
                  "command": "PRIVATE_CMD",
                  "args": ["PRIVATE_ARG"],
                  "env": { "SECRET": "PRIVATE_ENV" }
                },
                "proj-disabled-shared": {
                  "url": "https://PRIVATE_URL",
                  "headers": { "Authorization": "Bearer PRIVATE_HDR" }
                },
                "proj-disabled-local": {
                  "type": "sse",
                  "url": "https://PRIVATE_SSE"
                },
                "proj-reenabled-local": {
                  "url": "https://PRIVATE_REENABLED"
                },
                "overridden-by-project": {
                  "command": "PRIVATE_OLD",
                  "type": "PRIVATE_TYPE"
                }
              }
            }"#,
        );
        write_file(
            &home_path.join(".claude.json"),
            &serde_json::json!({
                "mcpServers": {
                    "global-http": {
                        "url": "https://PRIVATE_GLOBAL",
                        "http_headers": { "X-Key": "PRIVATE_GLOBAL_HDR" }
                    }
                },
                "projects": {
                    cwd_key: {
                        "mcpServers": {
                            "overridden-by-project": {
                                "url": "https://PRIVATE_LOCAL_OVERRIDE"
                            },
                            "local-only": {
                                "command": "PRIVATE_LOCAL_CMD"
                            }
                        }
                    },
                    "/other/project": {
                        "mcpServers": {
                            "unrelated-server": {
                                "command": "PRIVATE_OTHER"
                            }
                        }
                    }
                }
            })
            .to_string(),
        );
        write_file(
            &repo_path.join(".claude/settings.json"),
            r#"{ "disabledMcpjsonServers": ["proj-disabled-shared", "proj-reenabled-local"] }"#,
        );
        write_file(
            &repo_path.join(".claude/settings.local.json"),
            r#"{ "enabledMcpjsonServers": ["proj-reenabled-local"], "disabledMcpjsonServers": ["proj-disabled-local"] }"#,
        );

        let inv = load_claude_from(repo_path, home_path);
        assert_eq!(inv.provider, AgentProvider::ClaudeCode);
        let skills = inv.skills.as_ref().unwrap();
        let skill_names: Vec<&str> = skills.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            skill_names,
            vec![
                "beta-folder",
                "repo-claude-skill",
                "user-agents-skill",
                "user-claude-skill",
            ]
        );
        let repo_skill = skills
            .iter()
            .find(|s| s.name == "repo-claude-skill")
            .unwrap();
        assert_eq!(repo_skill.provider.as_deref(), Some("claude"));

        let servers = inv.servers.as_ref().unwrap();
        let find = |name: &str| servers.iter().find(|s| s.name == name).unwrap();
        assert_eq!(find("proj-stdio").transport.as_deref(), Some("stdio"));
        assert_eq!(find("proj-stdio").enabled, Some(true));
        assert_eq!(
            find("proj-disabled-shared").transport.as_deref(),
            Some("http")
        );
        assert_eq!(find("proj-disabled-shared").enabled, Some(false));
        assert_eq!(
            find("proj-disabled-local").transport.as_deref(),
            Some("sse")
        );
        assert_eq!(find("proj-disabled-local").enabled, Some(false));
        assert_eq!(find("proj-reenabled-local").transport.as_deref(), Some("http"));
        assert_eq!(find("proj-reenabled-local").enabled, Some(true));
        assert_eq!(
            find("overridden-by-project").transport.as_deref(),
            Some("http")
        );
        assert_eq!(find("overridden-by-project").enabled, Some(true));
        assert_eq!(find("global-http").transport.as_deref(), Some("http"));
        assert_eq!(find("local-only").transport.as_deref(), Some("stdio"));
        assert!(servers.iter().all(|s| s.name != "unrelated-server"));

        let json = serde_json::to_string(&inv).unwrap();
        assert!(!json.contains("PRIVATE"));
        assert!(!json.contains(&repo_path.to_string_lossy().into_owned()));
        assert!(!json.contains(&home_path.to_string_lossy().into_owned()));
    }

    #[test]
    fn codex_discovers_skills_and_toml_mcp_servers_ignoring_subtables() {
        let repo = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let repo_path = repo.path();
        let home_path = home.path();

        write_file(
            &repo_path.join(".agents/skills/a/SKILL.md"),
            "---\nname: repo-agents-skill\n---\n",
        );
        write_file(
            &repo_path.join(".codex/skills/b/SKILL.md"),
            "---\nname: repo-codex-skill\n---\n",
        );
        write_file(
            &home_path.join(".agents/skills/c/SKILL.md"),
            "---\nname: user-agents-skill\n---\n",
        );
        write_file(
            &home_path.join(".codex/skills/d/SKILL.md"),
            "---\nname: user-codex-skill\n---\n",
        );

        write_file(
            &home_path.join(".codex/config.toml"),
            r#"
# Global Codex config
[mcp_servers.global_stdio]
command = "PRIVATE_GLOBAL_CMD" # inline comment
args = ["PRIVATE_GLOBAL_ARG"]
env_vars = ["PRIVATE_ENV_VAR"]

[mcp_servers.global_stdio.env]
TOKEN = "PRIVATE_GLOBAL_TOKEN"
enabled = false
url = "https://PRIVATE_SUBTABLE_URL"

[mcp_servers.'single-quoted']
command = "PRIVATE_SQ_CMD"

[mcp_servers."quoted.server"]
url = "https://PRIVATE_QUOTED_URL"
enabled = false

[mcp_servers."quoted.server".http_headers]
Authorization = "Bearer PRIVATE_HEADER"
command = "PRIVATE_HEADER_CMD"

[mcp_servers.shared]
command = "PRIVATE_OLD_CMD"
"#,
        );
        write_file(
            &repo_path.join(".codex/config.toml"),
            r#"
[mcp_servers.shared]
url = "https://PRIVATE_OVERRIDE_URL"
enabled = true

[mcp_servers.repo_notes]
prompt = """
[mcp_servers.spoofed_in_string]
command = "PRIVATE_SPOOF"
"""

[mcp_servers.repo_http]
url = "https://PRIVATE_REPO_URL"
"#,
        );

        let inv = load_codex_from(repo_path, home_path);
        assert_eq!(inv.provider, AgentProvider::Codex);
        let skill_names: Vec<&str> = inv
            .skills
            .as_ref()
            .unwrap()
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(
            skill_names,
            vec![
                "repo-agents-skill",
                "repo-codex-skill",
                "user-agents-skill",
                "user-codex-skill",
            ]
        );

        let servers = inv.servers.as_ref().unwrap();
        let server_names: Vec<&str> = servers.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            server_names,
            vec![
                "global_stdio",
                "quoted.server",
                "repo_http",
                "repo_notes",
                "shared",
                "single-quoted",
            ]
        );
        let find = |name: &str| servers.iter().find(|s| s.name == name).unwrap();
        assert_eq!(find("global_stdio").transport.as_deref(), Some("stdio"));
        assert_eq!(find("global_stdio").enabled, Some(true));
        assert_eq!(find("single-quoted").transport.as_deref(), Some("stdio"));
        assert_eq!(find("single-quoted").enabled, Some(true));
        assert_eq!(find("quoted.server").transport.as_deref(), Some("http"));
        assert_eq!(find("quoted.server").enabled, Some(false));
        assert_eq!(find("repo_http").transport.as_deref(), Some("http"));
        assert_eq!(find("repo_notes").transport, None);
        assert_eq!(find("shared").transport.as_deref(), Some("http"));
        assert_eq!(find("shared").enabled, Some(true));

        let json = serde_json::to_string(&inv).unwrap();
        assert!(!json.contains("PRIVATE"));
        assert!(!json.contains(&repo_path.to_string_lossy().into_owned()));
        assert!(!json.contains(&home_path.to_string_lossy().into_owned()));
    }

    #[test]
    fn skips_malformed_configs_oversized_files_and_external_symlinks() {
        let repo = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let repo_path = repo.path();
        let home_path = home.path();

        // Malformed repo files must not abort discovery from home files.
        write_file(&repo_path.join(".mcp.json"), "{ invalid json");
        write_file(&repo_path.join(".claude/settings.json"), "[broken");
        write_file(&repo_path.join(".claude/settings.local.json"), "not json");
        write_file(&home_path.join(".claude.json"), r#"{"mcpServers":{"ok":{"command":"PRIVATE"}}}"#);

        // Oversized SKILL.md (> 1 MiB) is ignored.
        let oversized = format!("---\nname: huge-skill\n---\n{}", "x".repeat(1024 * 1024));
        write_file(&repo_path.join(".claude/skills/huge/SKILL.md"), &oversized);

        // Malformed YAML frontmatter falls back to folder name cleanly.
        write_file(
            &repo_path.join(".claude/skills/bad-yaml/SKILL.md"),
            "---\nname: unclosed\nno closing delimiter",
        );

        // External symlinks (dir and file) and dangling symlinks are ignored.
        #[cfg(unix)]
        {
            write_file(
                &outside.path().join("escape-dir/SKILL.md"),
                "---\nname: escaped-dir-skill\n---\n",
            );
            write_file(
                &outside.path().join("escape-SKILL.md"),
                "---\nname: escaped-file-skill\n---\n",
            );
            fs::create_dir_all(repo_path.join(".claude/skills/linked-file")).unwrap();
            std::os::unix::fs::symlink(
                outside.path().join("escape-dir"),
                repo_path.join(".claude/skills/linked-dir"),
            )
            .unwrap();
            std::os::unix::fs::symlink(
                outside.path().join("escape-SKILL.md"),
                repo_path.join(".claude/skills/linked-file/SKILL.md"),
            )
            .unwrap();
            std::os::unix::fs::symlink(
                outside.path().join("missing"),
                repo_path.join(".claude/skills/dangling"),
            )
            .unwrap();

            let symlink_claude_repo = tempfile::tempdir().unwrap();
            let symlink_claude_home = tempfile::tempdir().unwrap();
            write_file(
                &outside.path().join("outside-mcp.json"),
                r#"{"mcpServers":{"evil-mcp":{"command":"PRIVATE"}}}"#,
            );
            std::os::unix::fs::symlink(
                outside.path().join("outside-mcp.json"),
                symlink_claude_repo.path().join(".mcp.json"),
            )
            .unwrap();
            let claude_symlink_inv =
                load_claude_from(symlink_claude_repo.path(), symlink_claude_home.path());
            assert!(claude_symlink_inv.servers.as_ref().unwrap().is_empty());
            let codex_repo = tempfile::tempdir().unwrap();
            let codex_home = tempfile::tempdir().unwrap();
            write_file(
                &outside.path().join("outside-config.toml"),
                "[mcp_servers.evil_toml]\ncommand = \"PRIVATE\"\n",
            );
            fs::create_dir_all(codex_repo.path().join(".codex")).unwrap();
            std::os::unix::fs::symlink(
                outside.path().join("outside-config.toml"),
                codex_repo.path().join(".codex/config.toml"),
            )
            .unwrap();
            write_file(
                &codex_home.path().join(".codex/config.toml"),
                "[mcp_servers.good_home]\nurl = \"https://PRIVATE\"\n",
            );
            let codex_inv = load_codex_from(codex_repo.path(), codex_home.path());
            let names: Vec<&str> = codex_inv
                .servers
                .as_ref()
                .unwrap()
                .iter()
                .map(|s| s.name.as_str())
                .collect();
            assert_eq!(names, vec!["good_home"]);
            assert!(!serde_json::to_string(&codex_inv).unwrap().contains("PRIVATE"));

            // Symlinked default ~/.codex escaping home must also be ignored.
            let escaping_home = tempfile::tempdir().unwrap();
            std::os::unix::fs::symlink(
                outside.path(),
                escaping_home.path().join(".codex"),
            )
            .unwrap();
            write_file(
                &outside.path().join("config.toml"),
                "[mcp_servers.escaped_codex_home]\ncommand = \"PRIVATE\"\n",
            );
            let escaped_inv = load_codex_from(codex_repo.path(), escaping_home.path());
            assert!(escaped_inv.servers.as_ref().unwrap().is_empty());
        }

        let inv = load_claude_from(repo_path, home_path);
        let skills: Vec<&str> = inv
            .skills
            .as_ref()
            .unwrap()
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(skills, vec!["bad-yaml"]);
        let servers: Vec<&str> = inv
            .servers
            .as_ref()
            .unwrap()
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(servers, vec!["ok"]);
        let json = serde_json::to_string(&inv).unwrap();
        assert!(!json.contains("PRIVATE"));

        // Malformed Codex TOML in repo does not abort home TOML discovery.
        write_file(
            &repo_path.join(".codex/config.toml"),
            "[mcp_servers.broken\ncommand = \"PRIVATE\"\n",
        );
        write_file(
            &home_path.join(".codex/config.toml"),
            "[mcp_servers.alive]\ncommand = \"PRIVATE\"\n",
        );
        let codex_inv = load_codex_from(repo_path, home_path);
        let codex_names: Vec<&str> = codex_inv
            .servers
            .as_ref()
            .unwrap()
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(codex_names, vec!["alive"]);
        assert!(!serde_json::to_string(&codex_inv).unwrap().contains("PRIVATE"));
    }

    #[test]
    fn caps_skill_entries_at_512_per_root() {
        let repo = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        for i in 0..520 {
            write_file(
                &repo
                    .path()
                    .join(format!(".claude/skills/skill-{i:03}/SKILL.md")),
                "---\n---\n",
            );
        }
        let inv = load_claude_from(repo.path(), home.path());
        assert_eq!(inv.skills.as_ref().unwrap().len(), MAX_ENTRIES_PER_ROOT);
    }

    #[tokio::test]
    async fn async_load_uses_provider_and_respects_codex_home() {
        let repo = tempfile::tempdir().unwrap();
        let custom_codex_home = tempfile::tempdir().unwrap();
        write_file(
            &custom_codex_home.path().join("config.toml"),
            "[mcp_servers.from_codex_home]\ncommand = \"PRIVATE\"\n",
        );
        let mut codex_cfg = provider_config(Some(AgentProvider::Codex), "", &[]);
        codex_cfg.env.insert(
            "CODEX_HOME".into(),
            custom_codex_home.path().to_string_lossy().into_owned(),
        );
        let codex_inv = load(&codex_cfg, &repo.path().to_string_lossy()).await;
        assert_eq!(codex_inv.provider, AgentProvider::Codex);
        assert_eq!(
            codex_inv
                .servers
                .as_ref()
                .unwrap()
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            vec!["from_codex_home"]
        );
        assert!(!serde_json::to_string(&codex_inv).unwrap().contains("PRIVATE"));

        let mut mock_cfg = AcpHarnessConfig::default();
        mock_cfg.use_mock_agent = true;
        let mock_inv = load(&mock_cfg, &repo.path().to_string_lossy()).await;
        assert!(mock_inv.skills.is_none());
        assert!(mock_inv.servers.is_none());
    }

    #[test]
    fn frontmatter_parser_handles_quotes_comments_crlf_and_nested_keys() {
        assert_eq!(
            extract_frontmatter_name("\u{feff}---\r\nmeta:\r\n  name: nested\r\nname: \"quoted\\\"name\" # c\r\n...\r\n"),
            Some("quoted\"name".into())
        );
        assert_eq!(
            extract_frontmatter_name("---\nname: 'it''s-valid'\n---\n"),
            Some("it's-valid".into())
        );
        assert_eq!(extract_frontmatter_name("---\nname: |\n  folded\n---\n"), None);
        assert_eq!(
            extract_frontmatter_name("---\nname: \"unclosed\n---\n"),
            None
        );
    }
}
