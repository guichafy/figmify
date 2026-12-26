//! Static, safe repository Design Token scanner (CSS custom properties, Tailwind v4 `@theme`,
//! shadcn `components.json`, and DTCG/JSON token files).
//!
//! Never executes repository code, ignores symlinks/hidden/dependency folders, and caps reads.

use crate::acp::files::scoped_entry;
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
    /// The strategy that the selectors in the CSS show, exports of Figmify included. The detected one
    /// ignores exports, so the two differ when the saved configuration is out of date.
    #[serde(skip)]
    pub written_mode_strategy: Option<String>,
    pub target_files: Vec<String>,
    pub css_prefix: Option<String>,
    pub repo_tokens: Vec<RepoTokenEntry>,
    #[serde(default)]
    pub matches: Vec<super::token_join::TokenMatch>,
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
    let mut has_dtcg_json = false;
    let (mut writes_dark_class, mut writes_data_theme, mut writes_media_dark) = (false, false, false);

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
            writes_dark_class |= parsed.has_dark_class;
            writes_data_theme |= parsed.has_data_theme;
            writes_media_dark |= parsed.has_media_dark;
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
        }
    }

    let detected_format = if shadcn.is_some() && !has_tailwind_theme {
        "shadcn-css-vars".to_string()
    } else if has_tailwind_theme || active_ds.styling == "tailwind" {
        "tailwind-v4".to_string()
    } else if has_dtcg_json && repo_tokens.iter().all(|t| !t.name.starts_with("--")) {
        "dtcg-json".to_string()
    } else {
        "css-vars".to_string()
    };

    let detected_mode_strategy = mode_strategy(has_dark_class, has_data_theme, has_media_dark)
        .unwrap_or_else(|| active_ds.token_config.mode_strategy.clone());
    let written_mode_strategy = mode_strategy(writes_dark_class, writes_data_theme, writes_media_dark);

    let css_prefix = detect_common_css_prefix(&repo_tokens);
    let suggested_mappings = build_deterministic_suggestions(
        figma_tokens,
        observed_tokens,
        &repo_tokens,
        &detected_format,
    );

    Ok(RepoTokensScan {
        repo_path: repo_dir.to_string_lossy().into_owned(),
        matches: figma_tokens.iter().map(|t| super::token_join::join(t, &repo_tokens, &detected_format)).collect(),
        detected_format,
        detected_mode_strategy,
        written_mode_strategy,
        target_files,
        css_prefix,
        repo_tokens,
        suggested_mappings,
        warnings,
    })
}

fn mode_strategy(dark_class: bool, data_theme: bool, media_dark: bool) -> Option<String> {
    let strategy = match (dark_class, data_theme, media_dark) {
        (true, _, _) => "class-dark",
        (_, true, _) => "data-theme",
        (_, _, true) => "media",
        _ => return None,
    };
    Some(strategy.into())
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
            || (lower.ends_with(".json") && (lower.contains("token") || lower.contains("theme")));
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

fn detect_common_css_prefix(tokens: &[RepoTokenEntry]) -> Option<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for tok in tokens {
        for prefix in ["--color-", "--ds-", "--brand-"] {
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
        let hit = super::token_join::join(fig, repo_tokens, format);
        if hit.status != "matched" { continue; }
        if let Some(repo_tok) = repo_tokens.iter().find(|r| Some(&r.name) == hit.target.as_ref()) {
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
            source_doc_id: None,
            collection_id: None,
            raw_value_type: Some("COLOR".into()),
            source_kind: "figma_variable".into(),
            mode_values: BTreeMap::from([
                ("Light".into(), "#4F46E5".into()),
                ("Dark".into(), "#818CF8".into()),
            ]),
            alias_of: None,
            mapped_code_token: None,
            usage_hint: None,
            in_use: false,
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

    fn css_modes(saved: &str, css: &str) -> RepoTokensScan {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("src/styles")).unwrap();
        fs::write(dir.path().join("src/styles/theme.css"), css).unwrap();
        let mut store = DesignSystemStore::with_builtin_presets();
        store.active_mut().token_config.mode_strategy = saved.into();
        scan_repository_tokens(dir.path(), store.active(), &[], &[]).unwrap()
    }

    // The export writes every mode of the file, even when the project has only one.
    #[test]
    fn exports_of_figmify_do_not_change_the_saved_strategy() {
        let mut token = DesignToken::profile_token("bg", "bg", "--bg", "Base", "color", "#FFFFFF", "DS.fig");
        token.mode_values = BTreeMap::from([("Light".into(), "#FFFFFF".into()), ("Dark".into(), "#111111".into())]);
        for saved in ["none", "class-dark", "data-theme", "media"] {
            for written in ["none", "class-dark", "data-theme", "media"] {
                let mut config = DesignSystemStore::default().active().token_config.clone();
                config.mode_strategy = written.into();
                let bundle = crate::figma::tokens::extract_design_tokens_with_config(&[], &[token.clone()], Some(&config));
                for css in [&bundle.css_variables, &bundle.tailwind_theme] {
                    let scan = css_modes(saved, css);
                    assert_eq!(scan.detected_mode_strategy, saved, "{css}");
                    assert!(scan.repo_tokens.iter().any(|t| t.mode == "Dark"), "{css}");
                }
            }
        }
    }

    #[test]
    fn only_rules_with_tokens_are_evidence_of_modes() {
        for saved in ["none", "class-dark", "media"] {
            for css in [
                ".dark { color-scheme: dark; }",
                "@media (prefers-color-scheme: dark) { body { margin: 0; } }",
                "[data-theme=\"dark\"] { color-scheme: dark; }",
                ":root:not(.dark):not([data-theme]) { --bg: #FFFFFF; }",
            ] {
                assert_eq!(css_modes(saved, css).detected_mode_strategy, saved, "{css}");
            }
        }
        for (css, strategy) in [
            (".dark { --bg: #111111; }", "class-dark"),
            ("[data-theme=\"dark\"] { --bg: #111111; }", "data-theme"),
            ("@media (prefers-color-scheme: dark) { :root { --bg: #111111; } }", "media"),
        ] {
            assert_eq!(css_modes("none", css).detected_mode_strategy, strategy, "{css}");
        }
        let scan = css_modes("none", ":root:not(.dark) { --bg: #FFFFFF; }");
        assert_eq!(scan.repo_tokens[0].mode, "Light");
    }
}
