use super::*;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InspectedElementRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InspectedElementStyles {
    pub display: Option<String>,
    pub position: Option<String>,
    pub color: Option<String>,
    pub background_color: Option<String>,
    pub font_family: Option<String>,
    pub font_size: Option<String>,
    pub font_weight: Option<String>,
    pub line_height: Option<String>,
    pub padding: Option<String>,
    pub margin: Option<String>,
    pub gap: Option<String>,
    pub border_radius: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InspectedElement {
    pub tag: String,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub selector: String,
    pub role: Option<String>,
    pub aria_label: Option<String>,
    pub test_id: Option<String>,
    pub text_preview: Option<String>,
    pub component_name: Option<String>,
    pub component_stack: Vec<String>,
    pub source_location: Option<String>,
    pub rect: InspectedElementRect,
    pub styles: InspectedElementStyles,
    pub ancestor_depth: u32,
    pub has_parent: bool,
    pub page_url: String,
}

pub(crate) fn validate_inspect_point(x: f64, y: f64) -> AppResult<(f64, f64)> {
    if !x.is_finite() || !y.is_finite() || x < 0.0 || y < 0.0 || x > 3840.0 || y > 2160.0 {
        return Err(invalid("Coordenadas de inspeção fora da página."));
    }
    Ok((x, y))
}

/// Normalizes React `_debugSource` file locations to repo-relative paths and
/// strips absolute host prefixes when outside the workspace.
pub(crate) fn sanitize_source_location(
    raw: Option<&str>,
    repo_root: Option<&Path>,
) -> Option<String> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }

    // Split optional trailing `:line` (and optional `:column`) before inspecting path.
    let (path_part, suffix) = split_line_suffix(raw);
    let cleaned_path = path_part
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim()
        .trim_start_matches("file://");
    if cleaned_path.is_empty() {
        return None;
    }

    let normalized = Path::new(cleaned_path);
    let display = if let Some(root) = repo_root {
        if let Ok(rel) = normalized.strip_prefix(root) {
            rel.to_string_lossy().replace('\\', "/")
        } else if normalized.is_absolute() {
            normalized
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())?
        } else {
            cleaned_path.replace('\\', "/")
        }
    } else if normalized.is_absolute() {
        normalized
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())?
    } else {
        cleaned_path.replace('\\', "/")
    };

    if display.is_empty()
        || display.contains("..")
        || display.contains(':')
        || display.chars().any(char::is_control)
    {
        return None;
    }
    if let Some(repo) = repo_root {
        crate::acp::files::scoped_entry(repo, &display).ok()?;
    }
    Some(match suffix {
        Some(line) => format!("{display}:{line}"),
        None => display,
    })
}

fn split_line_suffix(raw: &str) -> (&str, Option<&str>) {
    let Some((prefix, last)) = raw.rsplit_once(':') else {
        return (raw, None);
    };
    if !last.is_empty() && last.chars().all(|c| c.is_ascii_digit()) {
        if let Some((file_only, maybe_line)) = prefix.rsplit_once(':') {
            if !maybe_line.is_empty() && maybe_line.chars().all(|c| c.is_ascii_digit()) {
                return (file_only, Some(&raw[file_only.len() + 1..]));
            }
        }
        return (prefix, Some(last));
    }
    (raw, None)
}

impl Browser {
    /// Inspects the DOM element and optional React component metadata at `(x, y)`
    /// without mutating the page or dispatching pointer events.
    pub async fn inspect_element(
        &mut self,
        x: f64,
        y: f64,
        ancestor_depth: u32,
        repo_root: Option<&Path>,
    ) -> AppResult<Option<InspectedElement>> {
        let (x, y) = validate_inspect_point(x, y)?;
        let depth = ancestor_depth.min(32);

        timeout(Duration::from_secs(4), async {
            let tree = self.call("Page.getFrameTree", json!({})).await?;
            let url = tree["frameTree"]["frame"]["url"]
                .as_str()
                .ok_or_else(disconnected)?;
            let mut validated_url = local_url(url, self.port)?;
            validated_url.set_query(None);
            validated_url.set_fragment(None);
            let expression = format!("({})({x}, {y}, {depth})", include_str!("inspect.js"));
            let evaluated = self
                .call(
                    "Runtime.evaluate",
                    json!({
                        "expression": expression,
                        "returnByValue": true,
                        "silent": true
                    }),
                )
                .await?;
            if evaluated["exceptionDetails"].is_object() {
                return Err(invalid(
                    "Não foi possível inspecionar o elemento nesta página.",
                ));
            }
            let value = &evaluated["result"]["value"];
            if value.is_null() {
                return Ok(None);
            }
            let mut element: InspectedElement = serde_json::from_value(value.clone())
                .map_err(|_| invalid("Não foi possível ler os dados do elemento selecionado."))?;
            element.source_location =
                sanitize_source_location(element.source_location.as_deref(), repo_root);
            element.page_url = validated_url.into();
            Ok(Some(element))
        })
        .await
        .map_err(|_| invalid("O Chrome demorou a inspecionar o elemento na página."))?
    }
}

impl Browser {
    pub(super) async fn freeze_picker(&mut self, enabled: bool) -> AppResult<()> {
        let tree = self.call("Page.getFrameTree", json!({})).await?;
        let frame = &tree["frameTree"]["frame"];
        local_url(frame["url"].as_str().ok_or_else(disconnected)?, self.port)?;
        let world = self
            .call(
                "Page.createIsolatedWorld",
                json!({"frameId":frame["id"],"worldName":"figmify-picker"}),
            )
            .await?;
        let expression = format!("({})({enabled})", include_str!("freeze.js"));
        let result = self
            .call(
                "Runtime.evaluate",
                json!({
                    "expression":expression, "silent":true, "contextId":world["executionContextId"]
                }),
            )
            .await?;
        if result["exceptionDetails"].is_object() {
            return Err(invalid(
                "Não foi possível congelar as animações desta página.",
            ));
        }
        Ok(())
    }
}
