//! Live Variable Modes engine (`Dark` / `Light` / `Banco Laranja` / `White-Label` / `.fig` Collections) — M6.
//!
//! Switching a Frame or Page's active mode dynamically resolves every `boundVariable` color
//! across its entire subtree in 1 atomic, Undoable transaction!

use crate::editor::ops::{find_node_mut, parse_hex_color};
use crate::error::{AppError, AppResult};
use crate::figma::parser::{FigNode, ParsedFigDocument, RgbaColor, VariableMode};
use std::collections::HashMap;

/// Built-in semantic theme mode palettes used alongside any `.fig`-native `VariableCollection` modes.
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
            mode_id: "banco-laranja".into(),
            name: "Banco Laranja".into(),
        },
        VariableMode {
            mode_id: "white-label".into(),
            name: "White-Label".into(),
        },
    ]
}

fn resolve_semantic_mode_hex(mode_id: &str, token_name: &str) -> Option<&'static str> {
    let norm = token_name.to_lowercase();
    let m = mode_id.to_lowercase();

    match m.as_str() {
        "light" => {
            if norm.contains("surface/canvas") || norm.contains("bg/canvas") || norm.contains("background") {
                Some("#F8FAFC")
            } else if norm.contains("surface/card") || norm.contains("surface") || norm.contains("card") {
                Some("#FFFFFF")
            } else if norm.contains("text/primary") || norm.contains("foreground") {
                Some("#0F172A")
            } else if norm.contains("text/muted") || norm.contains("muted") {
                Some("#475569")
            } else if norm.contains("brand/primary") || norm.contains("primary") {
                Some("#4F46E5")
            } else if norm.contains("success") {
                Some("#16A34A")
            } else if norm.contains("border") {
                Some("#CBD5E1")
            } else {
                None
            }
        }
        "banco-laranja" => {
            if norm.contains("surface/canvas") || norm.contains("bg/canvas") || norm.contains("background") {
                Some("#FAF7F4")
            } else if norm.contains("surface/card") || norm.contains("surface") || norm.contains("card") {
                Some("#FFFFFF")
            } else if norm.contains("text/primary") || norm.contains("foreground") {
                Some("#1C1917")
            } else if norm.contains("text/muted") || norm.contains("muted") {
                Some("#57534E")
            } else if norm.contains("brand/primary") || norm.contains("primary") || norm.contains("orange") {
                Some("#EC7000")
            } else if norm.contains("success") {
                Some("#15803D")
            } else {
                None
            }
        }
        "white-label" => {
            if norm.contains("surface/canvas") || norm.contains("background") {
                Some("#F4F6F9")
            } else if norm.contains("surface/card") || norm.contains("surface") || norm.contains("card") {
                Some("#FFFFFF")
            } else if norm.contains("text/primary") || norm.contains("foreground") {
                Some("#111827")
            } else if norm.contains("text/muted") || norm.contains("muted") {
                Some("#6B7280")
            } else if norm.contains("brand/primary") || norm.contains("primary") {
                Some("#0EA5E9")
            } else if norm.contains("success") {
                Some("#059669")
            } else {
                None
            }
        }
        // "dark" / default
        _ => {
            if norm.contains("surface/canvas") || norm.contains("background") {
                Some("#0F1118")
            } else if norm.contains("surface/card") || norm.contains("surface") || norm.contains("card") {
                Some("#191C27")
            } else if norm.contains("text/primary") || norm.contains("foreground") {
                Some("#F3F5FA")
            } else if norm.contains("text/muted") || norm.contains("muted") {
                Some("#94A3B8")
            } else if norm.contains("brand/primary") || norm.contains("primary") {
                Some("#6366F1")
            } else if norm.contains("success") {
                Some("#22C55E")
            } else {
                None
            }
        }
    }
}

/// Apply `mode_id` to `node_id` and every descendant inside `doc`, updating all variable-bound
/// fills/strokes live while preserving original paint alpha for translucent badges/overlays!
pub fn apply_variable_mode_to_node(
    documents: &[ParsedFigDocument],
    doc: &mut ParsedFigDocument,
    node_id: &str,
    mode_id: &str,
) -> AppResult<Vec<String>> {
    // Build lookup of `.fig` native variable mode values across all loaded documents
    let mut var_mode_lookup: HashMap<String, RgbaColor> = HashMap::new();
    for d in documents {
        for v in &d.variables {
            if let Some(val) = v.mode_values.get(mode_id) {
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
        mutated: &mut Vec<String>,
    ) {
        let mut changed = false;
        for paint in &mut node.fills {
            if let Some(ref token_name) = paint.bound_variable {
                let resolved = var_lookup
                    .get(&token_name.to_lowercase())
                    .cloned()
                    .or_else(|| {
                        resolve_semantic_mode_hex(mode_id, token_name).and_then(parse_hex_color)
                    });
                if let Some(mut next_c) = resolved {
                    // Preserve original alpha for subtle tinted surfaces like status badges (a < 0.9)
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
                    .or_else(|| {
                        resolve_semantic_mode_hex(mode_id, token_name).and_then(parse_hex_color)
                    });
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
            walk(ch, mode_id, var_lookup, mutated);
        }
    }

    walk(root, mode_id, &var_mode_lookup, &mut mutated);
    Ok(mutated)
}
