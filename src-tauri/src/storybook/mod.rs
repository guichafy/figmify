//! Hybrid Storybook & Lightweight Component Workbench engine.
//!
//! - Mode A: Connect to an existing Storybook dev server or static build (`index.json` / `stories.json`).
//! - Mode B: Scan any React + TypeScript repository directly (extracting exported components,
//!   TypeScript props/union variants, JSDoc descriptions, and `.stories.tsx` files) to power
//!   FigForge's built-in Component Workbench when no Storybook is configured.

use crate::error::{AppError, AppResult};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorybookStoryEntry {
    pub id: String,
    pub title: String,
    pub name: String,
    pub entry_type: String,
    pub import_path: Option<String>,
    pub tags: Vec<String>,
    pub iframe_url: String,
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

/// Connect to a live Storybook server (e.g. `http://localhost:6006`) by fetching `index.json` or `stories.json`.
pub async fn fetch_storybook_index(base_url: &str) -> AppResult<Vec<StorybookStoryEntry>> {
    let trimmed = base_url.trim().trim_end_matches('/');
    if !trimmed.starts_with("http://") && !trimmed.starts_with("https://") {
        return Err(AppError::Storybook(
            "Storybook URL must start with http:// or https://".into(),
        ));
    }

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
            "Could not fetch index.json or stories.json from {}. Make sure Storybook is running.",
            trimmed
        ))
    })?;

    parse_storybook_index_json(&root, trimmed)
}

/// Parse Storybook `index.json` (v7/v8) or `stories.json` (v6) from JSON.
pub fn parse_storybook_index_json(root: &Value, base_url: &str) -> AppResult<Vec<StorybookStoryEntry>> {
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

        let view_mode = if entry_type == "docs" { "docs" } else { "story" };
        let iframe_url = format!("{}/iframe.html?id={}&viewMode={}", base_url, id, view_mode);

        stories.push(StorybookStoryEntry {
            id: id.clone(),
            title,
            name,
            entry_type,
            import_path,
            tags,
            iframe_url,
        });
    }

    stories.sort_by(|a, b| a.title.cmp(&b.title).then_with(|| a.name.cmp(&b.name)));
    Ok(stories)
}

/// Scan a local React + TypeScript repository to discover components, props, and story files.
pub fn scan_repository_components(repo_dir: &Path) -> AppResult<Vec<ScannedComponent>> {
    if !repo_dir.exists() || !repo_dir.is_dir() {
        return Err(AppError::NotFound(format!(
            "Repository path does not exist: {}",
            repo_dir.display()
        )));
    }

    let fn_re = Regex::new(
        r"(?m)export\s+(default\s+)?(?:function|const)\s+([A-Z][A-Za-z0-9_]*)\b",
    )
    .unwrap();
    let iface_re = Regex::new(
        r"(?s)(?:export\s+)?(?:interface|type)\s+([A-Z][A-Za-z0-9_]*Props)\s*(?:=\s*)?\{([^}]*)\}",
    )
    .unwrap();
    let prop_line_re = Regex::new(
        r"(?m)^\s*([a-zA-Z_][a-zA-Z0-9_]*)(\?)?\s*:\s*([^;\n]+)",
    )
    .unwrap();
    let union_lit_re = Regex::new(r#"['"]([^'"]+)['"]"#).unwrap();

    // First collect story files so we can associate them with components
    let mut story_files: HashMap<String, String> = HashMap::new();
    let mut candidate_files = Vec::new();

    for entry in WalkDir::new(repo_dir)
        .max_depth(8)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            !matches!(
                name.as_ref(),
                "node_modules" | ".git" | "dist" | "build" | "target" | ".next" | "coverage"
            )
        })
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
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

        // Parse any `*Props` interfaces in this file
        let mut props_by_name: HashMap<String, Vec<ComponentPropSpec>> = HashMap::new();
        for cap in iface_re.captures_iter(&content) {
            let props_type_name = cap[1].to_string();
            let body = &cap[2];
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
            props_by_name.insert(props_type_name, specs);
        }

        let import_path = derive_import_path(&rel_path);
        let preview: String = content.lines().take(28).collect::<Vec<_>>().join("\n");

        for cap in fn_re.captures_iter(&content) {
            let export_type = if cap.get(1).is_some() {
                "default".to_string()
            } else {
                "named".to_string()
            };
            let comp_name = cap[2].to_string();
            if comp_name.ends_with("Props") || comp_name.ends_with("Context") {
                continue;
            }
            let props_key = format!("{}Props", comp_name);
            let props = props_by_name.remove(&props_key).unwrap_or_default();
            let story_file = story_files.get(&comp_name.to_lowercase()).cloned();
            let storybook_id = story_file
                .as_ref()
                .map(|_| format!("components-{}--default", comp_name.to_lowercase()));

            components.push(ScannedComponent {
                id: format!("repo-{}-{}", comp_name.to_lowercase(), components.len()),
                name: comp_name,
                file_path: rel_path.clone(),
                import_path: import_path.clone(),
                export_type,
                description: extract_leading_jsdoc(&content),
                props,
                story_file,
                storybook_id,
                source_preview: preview.clone(),
            });
        }
    }

    components.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(components)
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
