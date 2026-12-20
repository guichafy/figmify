//! Orthogonal Variable Modes engine (`Dark` / `Light` / `High Contrast` + `.fig` native Collections).
//!
//! Architectural boundary (zero conflict with TopBar Active Design System):
//! - **Active Design System (TopBar)** owns brand identity (`brandColor`), stack, components,
//!   and semantic `referenceTokens` (e.g. Banco Laranja `#EC7000`, Material 3 `#6750A4`, Cupertino `#007AFF`).
//! - **Variable Modes (Canvas / Frame)** own orthogonal appearance/context modes *within* the active DS
//!   (`dark`, `light`, `high-contrast`, or any native `VariableCollection` modes imported from a `.fig` file).

use crate::design_systems::DesignSystemProfile;
use crate::editor::ops::{find_node_mut, parse_hex_color};
use crate::error::{AppError, AppResult};
use crate::figma::parser::{FigNode, ParsedFigDocument, RgbaColor, VariableMode};
use std::collections::HashMap;

/// Orthogonal appearance modes that apply cleanly inside ANY active Design System.
pub fn builtin_theme_modes() -> Vec<VariableMode> {
    vec![
        VariableMode {
            mode_id: "dark".into(),
            name: "Dark".into(),
        },
        VariableMode {
            mode_id: "light".into(),
            name: "Light".into(),
        },
        VariableMode {
            mode_id: "high-contrast".into(),
            name: "High Contrast".into(),
        },
    ]
}

fn resolve_ds_aware_mode_color(
    mode_id: &str,
    token_name: &str,
    active_ds: Option<&DesignSystemProfile>,
) -> Option<RgbaColor> {
    let norm = token_name.to_lowercase();
    let mode = mode_id.to_lowercase();
    let ds_id = active_ds.map(|d| d.id.as_str()).unwrap_or("");
    let ds_brand = active_ds
        .map(|d| d.brand_color.as_str())
        .unwrap_or("#6366F1");

    // 1. Primary / Brand tokens ALWAYS derive from the Active Design System's brand identity!
    if norm.contains("brand/primary")
        || norm.contains("color/primary")
        || norm == "primary"
        || norm.contains("accent")
    {
        if mode == "dark" && ds_id == "material-design-3" {
            return parse_hex_color("#D0BCFF");
        }
        if mode == "dark" && ds_id == "cupertino-ui" {
            return parse_hex_color("#0A84FF");
        }
        return parse_hex_color(ds_brand);
    }

    // 2. Check if the Active Design System defines an explicit reference token with matching name
    if let Some(ds) = active_ds {
        if mode == "light" || mode == "dark" {
            if let Some(ref_tk) = ds.reference_tokens.iter().find(|t| {
                t.token_type == "color"
                    && (t.name.eq_ignore_ascii_case(token_name)
                        || t.name.to_lowercase().ends_with(&format!("/{}", norm)))
            }) {
                // Only use raw reference token directly for brand/status tokens; surface/text adapt to Light/Dark
                if !norm.contains("surface") && !norm.contains("background") && !norm.contains("text")
                {
                    if let Some(c) = parse_hex_color(&ref_tk.value) {
                        return Some(c);
                    }
                }
            }
        }
    }

    // 3. Orthogonal Surface / Text / Border / Status resolution tailored per active DS & Mode
    let hex = match mode.as_str() {
        "light" => {
            if norm.contains("surface/canvas") || norm.contains("bg/canvas") || norm.contains("background") {
                match ds_id {
                    "banco-laranja" => "#FAF7F4",
                    "material-design-3" => "#FEF7FF",
                    "cupertino-ui" => "#F5F5F7",
                    _ => "#F8FAFC",
                }
            } else if norm.contains("surface/card") || norm.contains("surface") || norm.contains("card") {
                match ds_id {
                    "material-design-3" => "#F3EDF7",
                    _ => "#FFFFFF",
                }
            } else if norm.contains("text/primary") || norm.contains("foreground") {
                match ds_id {
                    "banco-laranja" => "#1C1917",
                    "material-design-3" => "#1D1B20",
                    _ => "#0F172A",
                }
            } else if norm.contains("text/muted") || norm.contains("muted") {
                match ds_id {
                    "banco-laranja" => "#57534E",
                    "material-design-3" => "#49454F",
                    _ => "#475569",
                }
            } else if norm.contains("success") {
                "#16A34A"
            } else if norm.contains("border") {
                "#CBD5E1"
            } else {
                return None;
            }
        }
        "high-contrast" => {
            if norm.contains("surface/canvas") || norm.contains("bg/canvas") || norm.contains("background") {
                "#000000"
            } else if norm.contains("surface/card") || norm.contains("surface") || norm.contains("card") {
                "#0A0A0A"
            } else if norm.contains("text/primary") || norm.contains("foreground") {
                "#FFFFFF"
            } else if norm.contains("text/muted") || norm.contains("muted") {
                "#E2E8F0"
            } else if norm.contains("success") {
                "#4ADE80"
            } else if norm.contains("border") {
                "#FFFFFF"
            } else {
                return None;
            }
        }
        // "dark" (default)
        _ => {
            if norm.contains("surface/canvas") || norm.contains("bg/canvas") || norm.contains("background") {
                match ds_id {
                    "banco-laranja" => "#141210",
                    "material-design-3" => "#141218",
                    "cupertino-ui" => "#000000",
                    _ => "#0F1118",
                }
            } else if norm.contains("surface/card") || norm.contains("surface") || norm.contains("card") {
                match ds_id {
                    "banco-laranja" => "#1F1B18",
                    "material-design-3" => "#211F26",
                    "cupertino-ui" => "#1C1C1E",
                    _ => "#191C27",
                }
            } else if norm.contains("text/primary") || norm.contains("foreground") {
                "#F3F5FA"
            } else if norm.contains("text/muted") || norm.contains("muted") {
                "#94A3B8"
            } else if norm.contains("success") {
                "#22C55E"
            } else if norm.contains("border") {
                "#2E3548"
            } else {
                return None;
            }
        }
    };

    parse_hex_color(hex)
}

/// Apply `mode_id` to `node_id` and every descendant inside `doc`, deriving brand/semantic
/// colors from `active_ds` + any `.fig`-native `VariableCollection` mode values.
pub fn apply_variable_mode_to_node(
    documents: &[ParsedFigDocument],
    doc: &mut ParsedFigDocument,
    node_id: &str,
    mode_id: &str,
    active_ds: Option<&DesignSystemProfile>,
) -> AppResult<Vec<String>> {
    // Build lookup of `.fig` native variable mode values across all loaded documents.
    // Supports both exact `mode_id` (e.g. "10:2") AND normalized mode name (e.g. "light" -> "Light" GUID).
    let norm_requested = mode_id.trim().to_lowercase().replace(' ', "-");
    let mut matching_mode_ids: Vec<String> = vec![mode_id.to_string()];
    for d in documents {
        for col in &d.variable_collections {
            for m in &col.modes {
                let norm_name = m.name.trim().to_lowercase().replace(' ', "-");
                if norm_name == norm_requested && !matching_mode_ids.contains(&m.mode_id) {
                    matching_mode_ids.push(m.mode_id.clone());
                }
            }
        }
    }

    let mut var_mode_lookup: HashMap<String, RgbaColor> = HashMap::new();
    for d in documents {
        for v in &d.variables {
            let found_val = matching_mode_ids
                .iter()
                .find_map(|mid| v.mode_values.get(mid));
            if let Some(val) = found_val {
                if let Some(hex) = val.as_str() {
                    if let Some(c) = parse_hex_color(hex) {
                        var_mode_lookup.insert(v.name.to_lowercase(), c);
                    }
                }
            }
        }
    }

    let root = find_node_mut(doc, node_id)
        .ok_or_else(|| AppError::NotFound(format!("Node '{}' not found", node_id)))?;
    root.active_mode_id = Some(mode_id.to_string());

    let mut mutated = vec![node_id.to_string()];

    fn walk(
        node: &mut FigNode,
        mode_id: &str,
        var_lookup: &HashMap<String, RgbaColor>,
        active_ds: Option<&DesignSystemProfile>,
        mutated: &mut Vec<String>,
    ) {
        let mut changed = false;
        for paint in &mut node.fills {
            if let Some(ref token_name) = paint.bound_variable {
                let resolved = var_lookup
                    .get(&token_name.to_lowercase())
                    .cloned()
                    .or_else(|| resolve_ds_aware_mode_color(mode_id, token_name, active_ds));
                if let Some(mut next_c) = resolved {
                    // Preserve original alpha for tinted overlays / status pills
                    if let Some(ref prev) = paint.color {
                        if prev.a < 0.95 {
                            next_c.a = prev.a;
                        }
                    }
                    paint.color = Some(next_c);
                    changed = true;
                }
            }
        }
        for paint in &mut node.strokes {
            if let Some(ref token_name) = paint.bound_variable {
                let resolved = var_lookup
                    .get(&token_name.to_lowercase())
                    .cloned()
                    .or_else(|| resolve_ds_aware_mode_color(mode_id, token_name, active_ds));
                if let Some(next_c) = resolved {
                    paint.color = Some(next_c);
                    changed = true;
                }
            }
        }
        if changed {
            mutated.push(node.id.clone());
        }
        for ch in &mut node.children {
            walk(ch, mode_id, var_lookup, active_ds, mutated);
        }
    }

    walk(root, mode_id, &var_mode_lookup, active_ds, &mut mutated);
    Ok(mutated)
}

/// Re-resolve frames that already have an explicit `active_mode_id` whenever the user switches
/// the Active Design System in the TopBar — keeps the Canvas consistent without dirtying unrelated frames.
pub fn refresh_active_modes_for_design_system(
    documents: &mut [ParsedFigDocument],
    active_ds: &DesignSystemProfile,
) {
    let docs_ro = documents.to_vec();
    for doc in documents.iter_mut() {
        let targets: Vec<(String, String)> = doc
            .pages
            .iter()
            .flat_map(|p| p.children.iter())
            .filter_map(|f| f.active_mode_id.as_ref().map(|m| (f.id.clone(), m.clone())))
            .collect();
        for (frame_id, mode_id) in targets {
            let _ = apply_variable_mode_to_node(&docs_ro, doc, &frame_id, &mode_id, Some(active_ds));
        }
    }
}
