//! Static, safe repository Design Token scanner (CSS custom properties, Tailwind v4 `@theme`,
//! shadcn `components.json`, MUI theme files, and DTCG/JSON token files).
//!
//! Never executes repository code, ignores symlinks/hidden/dependency folders, and caps reads.

use crate::acp::files::scoped_entry;
use crate::design_systems::registry::detect_shadcn_components_json;
use crate::design_systems::{DesignSystemProfile, TokenMappingEntry};
use crate::error::AppResult;
use crate::figma::tokens::{normalize_css_var, DesignToken, ObservedLayerToken};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const MAX_SCANNED_FILES: usize = 64;
const MAX_FILE_BYTES: u64 = 512 * 1024;
const MAX_REPO_TOKENS: usize = 300;
const IGNORED_DIRS: &[&str] = &[
    ".git",
    ".figmify",
    ".next",
    ".nuxt",
    ".svelte-kit",
    ".turbo",
    ".vite",
    ".worktrees",
    "node_modules",
    "dist",
    "build",
    "coverage",
    "target",
    "storybook-static",
    "playwright-report",
    "test-results",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoTokenEntry {
    pub name: String,
    pub value: String,
    pub token_type: String,
    pub file_path: String,
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoTokensScan {
    pub repo_path: String,
    pub detected_format: String,
    pub detected_mode_strategy: String,
    pub target_files: Vec<String>,
    pub css_prefix: Option<String>,
    pub repo_tokens: Vec<RepoTokenEntry>,
    pub suggested_mappings: Vec<TokenMappingEntry>,
    pub warnings: Vec<String>,
}

pub fn scan_repository_tokens(
    repo_dir: &Path,
    active_ds: &DesignSystemProfile,
    figma_tokens: &[DesignToken],
    observed_tokens: &[ObservedLayerToken],
) -> AppResult<RepoTokensScan> {
    let mut warnings = Vec::new();
    let mut target_files: Vec<String> = Vec::new();
    let mut seen_targets: HashSet<String> = HashSet::new();
    let mut repo_tokens: Vec<RepoTokenEntry> = Vec::new();
    let mut has_tailwind_theme = false;
    let mut has_dark_class = false;
    let mut has_data_theme = false;
    let mut has_media_dark = false;
    let mut has_mui_theme = false;
    let mut mui_modes = MuiModes::default();
    let mut has_dtcg_json = false;

    let shadcn = detect_shadcn_components_json(repo_dir);
    if let Some(ref cfg) = shadcn {
        if let Some(ref css_path) = cfg.tailwind_css {
            if let Ok(resolved) = scoped_entry(repo_dir, css_path) {
                if resolved.is_file() && seen_targets.insert(css_path.clone()) {
                    target_files.push(css_path.clone());
                }
            }
        }
    }

    // Prioritize configured target files and common style/theme locations before walking.
    let mut candidates: Vec<(String, PathBuf)> = Vec::new();
    let mut seen_paths: HashSet<String> = HashSet::new();
    let mut push_candidate = |rel: &str| {
        let clean = rel.trim().replace('\\', "/");
        if clean.is_empty() || !seen_paths.insert(clean.clone()) {
            return;
        }
        if let Ok(full) = scoped_entry(repo_dir, &clean) {
            if full.is_file() {
                candidates.push((clean, full));
            }
        }
    };

    for rel in &active_ds.token_config.target_files {
        push_candidate(rel);
    }
    if let Some(ref cfg) = shadcn {
        if let Some(ref css) = cfg.tailwind_css {
            push_candidate(css);
        }
    }
    for common in [
        "src/index.css",
        "src/globals.css",
        "src/app/globals.css",
        "app/globals.css",
        "src/styles/globals.css",
        "src/styles/tokens.css",
        "src/styles/theme.css",
        "src/styles/theme.tokens.css",
        "src/theme.ts",
        "src/theme.tsx",
        "src/theme/index.ts",
        "tokens/design-tokens.dtcg.json",
        "tokens/tokens.json",
    ] {
        push_candidate(common);
    }

    collect_repo_token_files(repo_dir, repo_dir, 0, &mut candidates, &mut seen_paths);

    for (rel, full) in candidates.into_iter().take(MAX_SCANNED_FILES) {
        let Ok(meta) = fs::symlink_metadata(&full) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            continue;
        }
        if meta.len() > MAX_FILE_BYTES {
            warnings.push(format!("Arquivo ignorado por exceder 512 KiB: {rel}"));
            continue;
        }
        let Ok(content) = fs::read_to_string(&full) else {
            continue;
        };

        let lower = rel.to_lowercase();
        if lower.ends_with(".css") || lower.ends_with(".scss") {
            let parsed = parse_css_tokens(&content, &rel);
            if parsed.has_tailwind_theme {
                has_tailwind_theme = true;
            }
            if parsed.has_dark_class {
                has_dark_class = true;
            }
            if parsed.has_data_theme {
                has_data_theme = true;
            }
            if parsed.has_media_dark {
                has_media_dark = true;
            }
            if !parsed.tokens.is_empty() && seen_targets.insert(rel.clone()) {
                target_files.push(rel.clone());
            }
            for tok in parsed.tokens {
                if repo_tokens.len() < MAX_REPO_TOKENS {
                    repo_tokens.push(tok);
                }
            }
        } else if lower.ends_with(".json") {
            let found = parse_dtcg_json_tokens(&content, &rel);
            if !found.is_empty() {
                has_dtcg_json = true;
                if seen_targets.insert(rel.clone()) {
                    target_files.push(rel.clone());
                }
                for tok in found {
                    if repo_tokens.len() < MAX_REPO_TOKENS {
                        repo_tokens.push(tok);
                    }
                }
            }
        } else if lower.ends_with(".ts") || lower.ends_with(".tsx") || lower.ends_with(".js") {
            if content.contains("createTheme") || content.contains("palette:") {
                has_mui_theme = true;
                mui_modes.read(&content);
                let found = parse_theme_object_tokens(&content, &rel);
                if (!found.is_empty() || content.contains("createTheme"))
                    && seen_targets.insert(rel.clone())
                {
                    target_files.push(rel.clone());
                }
                for tok in found {
                    if repo_tokens.len() < MAX_REPO_TOKENS {
                        repo_tokens.push(tok);
                    }
                }
            }
        }
    }

    let detected_format = if active_ds.spec == "material-design" || has_mui_theme {
        "mui-theme".to_string()
    } else if shadcn.is_some() && !has_tailwind_theme {
        "shadcn-css-vars".to_string()
    } else if has_tailwind_theme || active_ds.styling == "tailwind" {
        "tailwind-v4".to_string()
    } else if has_dtcg_json && repo_tokens.iter().all(|t| !t.name.starts_with("--")) {
        "dtcg-json".to_string()
    } else {
        "css-vars".to_string()
    };

    let detected_mode_strategy = if mui_modes.has_two() && active_ds.spec == "material-design" {
        "mui-color-schemes".to_string()
    } else if has_dark_class {
        "class-dark".to_string()
    } else if has_data_theme {
        "data-theme".to_string()
    } else if has_media_dark {
        "media".to_string()
    } else {
        active_ds.token_config.mode_strategy.clone()
    };

    let css_prefix = detect_common_css_prefix(&repo_tokens);
    let suggested_mappings = build_deterministic_suggestions(
        figma_tokens,
        observed_tokens,
        &repo_tokens,
        &detected_format,
    );

    Ok(RepoTokensScan {
        repo_path: repo_dir.to_string_lossy().into_owned(),
        detected_format,
        detected_mode_strategy,
        target_files,
        css_prefix,
        repo_tokens,
        suggested_mappings,
        warnings,
    })
}

/// What the MUI theme files say about light and dark.
#[derive(Default)]
struct MuiModes {
    light: bool,
    dark: bool,
    switches: bool,
}

impl MuiModes {
    fn read(&mut self, content: &str) {
        static LINE_COMMENT: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"(?m)(^|\s)//.*$").expect("valid pattern"));
        // `mode` as a key, shorthand or variable, with its value when it is a literal.
        // Not `theme.palette.mode`, which only reads it.
        static MODE: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r#"(?:^|[^.\w$-])mode\b["']?(?:\s*:\s*["'`](light|dark)["'`])?"#)
                .expect("valid pattern")
        });
        let code = strip_css_comments(content);
        let code = LINE_COMMENT.replace_all(&code, "$1");
        self.switches |= code.contains("colorSchemes");
        let mut found_modes = 0;
        for found in MODE.captures_iter(&code) {
            match found.get(1).map(|mode| mode.as_str()) {
                Some("light") => self.light = true,
                Some(_) => self.dark = true,
                None => self.switches = true,
            }
            found_modes += 1;
        }
        // A theme without a mode is light.
        self.light |= code.matches("createTheme(").count() > found_modes;
    }

    fn has_two(&self) -> bool {
        self.switches || (self.light && self.dark)
    }
}

fn collect_repo_token_files(
    root: &Path,
    dir: &Path,
    depth: usize,
    out: &mut Vec<(String, PathBuf)>,
    seen: &mut HashSet<String>,
) {
    if depth > 4 || out.len() >= MAX_SCANNED_FILES {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|x| x.path())).collect();
    children.sort();
    for path in children {
        if out.len() >= MAX_SCANNED_FILES {
            break;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if meta.is_dir() {
            if name.starts_with('.') || IGNORED_DIRS.contains(&name) {
                continue;
            }
            collect_repo_token_files(root, &path, depth + 1, out, seen);
            continue;
        }
        let lower = name.to_lowercase();
        let interesting = lower.ends_with(".css")
            || lower.ends_with(".scss")
            || (lower.ends_with(".json") && (lower.contains("token") || lower.contains("theme")))
            || ((lower.ends_with(".ts") || lower.ends_with(".tsx") || lower.ends_with(".js"))
                && (lower.contains("theme") || lower.contains("token")));
        if !interesting {
            continue;
        }
        let Ok(rel_path) = path.strip_prefix(root) else {
            continue;
        };
        let rel = rel_path.to_string_lossy().replace('\\', "/");
        if seen.insert(rel.clone()) {
            out.push((rel, path));
        }
    }
}

struct ParsedCssFile {
    tokens: Vec<RepoTokenEntry>,
    has_tailwind_theme: bool,
    has_dark_class: bool,
    has_data_theme: bool,
    has_media_dark: bool,
}

fn strip_css_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '/' && chars.peek() == Some(&'*') {
            chars.next();
            while let Some(c) = chars.next() {
                if c == '*' && chars.peek() == Some(&'/') {
                    chars.next();
                    break;
                }
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn parse_css_tokens(content: &str, file_path: &str) -> ParsedCssFile {
    let clean = strip_css_comments(content);
    let mut tokens = Vec::new();
    let mut has_tailwind_theme = false;
    let mut has_dark_class = false;
    let mut has_data_theme = false;
    let mut has_media_dark = false;

    let mut stack: Vec<String> = Vec::new();
    let mut header = String::new();
    let mut decl = String::new();

    for ch in clean.chars() {
        match ch {
            '{' => {
                let selector = header.trim().to_string();
                let lower = selector.to_lowercase();
                if lower.starts_with("@theme") {
                    has_tailwind_theme = true;
                }
                if lower.contains(".dark") {
                    has_dark_class = true;
                }
                if lower.contains("data-theme") {
                    has_data_theme = true;
                }
                if lower.contains("prefers-color-scheme") && lower.contains("dark") {
                    has_media_dark = true;
                }
                stack.push(selector);
                header.clear();
                decl.clear();
            }
            '}' => {
                if !decl.trim().is_empty() {
                    record_css_decl(&decl, &stack, file_path, &mut tokens);
                    decl.clear();
                }
                stack.pop();
                header.clear();
            }
            ';' => {
                if !stack.is_empty() {
                    record_css_decl(&decl, &stack, file_path, &mut tokens);
                }
                decl.clear();
                header.clear();
            }
            _ => {
                if !stack.is_empty() {
                    decl.push(ch);
                }
                header.push(ch);
            }
        }
    }

    ParsedCssFile {
        tokens,
        has_tailwind_theme,
        has_dark_class,
        has_data_theme,
        has_media_dark,
    }
}

fn record_css_decl(
    decl: &str,
    stack: &[String],
    file_path: &str,
    out: &mut Vec<RepoTokenEntry>,
) {
    let Some((raw_key, raw_val)) = decl.split_once(':') else {
        return;
    };
    let key = raw_key.trim();
    if !key.starts_with("--") || key.len() < 3 {
        return;
    }
    let val = raw_val.trim();
    if val.is_empty() {
        return;
    }

    let context = stack.join(" ").to_lowercase();
    let is_token_scope = context.contains(":root")
        || context.contains("@theme")
        || context.contains(".dark")
        || context.contains("data-theme")
        || context.contains("prefers-color-scheme");
    if !is_token_scope {
        return;
    }

    let mode = if context.contains("dark") {
        "Dark".to_string()
    } else if context.contains("high-contrast") {
        "High Contrast".to_string()
    } else {
        "Light".to_string()
    };

    let token_type = infer_css_token_type(key, val);
    out.push(RepoTokenEntry {
        name: key.to_string(),
        value: val.to_string(),
        token_type,
        file_path: file_path.to_string(),
        mode,
    });
}

fn infer_css_token_type(name: &str, value: &str) -> String {
    let v = value.trim().to_lowercase();
    let n = name.to_lowercase();
    if v.starts_with('#')
        || v.starts_with("rgb")
        || v.starts_with("hsl")
        || v.starts_with("oklch")
        || v.starts_with("color-mix")
        || n.contains("color")
        || n.contains("background")
        || n.contains("foreground")
        || n.contains("primary")
        || n.contains("border")
        || n.contains("accent")
        || n.contains("muted")
        || n.contains("surface")
    {
        "color".into()
    } else if v.ends_with("px")
        || v.ends_with("rem")
        || v.ends_with("em")
        || n.contains("radius")
        || n.contains("spacing")
        || n.contains("size")
    {
        "dimension".into()
    } else if n.contains("font") {
        "typography".into()
    } else {
        "string".into()
    }
}

fn parse_dtcg_json_tokens(content: &str, file_path: &str) -> Vec<RepoTokenEntry> {
    let Ok(val) = serde_json::from_str::<serde_json::Value>(content) else {
        return Vec::new();
    };
    let mut out = Vec::new();

    fn walk(
        obj: &serde_json::Map<String, serde_json::Value>,
        prefix: &mut Vec<String>,
        file_path: &str,
        out: &mut Vec<RepoTokenEntry>,
    ) {
        if let Some(raw_value) = obj.get("$value").or_else(|| obj.get("value")) {
            let value_str = raw_value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| raw_value.to_string());
            let token_type = obj
                .get("$type")
                .or_else(|| obj.get("type"))
                .and_then(|v| v.as_str())
                .unwrap_or("string")
                .to_string();
            let name = prefix.join("/");
            if !name.is_empty() {
                out.push(RepoTokenEntry {
                    name,
                    value: value_str,
                    token_type,
                    file_path: file_path.to_string(),
                    mode: "Light".into(),
                });
            }
            return;
        }
        for (k, v) in obj {
            if k.starts_with('$') {
                continue;
            }
            if let Some(child) = v.as_object() {
                prefix.push(k.clone());
                walk(child, prefix, file_path, out);
                prefix.pop();
            }
        }
    }

    if let Some(map) = val.as_object() {
        let mut prefix = Vec::new();
        walk(map, &mut prefix, file_path, &mut out);
    }
    out
}

fn parse_theme_object_tokens(content: &str, file_path: &str) -> Vec<RepoTokenEntry> {
    let mut out = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        let Some((lhs, rhs)) = trimmed.split_once(':') else {
            continue;
        };
        let key = lhs.trim().trim_matches(['"', '\'']);
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
            continue;
        }
        let val_part = rhs.trim().trim_end_matches(',').trim();
        let unquoted = val_part.trim_matches(['"', '\'']);
        if unquoted.starts_with('#') && (unquoted.len() == 4 || unquoted.len() == 7 || unquoted.len() == 9) {
            out.push(RepoTokenEntry {
                name: format!("theme.palette.{key}"),
                value: unquoted.to_string(),
                token_type: "color".into(),
                file_path: file_path.to_string(),
                mode: "Light".into(),
            });
        }
    }
    out
}

fn detect_common_css_prefix(tokens: &[RepoTokenEntry]) -> Option<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for tok in tokens {
        for prefix in ["--color-", "--md-sys-", "--ds-", "--brand-", "--cupertino-"] {
            if tok.name.starts_with(prefix) {
                *counts.entry(prefix).or_default() += 1;
            }
        }
    }
    counts
        .into_iter()
        .max_by_key(|(_, c)| *c)
        .filter(|(_, c)| *c >= 2)
        .map(|(p, _)| p.to_string())
}

fn canonical_segments(name: &str) -> Vec<String> {
    name.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty() && !matches!(*s, "color" | "colors" | "md" | "sys" | "var"))
        .map(str::to_owned)
        .collect()
}

fn build_deterministic_suggestions(
    figma_tokens: &[DesignToken],
    observed_tokens: &[ObservedLayerToken],
    repo_tokens: &[RepoTokenEntry],
    format: &str,
) -> Vec<TokenMappingEntry> {
    if repo_tokens.is_empty() {
        return Vec::new();
    }

    let mut suggestions = Vec::new();
    let mut used_figma = HashSet::new();

    for fig in figma_tokens
        .iter()
        .filter(|t| matches!(t.source_kind.as_str(), "figma_variable" | "figma_style"))
    {
        if !used_figma.insert(fig.name.to_lowercase()) {
            continue;
        }
        let fig_segs = canonical_segments(&fig.name);
        let fig_hex = fig.value.trim().to_lowercase();

        let matched = repo_tokens
            .iter()
            .find(|r| {
                r.name.eq_ignore_ascii_case(&fig.css_var)
                    || normalize_css_var(&r.name) == fig.css_var
            })
            .or_else(|| {
                repo_tokens.iter().find(|r| {
                    !fig_segs.is_empty() && canonical_segments(&r.name) == fig_segs
                })
            })
            .or_else(|| {
                fig_hex.starts_with('#').then(|| {
                    repo_tokens
                        .iter()
                        .find(|r| r.token_type == "color" && r.value.trim().eq_ignore_ascii_case(&fig_hex))
                })?
            });

        if let Some(repo_tok) = matched {
            let usage_hint = derive_usage_hint(&repo_tok.name, &fig.token_type, format);
            let mut mode_values = fig.mode_values.clone();
            if mode_values.is_empty() {
                mode_values.insert("Light".into(), fig.value.clone());
            }
            suggestions.push(TokenMappingEntry {
                id: format!("auto-{}", normalize_css_var(&fig.name).trim_start_matches("--")),
                figma_token_name: fig.name.clone(),
                figma_collection: Some(fig.collection.clone()),
                token_type: fig.token_type.clone(),
                code_token: repo_tok.name.clone(),
                usage_hint,
                mode_values,
                source: "auto_discovered".into(),
                notes: Some(format!("Encontrado em {}", repo_tok.file_path)),
            });
        }
    }

    // Fallback: if no formal Figma variables/styles matched, try exact hex matches from observed layers.
    if suggestions.is_empty() {
        for obs in observed_tokens.iter().filter(|o| o.kind == "color") {
            if let Some(repo_tok) = repo_tokens
                .iter()
                .find(|r| r.token_type == "color" && r.value.trim().eq_ignore_ascii_case(&obs.value))
            {
                let name = obs.suggested_css_var.trim_start_matches("--").replace('-', "/");
                if !used_figma.insert(name.to_lowercase()) {
                    continue;
                }
                suggestions.push(TokenMappingEntry {
                    id: format!("obs-{}", obs.suggested_css_var.trim_start_matches("--")),
                    figma_token_name: name,
                    figma_collection: Some("Camadas observadas".into()),
                    token_type: "color".into(),
                    code_token: repo_tok.name.clone(),
                    usage_hint: derive_usage_hint(&repo_tok.name, "color", format),
                    mode_values: BTreeMap::from([("Light".into(), obs.value.clone())]),
                    source: "inferred_layer".into(),
                    notes: Some(format!(
                        "Cor exata {} observada em {} camada(s) e encontrada em {}",
                        obs.value, obs.count, repo_tok.file_path
                    )),
                });
            }
        }
    }

    suggestions
}

fn derive_usage_hint(code_token: &str, token_type: &str, format: &str) -> Option<String> {
    if format == "mui-theme" {
        return Some(code_token.to_string());
    }
    if (format == "tailwind-v4" || format == "shadcn-css-vars")
        && token_type == "color"
        && code_token.starts_with("--")
    {
        let stem = code_token
            .trim_start_matches("--color-")
            .trim_start_matches("--");
        if stem.contains("text") || stem.contains("foreground") {
            return Some(format!("text-{stem}"));
        }
        if stem.contains("border") {
            return Some(format!("border-{stem}"));
        }
        return Some(format!("bg-{stem}"));
    }
    code_token
        .starts_with("--")
        .then(|| format!("var({code_token})"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design_systems::DesignSystemStore;

    #[test]
    fn scans_shadcn_css_vars_and_tailwind_theme_and_matches_figma_tokens() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("src")).unwrap();
        fs::write(
            dir.path().join("components.json"),
            r#"{"tailwind":{"css":"src/index.css","cssVariables":true},"aliases":{"ui":"@/components/ui"}}"#,
        )
        .unwrap();
        fs::write(
            dir.path().join("src/index.css"),
            r#"
@import "tailwindcss";
:root {
  --primary: #4F46E5;
  --background: #FFFFFF;
}
.dark {
  --primary: #818CF8;
  --background: #09090B;
}
@theme {
  --color-primary: var(--primary);
}
"#,
        )
        .unwrap();

        let store = DesignSystemStore::default();
        let figma_tokens = vec![DesignToken {
            id: "v1".into(),
            name: "color/primary".into(),
            css_var: "--color-primary".into(),
            collection: "Brand".into(),
            token_type: "color".into(),
            value: "#4F46E5".into(),
            source_doc: "DS.fig".into(),
            source_kind: "figma_variable".into(),
            mode_values: BTreeMap::from([
                ("Light".into(), "#4F46E5".into()),
                ("Dark".into(), "#818CF8".into()),
            ]),
            alias_of: None,
            mapped_code_token: None,
            usage_hint: None,
        }];

        let scan = scan_repository_tokens(dir.path(), store.active(), &figma_tokens, &[]).unwrap();
        assert_eq!(scan.detected_format, "tailwind-v4");
        assert_eq!(scan.detected_mode_strategy, "class-dark");
        assert!(scan.target_files.contains(&"src/index.css".to_string()));
        assert!(scan.repo_tokens.iter().any(|t| t.name == "--primary" && t.mode == "Light"));
        assert!(scan.repo_tokens.iter().any(|t| t.name == "--primary" && t.mode == "Dark"));
        assert_eq!(scan.suggested_mappings.len(), 1);
        assert_eq!(scan.suggested_mappings[0].code_token, "--color-primary");
    }

    fn material_modes(saved: &str, files: &[(&str, &str)]) -> String {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("src/theme")).unwrap();
        for (name, content) in files {
            fs::write(dir.path().join("src").join(name), content).unwrap();
        }
        let mut store = DesignSystemStore::with_builtin_presets();
        store.active_id = "material-design-3".into();
        store.active_mut().token_config.mode_strategy = saved.into();
        let scan = scan_repository_tokens(dir.path(), store.active(), &[], &[]).unwrap();
        assert_eq!(scan.detected_format, "mui-theme");
        scan.detected_mode_strategy
    }

    #[test]
    fn mui_themes_with_two_modes_are_recognized() {
        for theme in [
            "createTheme({ colorSchemes: { dark: true } })",
            "(mode: PaletteMode) => createTheme({ palette: { mode } })",
            "createTheme({ palette: { mode: prefersDark ? 'dark' : 'light' } })",
            "createTheme({ palette: { mode: settings.mode, primary } })",
            "[createTheme({ palette: { mode: 'light' } }), createTheme({ palette: { mode: \"dark\" } })]",
            // Without a mode, the theme is light.
            "[createTheme({ palette: { primary } }), createTheme({ palette: { mode: 'dark' } })]",
        ] {
            assert_eq!(material_modes("none", &[("theme.ts", theme)]), "mui-color-schemes", "{theme}");
        }
        let files = [
            ("theme/light.theme.ts", "createTheme({ palette: { mode: 'light' } })"),
            ("theme/dark.theme.ts", "createTheme({ palette: { mode: 'dark' } })"),
        ];
        assert_eq!(material_modes("none", &files), "mui-color-schemes");
    }

    #[test]
    fn mui_themes_without_evidence_of_modes_keep_the_saved_strategy() {
        for theme in [
            "createTheme({ palette: { mode: 'dark' } })",
            "createTheme({ palette: { primary: { light: '#fff', main: '#888', dark: '#000' } } })",
            "createTheme({ palette: { mode: 'dark' } }) // or a mode for each person\n/* colorSchemes */",
        ] {
            for saved in ["none", "class-dark", "data-theme", "media", "mui-color-schemes"] {
                assert_eq!(material_modes(saved, &[("theme.ts", theme)]), saved, "{theme}");
            }
        }
    }

    // A person may never have saved a configuration for a repository that has two modes.
    #[test]
    fn material_profiles_do_not_start_as_single_mode() {
        let store = DesignSystemStore::with_builtin_presets();
        let material = store.profiles.iter().find(|p| p.id == "material-design-3").unwrap();
        assert_eq!(material.token_config.mode_strategy, "mui-color-schemes");
        let custom = crate::design_systems::DesignSystemTokenConfig::default_for_stack("material-design", "mui_sx");
        assert_eq!(custom.mode_strategy, "mui-color-schemes");
    }
}
