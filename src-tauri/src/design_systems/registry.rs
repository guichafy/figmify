//! Official shadcn `components.json` detector and `registry.json` importer.
//!
//! Enables any shadcn-spec Design System, including private registries, to auto-populate its
//! component catalog, import aliases, and headless primitive engine (`radix-ui` vs `base-ui`).

use crate::acp::files::scoped_entry;
use crate::error::{AppError, AppResult};
use crate::storybook::ScannedComponent;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::Read;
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
    pub registries: Vec<String>,
    pub icon_library: Option<String>,
    pub base: Option<String>,
    pub rtl: Option<bool>,
    pub tsx: Option<bool>,
    pub rsc: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistryImportResult {
    pub imported_count: usize,
    pub detected_primitives: Option<String>,
    pub components: Vec<ScannedComponent>,
}

pub(super) const MAX_CONFIG_BYTES: u64 = 256 * 1024;
const MAX_INDEX_BYTES: usize = 8 * 1024 * 1024;
pub const DEFAULT_INDEX: &str = "https://ui.shadcn.com/r/styles/new-york-v4/registry.json";

pub(super) fn namespace(name: &str) -> bool {
    name.strip_prefix('@').is_some_and(|id| {
        (1..=80).contains(&id.len())
            && id.as_bytes()[0].is_ascii_alphanumeric()
            && id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    })
}

pub(super) fn read_config(repo: &Path) -> Option<Value> {
    let file = std::fs::File::open(scoped_entry(repo, "components.json").ok()?).ok()?;
    let mut raw = Vec::new();
    file.take(MAX_CONFIG_BYTES + 1).read_to_end(&mut raw).ok()?;
    if raw.len() as u64 > MAX_CONFIG_BYTES {
        return None;
    }
    let config: Value = serde_json::from_slice(&raw).ok()?;
    (config["aliases"].is_object()
        || config["tailwind"].is_object()
        || config["registries"].is_object())
    .then_some(config)
}

pub fn detect_shadcn_components_json(repo: &Path) -> Option<DetectedShadcnConfig> {
    read_config(repo).map(|val| project_config(&val))
}

// This projection crosses IPC, ACP and MCP. Never pass registry definitions or arbitrary fields.
pub(super) fn project_config(val: &Value) -> DetectedShadcnConfig {
    let field = |v: &Value| {
        v.as_str()
            .map(str::trim)
            .filter(|s| {
                !s.is_empty()
                    && s.len() <= 256
                    && !s.starts_with('/')
                    && !s.contains("..")
                    && s.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"@#./_-".contains(&c))
            })
            .map(str::to_owned)
    };
    let aliases = &val["aliases"];
    let ui_alias = field(&aliases["ui"])
        .or_else(|| {
            field(&aliases["components"]).map(|a| format!("{}/ui", a.trim_end_matches('/')))
        })
        .unwrap_or_else(|| "@/components/ui".into());
    let mut registries: Vec<_> = val["registries"]
        .as_object()
        .into_iter()
        .flat_map(|obj| obj.iter())
        .filter(|(k, v)| {
            namespace(k)
                && v.as_str()
                    .or_else(|| v["url"].as_str())
                    .is_some_and(|s| !s.is_empty())
        })
        .map(|(k, _)| k.clone())
        .collect();
    registries.sort();
    let style = field(&val["style"]);
    let base = field(&val["base"])
        .or_else(|| style.as_deref()?.split_once('-').map(|(b, _)| b.to_owned()))
        .filter(|b| matches!(b.as_str(), "base" | "radix" | "aria"));
    DetectedShadcnConfig {
        style,
        ui_alias,
        registries,
        base,
        utils_alias: field(&aliases["utils"]),
        tailwind_css: field(&val["tailwind"]["css"]),
        css_variables: val["tailwind"]["cssVariables"].as_bool(),
        icon_library: field(&val["iconLibrary"]),
        rtl: val["rtl"].as_bool(),
        tsx: val["tsx"].as_bool(),
        rsc: val["rsc"].as_bool(),
    }
}

// Only public addresses belong in the saved profile. An authenticated registry
// should be referenced by namespace from the project's components.json.
pub(super) fn profile_index(value: Option<String>) -> AppResult<Option<String>> {
    let Some(raw) = value else { return Ok(None) };
    let address = raw.trim();
    if address.is_empty() {
        return Ok(None);
    }
    if address.contains("://") {
        let valid = reqwest::Url::parse(address).is_ok_and(|url| {
            matches!(url.scheme(), "https" | "http")
                && url.username().is_empty()
                && url.password().is_none()
                && url.query().is_none()
                && url.fragment().is_none()
        });
        if !valid || address.contains(['{', '}', '$']) {
            return Err(AppError::InvalidInput(
                "Use o índice público sem parâmetros. Configure origens privadas em components.json.".into(),
            ));
        }
    }
    Ok(Some(address.to_owned()))
}

pub(super) async fn download(url: &str) -> AppResult<String> {
    let failed = |_| AppError::InvalidInput("Não foi possível baixar o índice do registry.".into());
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(12))
        .build()
        .map_err(failed)?;
    let mut response = client
        .get(url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(failed)?;
    if !response.status().is_success() {
        return Err(AppError::InvalidInput(format!(
            "O registry retornou HTTP {}.",
            response.status().as_u16()
        )));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        if bytes.len() + chunk.len() > MAX_INDEX_BYTES {
            return Err(AppError::InvalidInput(
                "Índice do registry maior que 8 MiB.".into(),
            ));
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes)
        .map_err(|_| AppError::InvalidInput("Índice inválido. Use JSON em UTF-8.".into()))
}

/// Fetch a shadcn `registry.json` from HTTP(S) URL, local file path, or raw JSON text.
pub async fn load_shadcn_registry_source(
    source: &str,
    repo: Option<&Path>,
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
        profile_index(Some(trimmed.to_owned()))?;
        download(trimmed).await?
    } else {
        let path = if Path::new(trimmed).is_absolute() {
            Path::new(trimmed).to_owned()
        } else {
            let root = repo.ok_or_else(|| {
                AppError::InvalidInput(
                    "Selecione um repositório para usar um caminho relativo.".into(),
                )
            })?;
            scoped_entry(root, trimmed).map_err(|_| {
                AppError::InvalidInput("Caminho do índice fora do repositório.".into())
            })?
        };
        tokio::task::spawn_blocking(move || -> AppResult<String> {
            if !path.is_file() {
                return Err(AppError::InvalidInput(
                    "Arquivo de registry não encontrado.".into(),
                ));
            }
            let mut body = String::new();
            std::fs::File::open(path)?
                .take(MAX_INDEX_BYTES as u64 + 1)
                .read_to_string(&mut body)?;
            Ok(body)
        })
        .await
        .map_err(|_| AppError::InvalidInput("Erro ao abrir o índice.".into()))??
    };
    if raw_json.len() > MAX_INDEX_BYTES {
        return Err(AppError::InvalidInput(
            "Índice do registry maior que 8 MiB.".into(),
        ));
    }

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

        // Blocks can span multiple files and are not importable UI exports.
        if !matches!(item_type, "registry:ui" | "registry:component")
            || raw_name.is_empty()
            || raw_name.len() > 128
            || !raw_name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
            || !raw_name.as_bytes()[0].is_ascii_alphabetic()
        {
            continue;
        }

        if let Some(deps) = item.get("dependencies").and_then(|v| v.as_array()) {
            for dep in deps.iter().filter_map(|d| d.as_str()) {
                if dep.contains("@base-ui") {
                    base_ui_hits += 1;
                } else if dep.contains("@radix-ui")
                    || dep == "radix-ui"
                    || dep.starts_with("radix-ui@")
                {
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

        components.push(ScannedComponent {
            id: format!("{}-reg-{}", profile_id, file_slug),
            name: pascal.clone(),
            file_path,
            import_path: import_path.clone(),
            export_type: "named".into(),
            description,
            props: Vec::new(),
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
        assert_eq!(
            res.components[0].import_path,
            "@/components/ui/segmented-control"
        );
    }
}
