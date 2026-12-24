//! Hybrid Storybook & Lightweight Component Workbench engine.
//!
//! - Mode A: Connect to an existing Storybook dev server or static build (`index.json` / `stories.json`).
//! - Mode B: Scan any React + TypeScript repository directly (extracting exported components,
//!   TypeScript props/union variants, JSDoc descriptions, and `.stories.tsx` files) to power
//!   Figmify's built-in Component Workbench when no Storybook is configured.

pub mod preview;

use crate::error::{AppError, AppResult};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorybookStoryEntry {
    pub id: String,
    pub title: String,
    pub name: String,
    pub entry_type: String,
    pub import_path: Option<String>,
    pub component_path: Option<String>,
    pub tags: Vec<String>,
    pub iframe_url: String,
    #[serde(default)]
    pub external_preview_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentPropSpec {
    pub name: String,
    pub prop_type: String,
    pub required: bool,
    pub options: Vec<String>,
    pub default_value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedComponent {
    pub id: String,
    pub name: String,
    pub file_path: String,
    pub import_path: String,
    pub export_type: String,
    pub description: Option<String>,
    pub props: Vec<ComponentPropSpec>,
    pub story_file: Option<String>,
    pub storybook_id: Option<String>,
    pub source_preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorybookCatalog {
    pub mode: String,
    pub connected_url: Option<String>,
    pub external_stories: Vec<StorybookStoryEntry>,
    pub local_components: Vec<ScannedComponent>,
}

impl Default for StorybookCatalog {
    fn default() -> Self {
        Self::sample_workbench_catalog()
    }
}

impl StorybookCatalog {
    /// Built-in starter Design System component specs for immediate interactive Workbench preview.
    pub fn sample_workbench_catalog() -> Self {
        Self {
            mode: "workbench".into(),
            connected_url: None,
            external_stories: vec![],
            local_components: vec![
                ScannedComponent {
                    id: "sample-button".into(),
                    name: "Button".into(),
                    file_path: "src/components/ui/Button.tsx".into(),
                    import_path: "@/components/ui/Button".into(),
                    export_type: "named".into(),
                    description: Some("Primary & secondary action button from Acme Design System.".into()),
                    props: vec![
                        ComponentPropSpec {
                            name: "variant".into(),
                            prop_type: "'primary' | 'secondary' | 'ghost'".into(),
                            required: false,
                            options: vec!["primary".into(), "secondary".into(), "ghost".into()],
                            default_value: Some("primary".into()),
                        },
                        ComponentPropSpec {
                            name: "size".into(),
                            prop_type: "'sm' | 'md' | 'lg'".into(),
                            required: false,
                            options: vec!["sm".into(), "md".into(), "lg".into()],
                            default_value: Some("md".into()),
                        },
                        ComponentPropSpec {
                            name: "disabled".into(),
                            prop_type: "boolean".into(),
                            required: false,
                            options: vec![],
                            default_value: Some("false".into()),
                        },
                        ComponentPropSpec {
                            name: "children".into(),
                            prop_type: "ReactNode".into(),
                            required: true,
                            options: vec![],
                            default_value: Some("Upgrade Plan".into()),
                        },
                    ],
                    story_file: Some("src/components/ui/Button.stories.tsx".into()),
                    storybook_id: Some("components-button--primary".into()),
                    source_preview: r#"export interface ButtonProps {
  variant?: 'primary' | 'secondary' | 'ghost';
  size?: 'sm' | 'md' | 'lg';
  disabled?: boolean;
  children: React.ReactNode;
}

export function Button({ variant = 'primary', size = 'md', disabled, children }: ButtonProps) {
  return <button data-variant={variant} data-size={size} disabled={disabled}>{children}</button>;
}"#.into(),
                },
                ScannedComponent {
                    id: "sample-status-badge".into(),
                    name: "StatusBadge".into(),
                    file_path: "src/components/ui/StatusBadge.tsx".into(),
                    import_path: "@/components/ui/StatusBadge".into(),
                    export_type: "named".into(),
                    description: Some("Semantic status pill indicator for plans, billing, and pipelines.".into()),
                    props: vec![
                        ComponentPropSpec {
                            name: "tone".into(),
                            prop_type: "'success' | 'warning' | 'neutral' | 'danger'".into(),
                            required: false,
                            options: vec!["success".into(), "warning".into(), "neutral".into(), "danger".into()],
                            default_value: Some("success".into()),
                        },
                        ComponentPropSpec {
                            name: "children".into(),
                            prop_type: "string".into(),
                            required: true,
                            options: vec![],
                            default_value: Some("Pro Active".into()),
                        },
                    ],
                    story_file: Some("src/components/ui/StatusBadge.stories.tsx".into()),
                    storybook_id: Some("components-statusbadge--success".into()),
                    source_preview: r#"export interface StatusBadgeProps {
  tone?: 'success' | 'warning' | 'neutral' | 'danger';
  children: string;
}

export function StatusBadge({ tone = 'success', children }: StatusBadgeProps) {
  return <span data-tone={tone}>{children}</span>;
}"#.into(),
                },
                ScannedComponent {
                    id: "sample-metric-card".into(),
                    name: "MetricCard".into(),
                    file_path: "src/components/ui/MetricCard.tsx".into(),
                    import_path: "@/components/ui/MetricCard".into(),
                    export_type: "named".into(),
                    description: Some("KPI summary card with label, highlighted metric value, and optional delta.".into()),
                    props: vec![
                        ComponentPropSpec {
                            name: "label".into(),
                            prop_type: "string".into(),
                            required: true,
                            options: vec![],
                            default_value: Some("Monthly Spend".into()),
                        },
                        ComponentPropSpec {
                            name: "value".into(),
                            prop_type: "string".into(),
                            required: true,
                            options: vec![],
                            default_value: Some("$2,480".into()),
                        },
                        ComponentPropSpec {
                            name: "delta".into(),
                            prop_type: "string".into(),
                            required: false,
                            options: vec![],
                            default_value: Some("+12.4%".into()),
                        },
                    ],
                    story_file: None,
                    storybook_id: Some("components-metriccard--default".into()),
                    source_preview: r#"export interface MetricCardProps {
  label: string;
  value: string;
  delta?: string;
}

export function MetricCard({ label, value, delta }: MetricCardProps) {
  return (
    <article className="rounded-xl border border-slate-800 bg-slate-900 p-5">
      <p className="text-xs text-slate-400">{label}</p>
      <p className="mt-2 text-2xl font-bold text-slate-50">{value}</p>
      {delta && <span className="mt-1 text-xs text-emerald-400">{delta}</span>}
    </article>
  );
}"#.into(),
                },
                ScannedComponent {
                    id: "sample-textfield".into(),
                    name: "TextField".into(),
                    file_path: "src/components/ui/TextField.tsx".into(),
                    import_path: "@/components/ui/TextField".into(),
                    export_type: "named".into(),
                    description: Some("Accessible form input with explicit label and error hint.".into()),
                    props: vec![
                        ComponentPropSpec {
                            name: "label".into(),
                            prop_type: "string".into(),
                            required: true,
                            options: vec![],
                            default_value: Some("Billing Email".into()),
                        },
                        ComponentPropSpec {
                            name: "placeholder".into(),
                            prop_type: "string".into(),
                            required: false,
                            options: vec![],
                            default_value: Some("billing@acme.dev".into()),
                        },
                        ComponentPropSpec {
                            name: "error".into(),
                            prop_type: "string".into(),
                            required: false,
                            options: vec![],
                            default_value: Some("".into()),
                        },
                    ],
                    story_file: None,
                    storybook_id: Some("components-textfield--default".into()),
                    source_preview: r#"export interface TextFieldProps {
  label: string;
  placeholder?: string;
  error?: string;
}

export function TextField({ label, placeholder, error }: TextFieldProps) {
  return (
    <div className="flex flex-col gap-1.5">
      <label className="text-xs font-medium text-slate-300">{label}</label>
      <input placeholder={placeholder} className="rounded-lg border border-slate-700 bg-slate-950 px-3 py-2 text-sm" />
      {error && <span className="text-xs text-rose-400">{error}</span>}
    </div>
  );
}"#.into(),
                },
            ],
        }
    }
}

/// A copied Storybook link can point to the manager, a specific story or
/// the preview iframe. Keep any deployment subdirectory in all three cases.
pub fn storybook_base_url(input: &str) -> AppResult<String> {
    let invalid = || AppError::Storybook("Informe uma URL HTTP ou HTTPS do Storybook.".into());
    let mut url = reqwest::Url::parse(input.trim()).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "http" | "https") || !url.has_host() {
        return Err(invalid());
    }
    url.set_fragment(None);
    url.set_query(None);
    if matches!(
        url.path().rsplit('/').next(),
        Some("iframe.html" | "index.html" | "stories.json" | "index.json")
    ) {
        url.path_segments_mut().map_err(|_| invalid())?.pop();
    }
    Ok(url.as_str().trim_end_matches('/').to_owned())
}

// A UI hint only. The WebView always enforces the original response headers.
fn preview_needs_browser(
    app: &reqwest::Url,
    preview: &reqwest::Url,
    headers: &reqwest::header::HeaderMap,
) -> bool {
    let same_origin = app.origin() == preview.origin();
    let host = format!("{}://{}", app.scheme(), app.host_str().unwrap_or_default());
    let app_origin = app
        .port()
        .map_or_else(|| host.clone(), |port| format!("{host}:{port}"));
    let mut has_ancestors = false;
    for header in headers.get_all("content-security-policy") {
        let Ok(value) = header.to_str() else { continue };
        for directive in value.split(';') {
            let mut sources = directive.split_ascii_whitespace();
            if !sources
                .next()
                .is_some_and(|key| key.eq_ignore_ascii_case("frame-ancestors"))
            {
                continue;
            }
            has_ancestors = true;
            let allowed = sources.any(|source| {
                let source = source.trim_end_matches('/').to_ascii_lowercase();
                match source.as_str() {
                    "'self'" => same_origin,
                    "*" => matches!(app.scheme(), "http" | "https"),
                    "'none'" => false,
                    _ if source.ends_with(":*") => source.trim_end_matches(":*") == host,
                    _ => source == app_origin || source == format!("{}:", app.scheme()),
                }
            });
            if !allowed {
                return true;
            }
        }
    }
    !has_ancestors
        && headers
            .get("x-frame-options")
            .and_then(|h| h.to_str().ok())
            .is_some_and(|rule| {
                rule.eq_ignore_ascii_case("DENY")
                    || (!same_origin && rule.eq_ignore_ascii_case("SAMEORIGIN"))
            })
}

pub async fn fetch_storybook_index(base_url: &str) -> AppResult<Vec<StorybookStoryEntry>> {
    fetch_storybook_catalog(base_url, None)
        .await
        .map(|(_, stories)| stories)
}

pub(crate) async fn fetch_storybook_catalog(
    base_url: &str,
    app_url: Option<&reqwest::Url>,
) -> AppResult<(String, Vec<StorybookStoryEntry>)> {
    let trimmed = storybook_base_url(base_url)?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(6))
        .build()
        .map_err(|e| AppError::Storybook(e.to_string()))?;

    let mut payload: Option<Value> = None;
    for endpoint in ["index.json", "stories.json"] {
        let url = format!("{}/{}", trimmed, endpoint);
        if let Ok(resp) = client.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(json) = resp.json::<Value>().await {
                    payload = Some(json);
                    break;
                }
            }
        }
    }

    let root = payload.ok_or_else(|| {
        AppError::Storybook(format!(
            "Não foi possível obter o índice em {}. Confira se o Storybook está em execução.",
            trimmed
        ))
    })?;

    let mut stories = parse_storybook_index_json(&root, &trimmed)?;
    // All stories share the same iframe document. Probe it once, since a
    // blocked cross-origin iframe can still fire "load" in the WebView.
    if let (Some(app), Some(first)) = (app_url, stories.first()) {
        let response = client
            .get(&first.iframe_url)
            .timeout(std::time::Duration::from_secs(3))
            .send()
            .await;
        if let Ok(preview) = response {
            if preview_needs_browser(app, preview.url(), preview.headers()) {
                for story in &mut stories {
                    story.external_preview_only = true;
                }
            }
        }
    }
    Ok((trimmed, stories))
}

/// Parse modern Storybook indices and legacy stories.json.
pub fn parse_storybook_index_json(
    root: &Value,
    base_url: &str,
) -> AppResult<Vec<StorybookStoryEntry>> {
    let entries_map = root
        .get("entries")
        .or_else(|| root.get("stories"))
        .and_then(|v| v.as_object())
        .ok_or_else(|| {
            AppError::Storybook("JSON does not contain an 'entries' or 'stories' object".into())
        })?;

    let mut stories = Vec::new();
    for (id, item) in entries_map {
        let title = item
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Components")
            .to_string();
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Default")
            .to_string();
        let entry_type = item
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("story")
            .to_string();
        let import_path = item
            .get("importPath")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let tags = item
            .get("tags")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|t| t.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();

        let view_mode = if entry_type == "docs" {
            "docs"
        } else {
            "story"
        };
        let iframe_url = format!("{}/iframe.html?id={}&viewMode={}", base_url, id, view_mode);

        stories.push(StorybookStoryEntry {
            id: id.clone(),
            title,
            name,
            entry_type,
            import_path,
            component_path: item["componentPath"].as_str().map(str::to_owned),
            tags,
            iframe_url,
            external_preview_only: false,
        });
    }

    stories.sort_by(|a, b| a.title.cmp(&b.title).then_with(|| a.name.cmp(&b.name)));
    Ok(stories)
}

/// Use the ID published by Storybook. A story filename does not determine
/// its title hierarchy, export name or whether it has a Default example.
pub(crate) fn match_story<'a>(
    component: &ScannedComponent,
    stories: &'a [StorybookStoryEntry],
) -> Option<&'a StorybookStoryEntry> {
    stories
        .iter()
        .filter(|story| story.entry_type == "story")
        .filter_map(|story| {
            let exact_id = component.storybook_id.as_deref() == Some(story.id.as_str());
            let same_file = story
                .component_path
                .as_deref()
                .is_some_and(|path| path.trim_start_matches("./") == component.file_path);
            let same_story = component
                .story_file
                .as_deref()
                .zip(story.import_path.as_deref())
                .is_some_and(|(file, path)| path.trim_start_matches("./") == file);
            let same_name = story
                .title
                .rsplit('/')
                .next()
                .is_some_and(|name| name.trim().eq_ignore_ascii_case(&component.name));
            if !exact_id && !same_file && !same_story && !same_name {
                return None;
            }
            let rank = (
                exact_id,
                same_file,
                same_story,
                same_name,
                story.id.ends_with("--default"),
                story.id.ends_with("--primary"),
            );
            Some((rank, story))
        })
        .max_by_key(|(rank, _)| *rank)
        .map(|(_, story)| story)
}

/// Scan a local React + TypeScript repository to discover components, props, and story files.
pub fn scan_repository_components(repo_dir: &Path) -> AppResult<Vec<ScannedComponent>> {
    if !repo_dir.exists() || !repo_dir.is_dir() {
        return Err(AppError::NotFound(format!(
            "Repository path does not exist: {}",
            repo_dir.display()
        )));
    }

    let fn_re =
        Regex::new(r"(?m)export\s+(default\s+)?(?:function|const)\s+([A-Z][A-Za-z0-9_]*)\b")
            .unwrap();
    let iface_re = Regex::new(
        r"(?s)(?:export\s+)?(?:interface|type)\s+([A-Z][A-Za-z0-9_]*Props|Props)\s*(?:extends\s+[^{}]+|=\s*)?\{([^}]*)\}",
    )
    .unwrap();
    let inline_props_re = Regex::new(
        r"(?s)export\s+(?:default\s+)?function\s+([A-Z][A-Za-z0-9_]*)\s*\(\s*\{[^}]*\}\s*:\s*\{([^}]*)\}",
    )
    .unwrap();
    let prop_line_re = Regex::new(
        r"(?m)(?:^|[;,])\s*(?:readonly\s+)?([a-zA-Z_][a-zA-Z0-9_]*)(\?)?\s*:\s*([^;,\n]+)",
    )
    .unwrap();
    let union_lit_re = Regex::new(r#"['"]([^'"]+)['"]"#).unwrap();

    // First collect story files so we can associate them with components
    let mut story_files: HashMap<String, String> = HashMap::new();
    let mut candidate_files = Vec::new();
    let mut packages = HashMap::new();

    for entry in WalkDir::new(repo_dir)
        .follow_root_links(false)
        .max_depth(8)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !matches!(
                name.as_ref(),
                "node_modules"
                    | ".git"
                    | ".worktrees"
                    | "dist"
                    | "build"
                    | "target"
                    | ".next"
                    | "coverage"
                    | "storybook-static"
            )
        })
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if entry.file_name() == "package.json" {
            if let Some(dir) = path.parent() {
                // Only load manifests for packages that actually contain a candidate.
                packages.insert(dir.to_owned(), std::sync::OnceLock::new());
            }
            continue;
        }
        let rel = path
            .strip_prefix(repo_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");

        if rel.ends_with(".stories.tsx") || rel.ends_with(".stories.ts") {
            if let Some(stem) = path.file_name().and_then(|s| s.to_str()) {
                let comp_key = stem
                    .trim_end_matches(".stories.tsx")
                    .trim_end_matches(".stories.ts")
                    .to_lowercase();
                story_files.insert(comp_key, rel);
            }
            continue;
        }

        if rel.ends_with(".tsx")
            && !rel.ends_with(".test.tsx")
            && !rel.ends_with(".spec.tsx")
            && !rel.ends_with(".d.ts")
        {
            candidate_files.push((path.to_path_buf(), rel));
        }
    }

    let mut components = Vec::new();

    for (abs_path, rel_path) in candidate_files.into_iter().take(250) {
        let Ok(content) = std::fs::read_to_string(&abs_path) else {
            continue;
        };

        // Parse any `*Props` / `Props` interfaces and inline parameter types in this file.
        let mut props_by_name: HashMap<String, Vec<ComponentPropSpec>> = HashMap::new();
        let parse_prop_body = |body: &str| -> Vec<ComponentPropSpec> {
            let mut specs = Vec::new();
            for pcap in prop_line_re.captures_iter(body) {
                let pname = pcap[1].to_string();
                let required = pcap.get(2).is_none();
                let ptype = pcap[3].trim().trim_end_matches(',').to_string();
                let options: Vec<String> = if ptype.contains('|') {
                    union_lit_re
                        .captures_iter(&ptype)
                        .map(|u| u[1].to_string())
                        .collect()
                } else {
                    vec![]
                };
                let default_value = options.first().cloned();
                specs.push(ComponentPropSpec {
                    name: pname,
                    prop_type: ptype,
                    required,
                    options,
                    default_value,
                });
            }
            specs
        };
        for cap in iface_re.captures_iter(&content) {
            let props_type_name = cap[1].to_string();
            props_by_name.insert(props_type_name, parse_prop_body(&cap[2]));
        }
        for cap in inline_props_re.captures_iter(&content) {
            let key = format!("{}Props", &cap[1]);
            props_by_name
                .entry(key)
                .or_insert_with(|| parse_prop_body(&cap[2]));
        }

        // The closest package owns the source, even when it exports nothing.
        let import_path = abs_path
            .ancestors()
            .skip(1)
            .find_map(|dir| {
                packages
                    .get(dir)
                    .map(|cache| cache.get_or_init(|| package_exports(dir).unwrap_or_default()))
            })
            .and_then(|exports| exports.get(&abs_path).cloned())
            .unwrap_or_else(|| derive_import_path(&rel_path));
        let preview: String = content.lines().take(28).collect::<Vec<_>>().join("\n");

        let exported_in_file: Vec<(String, String)> = fn_re
            .captures_iter(&content)
            .filter_map(|cap| {
                let comp_name = cap[2].to_string();
                if comp_name.ends_with("Props") || comp_name.ends_with("Context") {
                    return None;
                }
                let export_type = if cap.get(1).is_some() {
                    "default".to_string()
                } else {
                    "named".to_string()
                };
                Some((comp_name, export_type))
            })
            .collect();
        let single_export = exported_in_file.len() == 1;

        for (comp_name, export_type) in exported_in_file {
            let props_key = format!("{}Props", comp_name);
            let props = props_by_name
                .remove(&props_key)
                .or_else(|| {
                    if single_export {
                        props_by_name.remove("Props")
                    } else {
                        None
                    }
                })
                .unwrap_or_default();
            let story_file = story_files.get(&comp_name.to_lowercase()).cloned();
            components.push(ScannedComponent {
                id: format!("repo-{}-{}", comp_name.to_lowercase(), components.len()),
                name: comp_name,
                file_path: rel_path.clone(),
                import_path: import_path.clone(),
                export_type,
                description: extract_leading_jsdoc(&content),
                props,
                story_file,
                storybook_id: None,
                source_preview: preview.clone(),
            });
        }
    }

    components.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(components)
}

/// Match only explicit source files. Never open export targets or infer that a
/// compiled file, barrel re-export or pattern refers to a particular component.
fn package_exports(dir: &Path) -> Option<HashMap<PathBuf, String>> {
    let path = dir.join("package.json");
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > 1024 * 1024 {
        return None;
    }
    let manifest: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let name = manifest.get("name")?.as_str()?;
    let valid_part = |s: &str| {
        !s.is_empty()
            && !matches!(s, "." | ".." | "node_modules")
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
    };
    match name.strip_prefix('@') {
        Some(scoped) => {
            let (org, pkg) = scoped.split_once('/')?;
            if !valid_part(org) || !valid_part(pkg) {
                return None;
            }
        }
        None if !valid_part(name) => return None,
        _ => {}
    }

    let mut by_file = HashMap::new();
    let mut record = |key: &str, value: &Value| {
        let public = match key {
            "." => name.to_owned(),
            _ => {
                let subpath = key.strip_prefix("./")?;
                if !subpath.split('/').all(valid_part) {
                    return None;
                }
                format!("{name}/{subpath}")
            }
        };
        // Only the ESM entry or an unconditional fallback is relevant for React imports.
        let target = value
            .get("import")
            .or_else(|| value.get("default"))
            .unwrap_or(value);
        let file = target.as_str()?.strip_prefix("./")?;
        if file.ends_with(".tsx") && file.split('/').all(valid_part) {
            by_file.entry(dir.join(file)).or_insert(public);
        }
        Some(())
    };
    let exports = manifest.get("exports")?;
    if let Some(entries) = exports
        .as_object()
        .filter(|m| m.keys().any(|k| k.starts_with('.')))
    {
        // Prefer the package root if it also lists a subpath for the same file.
        if let Some(root) = entries.get(".") {
            record(".", root);
        }
        for (key, target) in entries {
            if key != "." {
                record(key, target);
            }
        }
    } else {
        record(".", exports);
    }
    Some(by_file)
}

fn derive_import_path(rel_path: &str) -> String {
    let without_ext = rel_path
        .trim_end_matches(".tsx")
        .trim_end_matches(".ts")
        .trim_end_matches("/index");
    if let Some(rest) = without_ext.strip_prefix("src/") {
        format!("@/{}", rest)
    } else {
        format!("./{}", without_ext)
    }
}

fn extract_leading_jsdoc(content: &str) -> Option<String> {
    let trimmed = content.trim_start();
    if let Some(rest) = trimmed.strip_prefix("/**") {
        if let Some(end) = rest.find("*/") {
            let cleaned = rest[..end]
                .lines()
                .map(|l| l.trim().trim_start_matches('*').trim())
                .filter(|l| !l.is_empty() && !l.starts_with('@'))
                .collect::<Vec<_>>()
                .join(" ");
            if !cleaned.is_empty() {
                return Some(cleaned);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_components_use_public_exports_and_keep_their_export_style() {
        let repo = tempfile::tempdir().unwrap();
        let ui = repo.path().join("packages/ui");
        std::fs::create_dir_all(ui.join("src")).unwrap();
        std::fs::write(
            ui.join("package.json"),
            r#"{"name":"@org/ui","exports":{
              "./controls/Button":"./src/Button.tsx",
              ".":"./src/index.tsx",
              "./Tag":{"types":"./dist/Tag.d.ts","import":"./src/Tag.tsx"},
              "./Hidden":"./dist/Hidden.js"
            }}"#,
        )
        .unwrap();
        for (file, source) in [
            ("Button", "export function Button() { return null; }"),
            ("index", "export default function Theme() { return null; }"),
            ("Tag", "export const Tag = () => null;"),
            ("Hidden", "export const Hidden = () => null;"),
        ] {
            std::fs::write(ui.join(format!("src/{file}.tsx")), source).unwrap();
        }
        let found = scan_repository_components(repo.path()).unwrap();
        let paths: Vec<_> = found
            .iter()
            .map(|c| {
                (
                    c.name.as_str(),
                    c.import_path.as_str(),
                    c.export_type.as_str(),
                )
            })
            .collect();
        assert_eq!(
            paths,
            [
                ("Button", "@org/ui/controls/Button", "named"),
                ("Hidden", "./packages/ui/src/Hidden", "named"),
                ("Tag", "@org/ui/Tag", "named"),
                ("Theme", "@org/ui", "default"),
            ]
        );
        assert_eq!(found[0].file_path, "packages/ui/src/Button.tsx");
    }

    #[test]
    fn direct_root_export_respects_nested_package_boundaries_and_invalid_manifests() {
        let repo = tempfile::tempdir().unwrap();
        let dir = repo.path().join("src/ui");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            repo.path().join("package.json"),
            r#"{"name":"outer","exports":{"./Card":"./src/ui/Card.tsx"}}"#,
        )
        .unwrap();
        std::fs::write(dir.join("Card.tsx"), "export const Card = () => null;").unwrap();
        for (manifest, expected) in [
            (r#"{"name":"inner","exports":"./Card.tsx"}"#, "inner"),
            (
                r#"{"name":"inner","exports":{"./../Card":"./Card.tsx"}}"#,
                "@/ui/Card",
            ),
            (
                r#"{"name":"inner","exports":{"./Card":"../Card.tsx"}}"#,
                "@/ui/Card",
            ),
            (
                r#"{"name":"inner","exports":{"types":"./Card.tsx"}}"#,
                "@/ui/Card",
            ),
            ("{}", "@/ui/Card"),
            ("{broken", "@/ui/Card"),
        ] {
            std::fs::write(dir.join("package.json"), manifest).unwrap();
            let found = scan_repository_components(repo.path()).unwrap();
            assert_eq!(found[0].import_path, expected, "{manifest}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn scanner_ignores_symlinked_manifests_and_directories() {
        use std::os::unix::fs::symlink;
        let repo = tempfile::tempdir().unwrap();
        let external = tempfile::tempdir().unwrap();
        let manifest = external.path().join("package.json");
        std::fs::write(&manifest, r#"{"name":"external","exports":"./Card.tsx"}"#).unwrap();
        std::fs::write(
            external.path().join("Other.tsx"),
            "export const Other = () => null;",
        )
        .unwrap();
        std::fs::write(
            repo.path().join("Card.tsx"),
            "export const Card = () => null;",
        )
        .unwrap();
        symlink(&manifest, repo.path().join("package.json")).unwrap();
        symlink(external.path(), repo.path().join("linked")).unwrap();
        let found = scan_repository_components(repo.path()).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].import_path, "./Card");
    }

    #[test]
    fn pasted_links_keep_the_storybook_mount_point() {
        for link in [
            "http://localhost:16006/ui/?path=/story/store--pay",
            "http://localhost:16006/ui/iframe.html?id=store--pay&viewMode=story",
            "http://localhost:16006/ui/index.json",
            "http://localhost:16006/ui/index.html#anchor",
        ] {
            assert_eq!(
                storybook_base_url(link).unwrap(),
                "http://localhost:16006/ui"
            );
        }
        assert!(storybook_base_url("file:///tmp/storybook").is_err());
    }

    #[test]
    fn storybook_dev_server_allows_http_loopback_but_not_native_origin() {
        let preview = reqwest::Url::parse("http://127.0.0.1:6006/iframe.html").unwrap();
        let native = reqwest::Url::parse("tauri://localhost/").unwrap();
        let dev = reqwest::Url::parse("http://localhost:1420/").unwrap();
        let mut headers = reqwest::header::HeaderMap::new();
        assert!(!preview_needs_browser(&native, &preview, &headers));
        headers.insert(
            "content-security-policy",
            "frame-ancestors 'self' http://localhost:* http://*.localhost:* http://127.0.0.1:*"
                .parse()
                .unwrap(),
        );
        assert!(!preview_needs_browser(&dev, &preview, &headers));
        assert!(preview_needs_browser(&native, &preview, &headers));
        headers.insert(
            "content-security-policy",
            "frame-ancestors 'self' tauri://localhost".parse().unwrap(),
        );
        assert!(!preview_needs_browser(&native, &preview, &headers));
        headers.remove("content-security-policy");
        headers.insert("x-frame-options", "SAMEORIGIN".parse().unwrap());
        assert!(preview_needs_browser(&native, &preview, &headers));
        assert!(!preview_needs_browser(&preview, &preview, &headers));
    }

    #[test]
    fn real_index_paths_resolve_stories_without_guessing_default_ids() {
        let repo = tempfile::tempdir().unwrap();
        let src = repo.path().join("src");
        std::fs::create_dir(&src).unwrap();
        std::fs::write(
            src.join("Checkout.tsx"),
            r#"
            interface CheckoutProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
                label: string;
                disabled?: boolean;
                tone?: "pay" | "cancel";
            }
            export function Checkout(props: CheckoutProps) { return null; }
            type TotalProps = { label: string; count: number; visible?: boolean };
            export const Total = () => null;
        "#,
        )
        .unwrap();
        std::fs::write(src.join("Checkout.stories.tsx"), "").unwrap();
        let components = scan_repository_components(repo.path()).unwrap();
        assert_eq!(components.len(), 2);
        let checkout = &components[0];
        assert_eq!(checkout.props.len(), 3);
        assert_eq!(checkout.props[2].options, ["pay", "cancel"]);
        assert!(checkout.props[0].required && !checkout.props[1].required);
        assert_eq!(components[1].props.len(), 3);
        assert_eq!(components[1].props[1].prop_type, "number");
        assert!(checkout.storybook_id.is_none());
        let index = serde_json::json!({"v":5,"entries":{
            "store--docs":{"type":"docs","componentPath":"./src/Checkout.tsx"},
            "store--pay":{"type":"story","title":"Store/Pay","importPath":"./src/Checkout.stories.tsx","componentPath":"./src/Checkout.tsx"},
            "other--default":{"type":"story","title":"Other/Checkout"}
        }});
        let stories = parse_storybook_index_json(&index, "http://localhost:6006").unwrap();
        assert_eq!(match_story(checkout, &stories).unwrap().id, "store--pay");
        let legacy = serde_json::json!({"stories":{
            "shop--checkout":{"title":"Store/Checkout","name":"Pay"}
        }});
        let stories = parse_storybook_index_json(&legacy, "http://localhost:6006").unwrap();
        assert_eq!(
            match_story(checkout, &stories).unwrap().id,
            "shop--checkout"
        );
        assert!(match_story(&components[1], &stories).is_none());
    }

    #[test]
    fn scans_generic_props_interface_and_inline_destructured_props() {
        let repo = tempfile::tempdir().unwrap();
        let src = repo.path().join("src/components/landing");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(
            src.join("TextLayer.tsx"),
            r#"
            interface Props {
                text: string;
                x: number;
                y?: number;
            }
            export function TextLayer({ text, x, y }: Props) { return null; }
            "#,
        )
        .unwrap();
        std::fs::write(
            src.join("StatsSection.tsx"),
            r#"
            export function StatsSection({ title, compact }: { title: string; compact?: boolean }) {
                return null;
            }
            "#,
        )
        .unwrap();

        let components = scan_repository_components(repo.path()).unwrap();
        let text_layer = components.iter().find(|c| c.name == "TextLayer").unwrap();
        assert_eq!(text_layer.props.len(), 3);
        assert_eq!(text_layer.props[0].name, "text");
        assert!(text_layer.props[0].required);
        assert_eq!(text_layer.props[1].prop_type, "number");
        assert!(!text_layer.props[2].required);

        let stats = components.iter().find(|c| c.name == "StatsSection").unwrap();
        assert_eq!(stats.props.len(), 2);
        assert_eq!(stats.props[0].name, "title");
        assert_eq!(stats.props[1].prop_type, "boolean");
    }
}
