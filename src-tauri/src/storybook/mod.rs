//! Local React component catalog and static TSX discovery.

pub mod preview;

use crate::acp::files::scoped_entry;
use crate::error::{AppError, AppResult};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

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
    pub source_preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentCatalog {
    pub local_components: Vec<ScannedComponent>,
}

impl Default for ComponentCatalog {
    fn default() -> Self {
        Self::sample_workbench_catalog()
    }
}

impl ComponentCatalog {
    /// Built-in starter Design System component specs for immediate interactive Workbench preview.
    pub fn sample_workbench_catalog() -> Self {
        Self {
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

/// Scan a local React + TypeScript repository to discover components and props.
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

        if rel.ends_with(".tsx")
            && !rel.ends_with(".stories.tsx")
            && !rel.ends_with(".test.tsx")
            && !rel.ends_with(".spec.tsx")
            && !rel.ends_with(".d.ts")
        {
            candidate_files.push((path.to_path_buf(), rel));
        }
    }

    let mut components = Vec::new();

    for (abs_path, rel_path) in candidate_files.into_iter().take(250) {
        let Ok(source) = scoped_entry(repo_dir, &rel_path) else {
            continue;
        };
        let Ok(content) = std::fs::read_to_string(source) else {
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
                    .map(|cache| cache.get_or_init(|| package_exports(repo_dir, dir).unwrap_or_default()))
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
            components.push(ScannedComponent {
                id: format!("repo-{}-{}", comp_name.to_lowercase(), components.len()),
                name: comp_name,
                file_path: rel_path.clone(),
                import_path: import_path.clone(),
                export_type,
                description: extract_leading_jsdoc(&content),
                props,
                source_preview: preview.clone(),
            });
        }
    }

    components.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(components)
}

/// Match only explicit source files. Never open export targets or infer that a
/// compiled file, barrel re-export or pattern refers to a particular component.
fn package_exports(repo_dir: &Path, dir: &Path) -> Option<HashMap<PathBuf, String>> {
    let relative = dir.strip_prefix(repo_dir).ok()?.join("package.json");
    let path = scoped_entry(repo_dir, relative.to_str()?).ok()?;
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
    fn extracts_export_props_and_skips_stories() {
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
        std::fs::write(src.join("Checkout.stories.tsx"), "export const Story = () => null;").unwrap();
        let components = scan_repository_components(repo.path()).unwrap();
        assert_eq!(components.len(), 2);
        let checkout = &components[0];
        assert_eq!(checkout.props.len(), 3);
        assert_eq!(checkout.props[2].options, ["pay", "cancel"]);
        assert!(checkout.props[0].required && !checkout.props[1].required);
        assert_eq!(components[1].props.len(), 3);
        assert_eq!(components[1].props[1].prop_type, "number");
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
