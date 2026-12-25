//! Static local dev-server detection for Node/JS repositories.
//! Never executes repository code or external commands; every path goes through `scoped_entry`.

use super::dependencies::DependencyState;
use super::install::{self, InstallPlan, InstallStore};
use super::revision::Revision;
use super::trust::TrustStore;
use crate::acp::files::scoped_entry;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_MANIFEST_BYTES: u64 = 512 * 1024;
const UNREADABLE: &str = "Não foi possível ler o arquivo do projeto em UTF-8.";
const MAX_WORKSPACE_PACKAGES: usize = 24;
/// In the order of Vite, which loads only the first one.
pub(crate) const VITE_CONFIG_FILES: &[&str] = &[
    "vite.config.js",
    "vite.config.mjs",
    "vite.config.ts",
    "vite.config.cjs",
    "vite.config.mts",
    "vite.config.cts",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum PackageManager {
    Pnpm,
    Npm,
    Yarn,
    Bun,
}

impl PackageManager {
    pub(crate) fn binary_name(self) -> &'static str {
        match self {
            Self::Pnpm => "pnpm",
            Self::Npm => "npm",
            Self::Yarn => "yarn",
            Self::Bun => "bun",
        }
    }

    pub(crate) fn run_args(self, script_name: &str) -> Vec<String> {
        vec!["run".to_owned(), script_name.to_owned()]
    }

    pub(crate) fn display_command(self, script_name: &str, cwd_relative: &str) -> String {
        let base = format!("{} run {}", self.binary_name(), script_name);
        if cwd_relative.is_empty() {
            base
        } else {
            format!("{base} (em {cwd_relative})")
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum FrameworkKind {
    Vite,
    Next,
    Astro,
    ReactRouter,
    Remix,
    Nuxt,
    SvelteKit,
    Angular,
    CreateReactApp,
    Rsbuild,
    Parcel,
    Webpack,
    NodeScript,
}

impl FrameworkKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Vite => "Vite",
            Self::Next => "Next.js",
            Self::Astro => "Astro",
            Self::ReactRouter => "React Router",
            Self::Remix => "Remix",
            Self::Nuxt => "Nuxt",
            Self::SvelteKit => "SvelteKit",
            Self::Angular => "Angular",
            Self::CreateReactApp => "Create React App",
            Self::Rsbuild => "Rsbuild",
            Self::Parcel => "Parcel",
            Self::Webpack => "Webpack",
            Self::NodeScript => "Servidor local",
        }
    }

    pub(crate) fn default_port(self) -> Option<u16> {
        match self {
            Self::Vite | Self::ReactRouter | Self::Remix | Self::SvelteKit => Some(5173),
            Self::Next | Self::Nuxt | Self::CreateReactApp | Self::Rsbuild => Some(3000),
            Self::Astro => Some(4321),
            Self::Angular => Some(4200),
            Self::Parcel => Some(1234),
            Self::Webpack => Some(8080),
            Self::NodeScript => None,
        }
    }

    fn priority_rank(self) -> u8 {
        match self {
            Self::Vite => 0,
            Self::Next => 1,
            Self::Astro => 2,
            Self::ReactRouter | Self::Remix => 3,
            Self::Nuxt | Self::SvelteKit | Self::Angular | Self::Rsbuild => 4,
            Self::CreateReactApp | Self::Webpack | Self::Parcel => 5,
            Self::NodeScript => 6,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DevServerTarget {
    pub id: String,
    pub name: String,
    pub framework: FrameworkKind,
    pub framework_label: &'static str,
    pub package_manager: PackageManager,
    pub script_name: String,
    pub script_command: String,
    /// `pre` and `post` scripts that also run with this one, as `name: command`, in order.
    pub lifecycle_commands: Vec<String>,
    pub display_command: String,
    pub cwd_relative: String,
    pub default_port: Option<u16>,
    pub revision: String,
    pub trusted: bool,
    pub dependencies_installed: bool,
    pub port_blocked: bool,
    pub install: InstallPlan,
    #[serde(skip)]
    pub trust_fingerprint: String,
    #[serde(skip)]
    pub working_dir: PathBuf,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DevServerPlan {
    pub repo_path: String,
    pub targets: Vec<DevServerTarget>,
    pub recommended_id: Option<String>,
    pub warnings: Vec<String>,
}

pub(crate) fn safe_file(root: &Path, relative: &str) -> Result<Option<PathBuf>, String> {
    let path = scoped_entry(root, relative)
        .map_err(|_| format!("Links ou caminhos especiais impedem inspecionar {relative}."))?;
    if !path.try_exists().unwrap_or(false) {
        return Ok(None);
    }
    if !path.is_file() {
        return Ok(None);
    }
    Ok(Some(path))
}

fn safe_dir_exists(root: &Path, relative: &str) -> bool {
    scoped_entry(root, relative)
        .ok()
        .is_some_and(|path| path.try_exists().unwrap_or(false) && path.is_dir())
}

pub(crate) fn read_limited(path: &Path) -> Result<String, String> {
    read_up_to(path, MAX_MANIFEST_BYTES)?
        .ok_or_else(|| "Arquivo acima de 512 KiB ignorado na detecção do servidor.".into())
}

/// `None` when the file has more than `limit` bytes.
pub(crate) fn read_up_to(path: &Path, limit: u64) -> Result<Option<String>, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut bytes))
        .map_err(|_| UNREADABLE.to_owned())?;
    if bytes.len() as u64 > limit {
        return Ok(None);
    }
    String::from_utf8(bytes).map(Some).map_err(|_| UNREADABLE.to_owned())
}

fn has_dependency(pkg: &Value, name: &str) -> bool {
    ["dependencies", "devDependencies", "peerDependencies"]
        .iter()
        .any(|group| pkg[group][name].is_string())
}

/// Manager of the repository right now, `None` when its manifest cannot be read.
pub(super) fn package_manager(root: &Path) -> Option<PackageManager> {
    let manifest = read_limited(&safe_file(root, "package.json").ok()??).ok()?;
    let manifest = serde_json::from_str(&manifest).ok()?;
    Some(detect_package_manager(root, &manifest, &mut Vec::new()))
}

fn detect_package_manager(root: &Path, root_pkg: &Value, warnings: &mut Vec<String>) -> PackageManager {
    if let Some(declared) = root_pkg
        .get("packageManager")
        .and_then(Value::as_str)
        .and_then(|value| value.split('@').next())
    {
        match declared {
            "pnpm" => return PackageManager::Pnpm,
            "npm" => return PackageManager::Npm,
            "yarn" => return PackageManager::Yarn,
            "bun" => return PackageManager::Bun,
            _ => {}
        }
    }

    let mut detected = Vec::new();
    let lockfiles: &[(&str, PackageManager)] = &[
        ("pnpm-lock.yaml", PackageManager::Pnpm),
        ("yarn.lock", PackageManager::Yarn),
        ("bun.lock", PackageManager::Bun),
        ("bun.lockb", PackageManager::Bun),
        ("package-lock.json", PackageManager::Npm),
        ("npm-shrinkwrap.json", PackageManager::Npm),
    ];
    for &(name, manager) in lockfiles {
        if safe_file(root, name).ok().flatten().is_some() && !detected.contains(&manager) {
            detected.push(manager);
        }
    }
    if detected.is_empty() && safe_file(root, "pnpm-workspace.yaml").ok().flatten().is_some() {
        detected.push(PackageManager::Pnpm);
    }

    match detected.as_slice() {
        [] => PackageManager::Npm,
        [single] => *single,
        many => {
            warnings.push(
                "Foram encontrados lockfiles de gerenciadores diferentes. Confira o gerenciador escolhido antes de iniciar."
                    .into(),
            );
            if safe_dir_exists(root, "node_modules/.pnpm") && many.contains(&PackageManager::Pnpm) {
                return PackageManager::Pnpm;
            }
            many[0]
        }
    }
}

fn is_env_assignment(token: &str) -> bool {
    let Some((key, _)) = token.split_once('=') else {
        return false;
    };
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn command_basename(token: &str) -> &str {
    let trimmed = token.trim_matches(['"', '\'']);
    let base = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed);
    base.strip_suffix(".cmd")
        .or_else(|| base.strip_suffix(".exe"))
        .unwrap_or(base)
}

fn is_non_dev_script_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "build"
            | "preview"
            | "test"
            | "lint"
            | "format"
            | "typecheck"
            | "check"
            | "storybook"
            | "tauri"
            | "tauri:dev"
            | "tauri:build"
            | "electron"
            | "electron:dev"
            | "prepare"
            | "postinstall"
            | "preinstall"
    ) {
        return true;
    }
    if let Some(rest) = lower.strip_prefix("dev:") {
        return matches!(
            rest,
            "storybook"
                | "tauri"
                | "electron"
                | "ios"
                | "android"
                | "mobile"
                | "test"
                | "lint"
                | "build"
                | "types"
                | "css"
                | "tailwind"
                | "watch"
                | "db"
                | "docker"
        );
    }
    false
}

fn script_priority(name: &str) -> Option<u8> {
    if is_non_dev_script_name(name) {
        return None;
    }
    match name {
        "dev" => Some(0),
        "dev:web" | "dev:app" | "dev:client" => Some(1),
        "start" => Some(2),
        "serve" => Some(3),
        "develop" => Some(4),
        "web" | "app" => Some(5),
        other if other.starts_with("dev:") => Some(6),
        _ => None,
    }
}

fn classify_segment(segment: &str, pkg: &Value, root_pkg: &Value) -> Option<Option<FrameworkKind>> {
    let tokens: Vec<&str> = segment.split_whitespace().collect();
    let mut idx = 0;
    while idx < tokens.len() {
        let tok = tokens[idx];
        if is_env_assignment(tok) {
            idx += 1;
            continue;
        }
        let base = command_basename(tok);
        if matches!(base, "cross-env" | "env" | "npx" | "pnpx" | "exec" | "bunx") {
            idx += 1;
            continue;
        }
        if base == "dotenv" {
            idx += 1;
            while idx < tokens.len() && tokens[idx] != "--" {
                idx += 1;
            }
            if idx < tokens.len() && tokens[idx] == "--" {
                idx += 1;
            }
            continue;
        }
        break;
    }
    if idx >= tokens.len() {
        return None;
    }
    let cmd = command_basename(tokens[idx]);
    let sub = tokens.get(idx + 1).copied().unwrap_or_default();

    // Explicitly exclude build/preview/test/desktop/storybook commands even if named `start` or `dev`.
    if matches!(
        cmd,
        "storybook"
            | "start-storybook"
            | "tauri"
            | "electron"
            | "vitest"
            | "jest"
            | "playwright"
            | "cypress"
            | "eslint"
            | "prettier"
            | "tsc"
            | "biome"
    ) {
        return Some(None);
    }

    let framework = match cmd {
        "vite" => {
            if matches!(sub, "build" | "preview" | "optimize") {
                return Some(None);
            }
            if has_dependency(pkg, "@sveltejs/kit") || has_dependency(root_pkg, "@sveltejs/kit") {
                FrameworkKind::SvelteKit
            } else if has_dependency(pkg, "@react-router/dev")
                || has_dependency(root_pkg, "@react-router/dev")
            {
                FrameworkKind::ReactRouter
            } else if has_dependency(pkg, "@remix-run/dev")
                || has_dependency(root_pkg, "@remix-run/dev")
            {
                FrameworkKind::Remix
            } else {
                FrameworkKind::Vite
            }
        }
        "next" => {
            if matches!(sub, "build" | "lint" | "info" | "telemetry") {
                return Some(None);
            }
            FrameworkKind::Next
        }
        "astro" => {
            if matches!(sub, "build" | "preview" | "check" | "sync") {
                return Some(None);
            }
            FrameworkKind::Astro
        }
        "react-router" => {
            if matches!(sub, "build" | "typegen" | "routes") {
                return Some(None);
            }
            FrameworkKind::ReactRouter
        }
        "remix" => {
            if matches!(sub, "build" | "vite:build" | "routes") {
                return Some(None);
            }
            FrameworkKind::Remix
        }
        "nuxt" | "nuxi" => {
            if matches!(sub, "build" | "generate" | "preview" | "prepare" | "typecheck") {
                return Some(None);
            }
            FrameworkKind::Nuxt
        }
        "svelte-kit" => {
            if matches!(sub, "sync" | "build") {
                return Some(None);
            }
            FrameworkKind::SvelteKit
        }
        "ng" => {
            if sub == "serve" || sub == "s" {
                FrameworkKind::Angular
            } else {
                return Some(None);
            }
        }
        "react-scripts" => {
            if sub == "start" {
                FrameworkKind::CreateReactApp
            } else {
                return Some(None);
            }
        }
        "rsbuild" => {
            if matches!(sub, "build" | "preview") {
                return Some(None);
            }
            FrameworkKind::Rsbuild
        }
        "parcel" => {
            if sub == "build" {
                return Some(None);
            }
            FrameworkKind::Parcel
        }
        "webpack-dev-server" => FrameworkKind::Webpack,
        "webpack" => {
            if sub == "serve" || sub == "s" {
                FrameworkKind::Webpack
            } else {
                return Some(None);
            }
        }
        _ => return None,
    };

    Some(Some(framework))
}

fn split_shell_segments(script: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let bytes = script.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b';' {
            parts.push(&script[start..i]);
            i += 1;
            start = i;
        } else if i + 1 < bytes.len()
            && ((bytes[i] == b'&' && bytes[i + 1] == b'&')
                || (bytes[i] == b'|' && bytes[i + 1] == b'|'))
        {
            parts.push(&script[start..i]);
            i += 2;
            start = i;
        } else {
            i += 1;
        }
    }
    if start <= script.len() {
        parts.push(&script[start..]);
    }
    parts
}

fn classify_script(
    script_name: &str,
    script_body: &str,
    pkg: &Value,
    root_pkg: &Value,
) -> Option<FrameworkKind> {
    let trimmed = script_body.trim();
    if trimmed.is_empty() {
        return None;
    }
    // Split chained shell commands so `npm run pre && vite` still detects Vite.
    let mut blocked = false;
    let mut best: Option<FrameworkKind> = None;
    for segment in split_shell_segments(trimmed) {
        if let Some(result) = classify_segment(segment, pkg, root_pkg) {
            match result {
                Some(kind) => {
                    if best.is_none_or(|prev| kind.priority_rank() < prev.priority_rank()) {
                        best = Some(kind);
                    }
                }
                None => blocked = true,
            }
        }
    }
    if let Some(kind) = best {
        // For Next.js, skip `next start` (production server) when a `dev` script exists.
        if kind == FrameworkKind::Next
            && script_name == "start"
            && trimmed.split_whitespace().any(|w| w == "start")
            && pkg["scripts"]["dev"].is_string()
        {
            return None;
        }
        return Some(kind);
    }
    if blocked {
        return None;
    }
    // Generic fallback for standard dev script names (`dev`, `start`, `serve`, `develop`).
    if matches!(script_name, "dev" | "start" | "serve" | "develop") {
        // Avoid classifying pure test/build/storybook wrappers as dev servers.
        let lower = trimmed.to_ascii_lowercase();
        if lower.contains("storybook") || lower.contains("tauri dev") || lower.contains("tauri ") {
            return None;
        }
        return Some(FrameworkKind::NodeScript);
    }
    None
}

fn detect_script_port_hint(script_body: &str) -> Option<u16> {
    let tokens: Vec<&str> = script_body.split_whitespace().collect();
    for (idx, token) in tokens.iter().enumerate() {
        if let Some(val) = token
            .strip_prefix("--port=")
            .or_else(|| token.strip_prefix("-p="))
            .or_else(|| token.strip_prefix("PORT="))
        {
            if let Ok(port) = val.parse::<u16>() {
                return Some(port);
            }
        }
        if matches!(*token, "--port" | "-p") {
            if let Some(next) = tokens.get(idx + 1) {
                if let Ok(port) = next.parse::<u16>() {
                    return Some(port);
                }
            }
        }
    }
    None
}

fn detect_vite_config_port(root: &Path, cwd_relative: &str) -> Option<u16> {
    static PORT_RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?s)\bserver\s*:\s*\{[^}]*\bport\s*:\s*(\d{2,5})\b").unwrap()
    });
    for &name in VITE_CONFIG_FILES {
        let rel = if cwd_relative.is_empty() {
            name.to_owned()
        } else {
            format!("{cwd_relative}/{name}")
        };
        let Some(path) = safe_file(root, &rel).ok().flatten() else {
            continue;
        };
        let Ok(content) = read_limited(&path) else {
            continue;
        };
        if let Some(caps) = PORT_RE.captures(&content) {
            if let Ok(port) = caps[1].parse::<u16>() {
                return Some(port);
            }
        }
    }
    None
}

fn collect_workspace_patterns(root: &Path, root_pkg: &Value) -> Vec<String> {
    let mut patterns = Vec::new();
    if let Some(ws) = root_pkg.get("workspaces") {
        let arr = ws
            .as_array()
            .or_else(|| ws.get("packages").and_then(Value::as_array));
        if let Some(items) = arr {
            for item in items {
                if let Some(s) = item.as_str() {
                    patterns.push(s.to_owned());
                }
            }
        }
    }
    if let Some(path) = safe_file(root, "pnpm-workspace.yaml").ok().flatten() {
        if let Ok(text) = read_limited(&path) {
            let mut in_packages = false;
            for line in text.lines() {
                let trimmed = line.trim();
                if trimmed.starts_with('#') || trimmed.is_empty() {
                    continue;
                }
                if trimmed == "packages:" {
                    in_packages = true;
                    continue;
                }
                if !line.starts_with([' ', '\t']) && !trimmed.starts_with('-') {
                    in_packages = false;
                    continue;
                }
                if in_packages {
                    if let Some(entry) = trimmed.strip_prefix('-') {
                        let pat = entry.trim().trim_matches(['"', '\'']);
                        if !pat.is_empty() {
                            patterns.push(pat.to_owned());
                        }
                    }
                }
            }
        }
    }
    patterns
}

fn resolve_workspace_dirs(root: &Path, patterns: &[String]) -> Vec<String> {
    let mut dirs = BTreeSet::new();
    for raw in patterns {
        let pat = raw.trim().trim_start_matches("./").trim_end_matches('/');
        if pat.is_empty() || pat.starts_with('!') || pat.contains("..") || pat.contains('\\') {
            continue;
        }
        if let Some(parent) = pat.strip_suffix("/*") {
            if parent.contains('*') {
                continue;
            }
            let Ok(parent_path) = scoped_entry(root, parent) else {
                continue;
            };
            let Ok(entries) = fs::read_dir(parent_path) else {
                continue;
            };
            let mut names: Vec<String> = entries
                .filter_map(Result::ok)
                .filter(|entry| entry.file_type().is_ok_and(|ft| ft.is_dir()))
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter(|name| !name.starts_with('.') && name != "node_modules")
                .collect();
            names.sort();
            for name in names {
                if dirs.len() >= MAX_WORKSPACE_PACKAGES {
                    break;
                }
                let rel = if parent.is_empty() {
                    name
                } else {
                    format!("{parent}/{name}")
                };
                if safe_file(root, &format!("{rel}/package.json"))
                    .ok()
                    .flatten()
                    .is_some()
                {
                    dirs.insert(rel);
                }
            }
        } else if !pat.contains('*') {
            if dirs.len() >= MAX_WORKSPACE_PACKAGES {
                break;
            }
            if safe_file(root, &format!("{pat}/package.json"))
                .ok()
                .flatten()
                .is_some()
            {
                dirs.insert(pat.to_owned());
            }
        }
    }
    dirs.into_iter().collect()
}

pub(super) fn sha256_b64(parts: &[&[u8]]) -> String {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update((part.len() as u64).to_le_bytes());
        hash.update(part);
    }
    URL_SAFE_NO_PAD.encode(hash.finalize())
}

struct InspectContext<'a> {
    root: &'a Path,
    root_pkg: &'a Value,
    manager: PackageManager,
    trust: Option<&'a TrustStore>,
    installs: Option<&'a InstallStore>,
    /// The same for every target, and only read when there is one.
    revision: OnceCell<Revision>,
}

fn extract_targets_for_manifest(
    ctx: &InspectContext<'_>,
    cwd_relative: &str,
    raw_manifest: &str,
    pkg: &Value,
) -> Vec<DevServerTarget> {
    let Some(scripts) = pkg.get("scripts").and_then(Value::as_object) else {
        return Vec::new();
    };
    let Ok(working_dir) = (if cwd_relative.is_empty() {
        Ok(ctx.root.to_path_buf())
    } else {
        scoped_entry(ctx.root, cwd_relative)
    }) else {
        return Vec::new();
    };
    let vite_config_port = detect_vite_config_port(ctx.root, cwd_relative);

    let mut candidates: Vec<(u8, u8, String, String, FrameworkKind)> = Vec::new();
    for (script_name, value) in scripts {
        let Some(priority) = script_priority(script_name) else {
            continue;
        };
        let Some(script_body) = value.as_str() else {
            continue;
        };
        let Some(framework) = classify_script(script_name, script_body, pkg, ctx.root_pkg) else {
            continue;
        };
        candidates.push((
            priority,
            framework.priority_rank(),
            script_name.clone(),
            script_body.trim().to_owned(),
            framework,
        ));
    }
    candidates.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    if candidates.is_empty() {
        return Vec::new();
    }
    let revision = ctx
        .revision
        .get_or_init(|| Revision::read(ctx.root, ctx.manager));
    let install = install::plan_revision(ctx.root, cwd_relative, ctx.manager, revision, ctx.installs);

    let root_bytes = ctx.root.as_os_str().as_encoded_bytes();
    candidates
        .into_iter()
        .map(|(_, _, script_name, script_command, framework)| {
            let id = if cwd_relative.is_empty() {
                format!("root:{script_name}")
            } else {
                format!("{cwd_relative}:{script_name}")
            };
            let name = if cwd_relative.is_empty() {
                script_name.clone()
            } else {
                format!("{cwd_relative} · {script_name}")
            };
            let script_port = detect_script_port_hint(&script_command);
            let default_port = script_port
                .or_else(|| {
                    matches!(
                        framework,
                        FrameworkKind::Vite
                            | FrameworkKind::ReactRouter
                            | FrameworkKind::Remix
                            | FrameworkKind::SvelteKit
                    )
                    .then_some(vite_config_port)
                    .flatten()
                })
                .or_else(|| framework.default_port());
            let port_blocked = default_port == Some(1420);
            // npm, Yarn 1, Bun and some pnpm versions run these without naming them.
            let hooks: Vec<(String, &str)> = ["pre", "post"]
                .into_iter()
                .map(|prefix| format!("{prefix}{script_name}"))
                .filter_map(|name| {
                    let command = scripts.get(&name)?.as_str()?.trim();
                    (!command.is_empty()).then_some((name, command))
                })
                .collect();
            let mut approved = vec![
                root_bytes,
                cwd_relative.as_bytes(),
                ctx.manager.binary_name().as_bytes(),
                script_name.as_bytes(),
                script_command.as_bytes(),
            ];
            // Only added when present, so approvals of projects without hooks stay valid.
            for (name, command) in &hooks {
                approved.extend([name.as_bytes(), command.as_bytes()]);
            }
            let trust_fingerprint = sha256_b64(&approved);
            let revision = sha256_b64(&[
                root_bytes,
                id.as_bytes(),
                trust_fingerprint.as_bytes(),
                raw_manifest.as_bytes(),
            ]);
            let trusted = ctx
                .trust
                .is_some_and(|store| store.is_trusted(ctx.root, &id, &trust_fingerprint));
            let display_command = ctx.manager.display_command(&script_name, cwd_relative);
            let sanitized_script = super::runner::redact_secrets(&script_command);
            let lifecycle_commands = hooks
                .iter()
                .map(|(name, command)| {
                    format!("{name}: {}", super::runner::redact_secrets(command))
                })
                .collect();
            DevServerTarget {
                id,
                name,
                framework,
                framework_label: framework.label(),
                package_manager: ctx.manager,
                script_name,
                script_command: sanitized_script,
                lifecycle_commands,
                display_command,
                cwd_relative: cwd_relative.to_owned(),
                default_port,
                revision,
                trusted,
                dependencies_installed: install.state != DependencyState::Missing,
                port_blocked,
                install: install.clone(),
                trust_fingerprint,
                working_dir: working_dir.clone(),
            }
        })
        .collect()
}

#[cfg(test)]
pub(crate) fn inspect_with_store(
    root: &Path,
    trust: Option<&TrustStore>,
) -> Result<Option<DevServerPlan>, String> {
    inspect_with_stores(root, trust, None)
}

pub(super) fn inspect_with_stores(
    root: &Path,
    trust: Option<&TrustStore>,
    installs: Option<&InstallStore>,
) -> Result<Option<DevServerPlan>, String> {
    let root = root
        .canonicalize()
        .map_err(|_| "Não foi possível acessar a pasta do repositório.".to_owned())?;
    let Some(manifest_path) = safe_file(&root, "package.json")? else {
        return Ok(None);
    };
    let raw_manifest = read_limited(&manifest_path)?;
    let root_pkg: Value = serde_json::from_str(&raw_manifest)
        .map_err(|_| "Não foi possível analisar o package.json do repositório.".to_owned())?;
    let mut warnings = Vec::new();
    let manager = detect_package_manager(&root, &root_pkg, &mut warnings);

    let ctx = InspectContext {
        root: &root,
        root_pkg: &root_pkg,
        manager,
        trust,
        installs,
        revision: OnceCell::new(),
    };

    let mut targets = extract_targets_for_manifest(&ctx, "", &raw_manifest, &root_pkg);

    let workspace_patterns = collect_workspace_patterns(&root, &root_pkg);
    if !workspace_patterns.is_empty() {
        let mut ws_targets = Vec::new();
        for dir in resolve_workspace_dirs(&root, &workspace_patterns) {
            let rel_manifest = format!("{dir}/package.json");
            let Some(path) = safe_file(&root, &rel_manifest).ok().flatten() else {
                continue;
            };
            let Ok(raw) = read_limited(&path) else {
                continue;
            };
            let Ok(pkg) = serde_json::from_str::<Value>(&raw) else {
                continue;
            };
            let mut found = extract_targets_for_manifest(&ctx, &dir, &raw, &pkg);
            // Keep at most the top dev script per workspace package to avoid clutter.
            found.truncate(1);
            ws_targets.extend(found);
        }
        ws_targets.sort_by(|a, b| {
            a.framework
                .priority_rank()
                .cmp(&b.framework.priority_rank())
                .then(a.cwd_relative.cmp(&b.cwd_relative))
        });
        targets.extend(ws_targets);
    }

    if targets.is_empty() {
        return Ok(None);
    }

    // Prefer root target if available (especially non-generic), otherwise highest-ranked workspace target.
    let recommended_id = targets
        .iter()
        .find(|t| t.cwd_relative.is_empty() && t.framework != FrameworkKind::NodeScript)
        .or_else(|| targets.iter().find(|t| t.cwd_relative.is_empty()))
        .or_else(|| targets.first())
        .map(|t| t.id.clone());

    Ok(Some(DevServerPlan {
        repo_path: root.to_string_lossy().into_owned(),
        targets,
        recommended_id,
        warnings,
    }))
}
