//! W3C Design Tokens Community Group (DTCG) extractor, exporter (JSON / CSS / Tailwind v4),
//! and hardcoded-value Drift Detector.

use crate::figma::parser::{FigNode, ParsedFigDocument, RgbaColor};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DesignToken {
    pub id: String,
    pub name: String,
    pub css_var: String,
    pub collection: String,
    /// color | dimension | string | boolean | typography
    pub token_type: String,
    pub value: String,
    pub source_doc: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenDriftFinding {
    pub node_id: String,
    pub node_name: String,
    pub property: String,
    pub raw_value: String,
    pub suggested_token: Option<String>,
    pub suggested_value: Option<String>,
    pub severity: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenExportBundle {
    pub tokens: Vec<DesignToken>,
    pub dtcg_json: String,
    pub css_variables: String,
    pub tailwind_theme: String,
}

pub fn normalize_css_var(name: &str) -> String {
    let cleaned: String = name
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c
            } else {
                '-'
            }
        })
        .collect();
    let compact = cleaned
        .split('-')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    format!("--{}", compact)
}

/// Extract normalized Design Tokens across all loaded `.fig` documents.
pub fn extract_design_tokens(documents: &[ParsedFigDocument]) -> TokenExportBundle {
    extract_design_tokens_with_profile(documents, &[])
}

/// Extract Design Tokens combining active Design System reference tokens (prioritized)
/// with variables decoded from loaded `.fig` documents.
pub fn extract_design_tokens_with_profile(
    documents: &[ParsedFigDocument],
    profile_reference_tokens: &[DesignToken],
) -> TokenExportBundle {
    let mut tokens: Vec<DesignToken> = Vec::new();
    let mut seen_vars = std::collections::HashSet::new();

    for tok in profile_reference_tokens {
        if seen_vars.insert(tok.css_var.clone()) {
            tokens.push(tok.clone());
        }
    }

    for doc in documents {
        for var in &doc.variables {
            let css_var = normalize_css_var(&var.name);
            if !seen_vars.insert(css_var.clone()) {
                continue;
            }
            let (token_type, value) = match var.value_type.as_str() {
                "COLOR" => (
                    "color".to_string(),
                    var.value.as_str().unwrap_or("#000000").to_string(),
                ),
                "FLOAT" => {
                    let num = var.value.as_f64().unwrap_or(0.0);
                    ("dimension".to_string(), format!("{}px", trim_float(num)))
                }
                "BOOLEAN" => (
                    "boolean".to_string(),
                    var.value.as_bool().unwrap_or(false).to_string(),
                ),
                _ => (
                    "string".to_string(),
                    var.value
                        .as_str()
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| var.value.to_string()),
                ),
            };
            tokens.push(DesignToken {
                id: var.id.clone(),
                name: var.name.clone(),
                css_var,
                collection: var.collection_name.clone(),
                token_type,
                value,
                source_doc: doc.name.clone(),
            });
        }
    }

    let dtcg_json = build_dtcg_json(&tokens);
    let css_variables = build_css_variables(&tokens);
    let tailwind_theme = build_tailwind_v4_theme(&tokens);

    TokenExportBundle {
        tokens,
        dtcg_json,
        css_variables,
        tailwind_theme,
    }
}

fn trim_float(v: f64) -> String {
    if (v.fract()).abs() < 1e-4 {
        format!("{}", v.round() as i64)
    } else {
        format!("{:.2}", v)
    }
}

fn build_dtcg_json(tokens: &[DesignToken]) -> String {
    let mut root = Map::new();
    for tok in tokens {
        let segments: Vec<&str> = tok.name.split('/').filter(|s| !s.is_empty()).collect();
        if segments.is_empty() {
            continue;
        }
        insert_nested_token(&mut root, &segments, tok);
    }
    serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_else(|_| "{}".into())
}

fn insert_nested_token(map: &mut Map<String, Value>, path: &[&str], tok: &DesignToken) {
    if path.len() == 1 {
        map.insert(
            path[0].to_string(),
            json!({
                "$type": tok.token_type,
                "$value": tok.value,
                "$extensions": {
                    "dev.figforge": {
                        "cssVar": tok.css_var,
                        "collection": tok.collection,
                        "source": tok.source_doc
                    }
                }
            }),
        );
        return;
    }
    let entry = map
        .entry(path[0].to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if let Value::Object(child_map) = entry {
        insert_nested_token(child_map, &path[1..], tok);
    }
}

fn build_css_variables(tokens: &[DesignToken]) -> String {
    let mut lines = vec![
        "/* Generated by FigForge Studio — W3C Design Tokens */".to_string(),
        ":root {".to_string(),
    ];
    for tok in tokens {
        lines.push(format!("  {}: {};", tok.css_var, tok.value));
    }
    lines.push("}".to_string());
    lines.join("\n")
}

fn build_tailwind_v4_theme(tokens: &[DesignToken]) -> String {
    let mut lines = vec![
        "/* Generated by FigForge Studio — Tailwind CSS v4 @theme */".to_string(),
        "@theme {".to_string(),
    ];
    let mut grouped: BTreeMap<String, String> = BTreeMap::new();
    for tok in tokens {
        let tw_name = if tok.token_type == "color" && !tok.css_var.starts_with("--color-") {
            format!("--color-{}", tok.css_var.trim_start_matches("--"))
        } else {
            tok.css_var.clone()
        };
        grouped.insert(tw_name, tok.value.clone());
    }
    for (k, v) in grouped {
        lines.push(format!("  {}: {};", k, v));
    }
    lines.push("}".to_string());
    lines.join("\n")
}

/// Parse a `#RRGGBB` or `#RRGGBBAA` hex color string into `(r, g, b)` 0..255.
fn parse_hex_rgb(hex: &str) -> Option<(f64, f64, f64)> {
    let h = hex.trim_start_matches('#');
    if h.len() < 6 {
        return None;
    }
    let r = u8::from_str_radix(&h[0..2], 16).ok()? as f64;
    let g = u8::from_str_radix(&h[2..4], 16).ok()? as f64;
    let b = u8::from_str_radix(&h[4..6], 16).ok()? as f64;
    Some((r, g, b))
}

fn nearest_color_token(color: &RgbaColor, tokens: &[DesignToken]) -> Option<(String, String)> {
    let r1 = color.r * 255.0;
    let g1 = color.g * 255.0;
    let b1 = color.b * 255.0;
    let mut best: Option<(f64, &DesignToken)> = None;

    for tok in tokens.iter().filter(|t| t.token_type == "color") {
        if let Some((r2, g2, b2)) = parse_hex_rgb(&tok.value) {
            let dist = ((r1 - r2).powi(2) + (g1 - g2).powi(2) + (b1 - b2).powi(2)).sqrt();
            if best.map(|(d, _)| dist < d).unwrap_or(true) {
                best = Some((dist, tok));
            }
        }
    }

    best.filter(|(dist, _)| *dist < 140.0)
        .map(|(_, tok)| (tok.name.clone(), tok.value.clone()))
}

/// Walk a node subtree and detect hardcoded fills/strokes that are not bound to any Design Token.
pub fn detect_token_drift(
    node: &FigNode,
    tokens: &[DesignToken],
    findings: &mut Vec<TokenDriftFinding>,
    bound_count: &mut usize,
    hardcoded_count: &mut usize,
) {
    if !node.visible {
        return;
    }

    for fill in node.fills.iter().filter(|f| f.visible && f.paint_type == "SOLID") {
        if fill.bound_variable.is_some() {
            *bound_count += 1;
        } else if let Some(color) = &fill.color {
            *hardcoded_count += 1;
            let suggestion = nearest_color_token(color, tokens);
            findings.push(TokenDriftFinding {
                node_id: node.id.clone(),
                node_name: node.name.clone(),
                property: "fill".into(),
                raw_value: color.to_hex(),
                suggested_token: suggestion.as_ref().map(|(n, _)| n.clone()),
                suggested_value: suggestion.map(|(_, v)| v),
                severity: "warning".into(),
            });
        }
    }

    for stroke in node
        .strokes
        .iter()
        .filter(|s| s.visible && s.paint_type == "SOLID")
    {
        if stroke.bound_variable.is_some() {
            *bound_count += 1;
        } else if let Some(color) = &stroke.color {
            // Only flag prominent colored strokes (skip subtle dark structural dividers)
            let hex = color.to_hex();
            if color.r > 0.45 || color.g > 0.45 || color.b > 0.45 {
                *hardcoded_count += 1;
                let suggestion = nearest_color_token(color, tokens);
                findings.push(TokenDriftFinding {
                    node_id: node.id.clone(),
                    node_name: node.name.clone(),
                    property: "stroke".into(),
                    raw_value: hex,
                    suggested_token: suggestion.as_ref().map(|(n, _)| n.clone()),
                    suggested_value: suggestion.map(|(_, v)| v),
                    severity: "info".into(),
                });
            }
        }
    }

    for child in &node.children {
        detect_token_drift(child, tokens, findings, bound_count, hardcoded_count);
    }
}
