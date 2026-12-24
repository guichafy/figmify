//! Official shadcn `components.json` detector and `registry.json` importer.
//!
//! Enables any shadcn-spec Design System, including private registries, to auto-populate its
//! component catalog, import aliases, and headless primitive engine (`radix-ui` vs `base-ui`).

use crate::error::{AppError, AppResult};
use crate::storybook::{ComponentPropSpec, ScannedComponent};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedShadcnConfig {
    pub style: Option<String>,
    pub ui_alias: String,
    pub utils_alias: Option<String>,
    #[serde(default)]
    pub tailwind_css: Option<String>,
    #[serde(default)]
    pub css_variables: Option<bool>,
    pub registries: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryImportResult {
    pub imported_count: usize,
    pub detected_primitives: Option<String>,
    pub components: Vec<ScannedComponent>,
}

/// Inspect a repository directory for a standard shadcn `components.json`.
pub fn detect_shadcn_components_json(repo_dir: &Path) -> Option<DetectedShadcnConfig> {
    let path = repo_dir.join("components.json");
    if !path.is_file() {
        return None;
    }
    let raw = std::fs::read_to_string(&path).ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;

    let style = val
        .get("style")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let aliases = val.get("aliases");
    let ui_alias = aliases
        .and_then(|a| a.get("ui").or_else(|| a.get("components")))
        .and_then(|v| v.as_str())
        .unwrap_or("@/components/ui")
        .to_string();
    let utils_alias = aliases
        .and_then(|a| a.get("utils"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let tailwind = val.get("tailwind");
    let tailwind_css = tailwind
        .and_then(|t| t.get("css"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let css_variables = tailwind
        .and_then(|t| t.get("cssVariables"))
        .and_then(|v| v.as_bool());

    let mut registries = HashMap::new();
    if let Some(obj) = val.get("registries").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            if let Some(url) = v.as_str() {
                registries.insert(k.clone(), url.to_string());
            } else if let Some(url) = v.get("url").and_then(|u| u.as_str()) {
                registries.insert(k.clone(), url.to_string());
            }
        }
    }

    Some(DetectedShadcnConfig {
        style,
        ui_alias,
        utils_alias,
        tailwind_css,
        css_variables,
        registries,
    })
}

/// Fetch a shadcn `registry.json` from HTTP(S) URL, local file path, or raw JSON text.
pub async fn load_shadcn_registry_source(
    source: &str,
    profile_id: &str,
    package_scope: &str,
) -> AppResult<RegistryImportResult> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput(
            "Informe uma URL de registry.json, caminho de arquivo local ou JSON bruto.".into(),
        ));
    }

    let raw_json = if trimmed.starts_with('{') || trimmed.starts_with('[') {
        trimmed.to_string()
    } else if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .map_err(|e| AppError::Io(std::io::Error::other(e.to_string())))?;
        let resp = client
            .get(trimmed)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| {
                AppError::InvalidInput(format!("Falha ao baixar registry '{}': {}", trimmed, e))
            })?;
        if !resp.status().is_success() {
            return Err(AppError::InvalidInput(format!(
                "Registry retornou HTTP {} para '{}'",
                resp.status(),
                trimmed
            )));
        }
        resp.text()
            .await
            .map_err(|e| AppError::InvalidInput(format!("Erro lendo corpo do registry: {}", e)))?
    } else {
        let path = Path::new(trimmed);
        if !path.is_file() {
            return Err(AppError::NotFound(format!(
                "Arquivo de registry não encontrado: {}",
                trimmed
            )));
        }
        std::fs::read_to_string(path)?
    };

    parse_shadcn_registry_json(&raw_json, profile_id, package_scope)
}

/// Parse standard shadcn `registry.json` (`{ "items": [...] }`), array of items, or single item JSON.
pub fn parse_shadcn_registry_json(
    raw_json: &str,
    profile_id: &str,
    package_scope: &str,
) -> AppResult<RegistryImportResult> {
    let root: Value = serde_json::from_str(raw_json)?;
    let items: Vec<&Value> = if let Some(arr) = root.get("items").and_then(|v| v.as_array()) {
        arr.iter().collect()
    } else if let Some(arr) = root.as_array() {
        arr.iter().collect()
    } else if root.get("name").is_some() {
        vec![&root]
    } else {
        return Err(AppError::InvalidInput(
            "JSON não segue o formato shadcn registry.json (esperado campo 'items' ou array de itens).".into(),
        ));
    };

    let scope = package_scope.trim().trim_end_matches('/');
    let mut components = Vec::new();
    let mut base_ui_hits = 0usize;
    let mut radix_hits = 0usize;
    let mut aria_hits = 0usize;

    for item in items {
        let Some(raw_name) = item.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let item_type = item
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or("registry:ui");

        // Skip pure utility/hook/lib/theme entries
        if item_type.contains("lib")
            || item_type.contains("hook")
            || item_type.contains("style")
            || item_type.contains("theme")
        {
            continue;
        }

        if let Some(deps) = item.get("dependencies").and_then(|v| v.as_array()) {
            for dep in deps.iter().filter_map(|d| d.as_str()) {
                if dep.contains("@base-ui") {
                    base_ui_hits += 1;
                } else if dep.contains("@radix-ui") {
                    radix_hits += 1;
                } else if dep.contains("react-aria") {
                    aria_hits += 1;
                }
            }
        }

        let pascal = kebab_to_pascal(raw_name);
        let file_slug = raw_name.to_lowercase();
        let file_path = item
            .get("files")
            .and_then(|f| f.as_array())
            .and_then(|a| a.first())
            .and_then(|first| {
                first
                    .as_str()
                    .or_else(|| first.get("target").and_then(|v| v.as_str()))
                    .or_else(|| first.get("path").and_then(|v| v.as_str()))
            })
            .map(|s| s.to_string())
            .unwrap_or_else(|| format!("src/components/ui/{}.tsx", file_slug));

        let import_path = if scope.is_empty() {
            format!("@/components/ui/{}", file_slug)
        } else {
            format!("{}/{}", scope, file_slug)
        };

        let description = item
            .get("description")
            .or_else(|| item.get("title"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());

        let props = vec![
            ComponentPropSpec {
                name: "variant".into(),
                prop_type: "'default' | 'secondary' | 'outline'".into(),
                required: false,
                options: vec!["default".into(), "secondary".into(), "outline".into()],
                default_value: Some("default".into()),
            },
            ComponentPropSpec {
                name: "children".into(),
                prop_type: "ReactNode".into(),
                required: false,
                options: vec![],
                default_value: Some(pascal.clone()),
            },
        ];

        components.push(ScannedComponent {
            id: format!("{}-reg-{}", profile_id, file_slug),
            name: pascal.clone(),
            file_path,
            import_path: import_path.clone(),
            export_type: "named".into(),
            description,
            props,
            story_file: None,
            storybook_id: None,
            source_preview: format!(
                "// Imported from shadcn registry ({})\nimport {{ {} }} from '{}';",
                item_type, pascal, import_path
            ),
        });
    }

    let detected_primitives = if base_ui_hits > 0 && base_ui_hits >= radix_hits {
        Some("base-ui".to_string())
    } else if radix_hits > 0 {
        Some("radix-ui".to_string())
    } else if aria_hits > 0 {
        Some("react-aria".to_string())
    } else {
        None
    };

    Ok(RegistryImportResult {
        imported_count: components.len(),
        detected_primitives,
        components,
    })
}

fn kebab_to_pascal(s: &str) -> String {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_shadcn_registry_detects_base_ui_primitives() {
        let sample = r#"{
            "$schema": "https://ui.shadcn.com/schema/registry.json",
            "name": "cupertino-ui",
            "items": [
                {
                    "name": "segmented-control",
                    "type": "registry:ui",
                    "title": "Segmented Control",
                    "description": "macOS style segmented control",
                    "dependencies": ["@base-ui-components/react"]
                },
                {
                    "name": "window-frame",
                    "type": "registry:component",
                    "description": "Draggable macOS desktop window",
                    "dependencies": ["@base-ui-components/react"]
                },
                {
                    "name": "utils",
                    "type": "registry:lib"
                }
            ]
        }"#;

        let res = parse_shadcn_registry_json(sample, "cupertino-ui", "@/components/ui").unwrap();
        assert_eq!(res.imported_count, 2);
        assert_eq!(res.detected_primitives.as_deref(), Some("base-ui"));
        assert_eq!(res.components[0].name, "SegmentedControl");
        assert_eq!(res.components[0].import_path, "@/components/ui/segmented-control");
    }
}
