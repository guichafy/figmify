//! Static, safe repository Design Token scanner (CSS custom properties, Tailwind v4 `@theme`,
//! shadcn `components.json`, MUI theme files, and DTCG/JSON token files).
//!
//! Never executes repository code, ignores symlinks/hidden/dependency folders, and caps reads.

use crate::acp::files::scoped_entry;
use crate::design_systems::mui_modes::MuiModes;
use crate::design_systems::registry::detect_shadcn_components_json;
use crate::design_systems::{DesignSystemProfile, TokenMappingEntry};
use crate::error::AppResult;
use crate::figma::tokens::{normalize_css_var, DesignToken, ObservedLayerToken, EXPORT_HEADER};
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
            // An export has every mode of the Figma file, whatever the strategy of the project is.
            if !content.contains(EXPORT_HEADER) {
                has_dark_class |= parsed.has_dark_class;
                has_data_theme |= parsed.has_data_theme;
                has_media_dark |= parsed.has_media_dark;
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
    // `:not(.dark)` is about the other mode.
    static NEGATED: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r":not\([^()]*\)").expect("valid pattern"));
    let clean = strip_css_comments(content);
    let mut tokens = Vec::new();
    let mut has_tailwind_theme = false;

    let mut stack: Vec<String> = Vec::new();
    let mut header = String::new();
    let mut decl = String::new();

    for ch in clean.chars() {
        match ch {
            '{' => {
                let selector = NEGATED.replace_all(header.trim(), "").into_owned();
                let lower = selector.to_lowercase();
                if lower.starts_with("@theme") {
                    has_tailwind_theme = true;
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

    let declared_in = |scope: fn(&str) -> bool| tokens.iter().any(|(_, context)| scope(context));
    ParsedCssFile {
        has_tailwind_theme,
        // A rule without tokens, such as `.dark { color-scheme: dark }`, is no evidence.
        has_dark_class: declared_in(|context| context.contains(".dark")),
        has_data_theme: declared_in(|context| context.contains("data-theme")),
        has_media_dark: declared_in(|context| context.contains("prefers-color-scheme") && context.contains("dark")),
        tokens: tokens.into_iter().map(|(token, _)| token).collect(),
    }
}

fn record_css_decl(
    decl: &str,
    stack: &[String],
    file_path: &str,
    out: &mut Vec<(RepoTokenEntry, String)>,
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
    let entry = RepoTokenEntry {
        name: key.to_string(),
        value: val.to_string(),
        token_type,
        file_path: file_path.to_string(),
        mode,
    };
    out.push((entry, context));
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
            "const tokens = (mode) => ({ palette: { mode, ...(mode === 'light' ? a : b) } });\ncreateTheme(tokens(mode))",
            "const [mode, setMode] = useState('dark');\ncreateTheme({ palette: { mode } })",
            "const mode = prefersDark ? 'dark' : 'light';\ncreateTheme({ palette: { mode } })",
            "createTheme({ palette: { mode: mode as PaletteMode } })",
            "createTheme({ palette: { mode: (settings.mode satisfies PaletteMode) } })",
            "createTheme({ palette: { mode: (dark ? 'dark' : 'light') as PaletteMode } })",
            "createTheme({ palette: mode === 'light' ? { primary: a } : { primary: b } })",
            "createTheme({ palette: 'dark' !== mode ? lightPalette : darkPalette })",
            "createTheme({\n  palette:\n    (settings.mode as PaletteMode) === 'dark'\n      ? { mode: 'dark' }\n      : { mode: 'light' },\n})",
            "createTheme({ palette: prefersDark ? darkPalette : lightPalette })",
            "createTheme({ palette: !isLight ? darkPalette : lightPalette })",
            "createTheme({ palette: palettes[mode] })",
            "createTheme({ palette: palettes[settings.mode as PaletteMode] as PaletteOptions })",
            "createTheme({ palette: tokens.palettes[colorScheme] })",
            "createTheme({ palette: { ...palettes[mode] } })",
            "const palette = mode === 'light'\n  ? lightPalette\n  : darkPalette\ncreateTheme({ palette })",
            "const palette: PaletteOptions =\n  palettes[mode]\ncreateTheme({ palette })",
            "const palette =\n  // The person chooses.\n  (prefersDark ? darkPalette : lightPalette) as PaletteOptions\nexport default createTheme({ palette })",
            "const lightPalette: PaletteOptions = { mode: 'light' };\nconst darkPalette = { mode: 'dark' };\ncreateTheme({ palette: lightPalette })",
            // The choice can be inside a call or a function.
            "const getPalette = (mode) => ({ mode, ...(mode === \"dark\" ? a : b) })\ncreateTheme({ palette: getPalette(mode) })",
            "const palette = useMemo(() => (dark ? a : b), [dark])\ncreateTheme({ palette })",
            "createTheme({ palette: merge(base, mode === 'dark' ? a : b) })",
            "createTheme({ palette: merge(dense ? c : d, mode === 'dark' ? a : b) })",
            "createTheme({ palette: makePalette({ primary: { main: mode === 'dark' ? a : b } }) })",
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
            // Later arguments complete the first theme.
            "const theme = createTheme({ palette: { mode: 'dark' } });\nexport default createTheme(theme, ptBR);",
            "const base = createTheme({ palette: { mode: 'dark' } });\ncreateTheme(base, { palette: { primary: { main: base.palette.primary.main } } });",
            "const base = createTheme({ palette: { mode: 'dark' } });\ncreateTheme({ ...base, shape: { borderRadius: 4 } });",
            "const base = createTheme({ palette: { mode: 'dark' } });\ncreateTheme({ palette: { ...base.palette, primary } });",
            "const mode = 'dark';\ncreateTheme({ palette: { mode } });",
            "const mode: PaletteMode = \"dark\";\ncreateTheme({ palette: { mode: mode, primary } });",
            "createTheme({ palette: { mode: 'dark' as const } });",
            "const mode = 'dark';\ncreateTheme({ palette: { mode: mode as PaletteMode } });",
            "const mode = 'dark' satisfies PaletteMode;\ncreateTheme({ palette: { mode: mode satisfies PaletteMode } });",
            "const mode = 'dark' as PaletteMode;\ncreateTheme({ palette: palettes[mode] });",
            "const mode: PaletteMode = 'dark';\ncreateTheme({ palette: mode === 'light' ? { primary: a } : { primary: b } });",
            "createTheme({ palette: palettes['dark'] });",
            "createTheme({ palette: palettes.dark });",
            "createTheme({ palette: palettes[brand] });",
            "const isDark = true;\ncreateTheme({ palette: isDark ? darkPalette : lightPalette });",
            // Without semicolons, the next line is another statement.
            "const palette = darkPalette\nconst gap = dense ? 4 : 8\ncreateTheme({ palette })",
            "const palette = darkPalette\nconst gap = isDarkMode ? 4 : 8\ncreateTheme({ palette })",
            "const palette = base\nconst bg = theme.palette.mode === 'dark' ? a : b\ncreateTheme({ palette })",
            "createTheme({ palette: makePalette({ mode: 'dark', primary: x ? a : b }) })",
            "createTheme({ palette: merge({ mode: 'dark' }, dense ? a : b) })",
            // Neither the optional parameters of TypeScript nor what comes before a condition chooses.
            "const makePalette = (primary, mode?: PaletteMode) => ({ mode: 'dark', primary })\ncreateTheme({ palette: makePalette(red) })",
            "const palette = build(() => { const darkGap = dense ? 4 : 8; return base })\ncreateTheme({ palette })",
            "const palette = build(() => { setMode(); return dense ? a : b })\ncreateTheme({ palette })",
            "const palette = build(() => {\n  setMode()\n  return dense ? a : b\n})\ncreateTheme({ palette })",
            "createTheme({ palette: highlight ? strongPalette : palette });",
            "createTheme({ palette: highContrast ? strongPalette : palette });",
            "import { mode } from './config';\ncreateTheme({ palette: palettes[mode] });",
            "const settings = { mode: 'dark' };\ncreateTheme({ palette: { mode: settings.mode } });",
            "import { mode } from './config';\ncreateTheme({ palette: { mode } });",
            "createTheme({ palette: { mode: 'dark' }, custom: { label: 'the mode of colorSchemes: {' } });",
            "// Don't change the mode\ncreateTheme({ palette: { mode: 'dark' }, transitions: { mode: 'light' } });",
            "createTheme({ palette: { mode: 'dark' } });\nconst scheme = theme.colorSchemes?.light ?? theme.palette.mode;",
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

    fn css_modes(profile: &str, saved: &str, css: &str) -> RepoTokensScan {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("src/styles")).unwrap();
        fs::write(dir.path().join("src/styles/theme.css"), css).unwrap();
        let mut store = DesignSystemStore::with_builtin_presets();
        store.active_id = profile.into();
        store.active_mut().token_config.mode_strategy = saved.into();
        scan_repository_tokens(dir.path(), store.active(), &[], &[]).unwrap()
    }

    // The export writes every mode of the file, even when the project has only one.
    #[test]
    fn exports_of_figmify_do_not_change_the_saved_strategy() {
        let mut token = DesignToken::profile_token("bg", "bg", "--bg", "Base", "color", "#FFFFFF", "DS.fig");
        token.mode_values = BTreeMap::from([("Light".into(), "#FFFFFF".into()), ("Dark".into(), "#111111".into())]);
        for saved in ["none", "class-dark", "data-theme", "media", "mui-color-schemes"] {
            for written in ["none", "class-dark", "data-theme", "media"] {
                let mut config = DesignSystemStore::default().active().token_config.clone();
                config.mode_strategy = written.into();
                let bundle = crate::figma::tokens::extract_design_tokens_with_config(&[], &[token.clone()], Some(&config));
                for css in [&bundle.css_variables, &bundle.tailwind_theme] {
                    let scan = css_modes("acme-ds", saved, css);
                    assert_eq!(scan.detected_mode_strategy, saved, "{css}");
                    assert!(scan.repo_tokens.iter().any(|t| t.mode == "Dark"), "{css}");
                }
            }
        }
    }

    #[test]
    fn only_rules_with_tokens_are_evidence_of_modes() {
        for profile in ["shadcn-ui", "material-design-3"] {
            for saved in ["none", "class-dark", "media"] {
                for css in [
                    ".dark { color-scheme: dark; }",
                    "@media (prefers-color-scheme: dark) { body { margin: 0; } }",
                    "[data-theme=\"dark\"] { color-scheme: dark; }",
                    ":root:not(.dark):not([data-theme]) { --bg: #FFFFFF; }",
                ] {
                    assert_eq!(css_modes(profile, saved, css).detected_mode_strategy, saved, "{css}");
                }
            }
            for (css, strategy) in [
                (".dark { --bg: #111111; }", "class-dark"),
                ("[data-theme=\"dark\"] { --bg: #111111; }", "data-theme"),
                ("@media (prefers-color-scheme: dark) { :root { --bg: #111111; } }", "media"),
            ] {
                assert_eq!(css_modes(profile, "none", css).detected_mode_strategy, strategy, "{css}");
            }
        }
        let scan = css_modes("shadcn-ui", "none", ":root:not(.dark) { --bg: #FFFFFF; }");
        assert_eq!(scan.repo_tokens[0].mode, "Light");
    }
}
