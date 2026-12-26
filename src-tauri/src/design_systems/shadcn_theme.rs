//! Dynamic theming engine for shadcn/ui:
//! - Safe offline parser for `tweakcn` / shadcn CSS (`:root`, `.dark`, `@theme inline`) with OKLCH/HSL/RGB/HEX
//! - Offline presets & URL/flag parser for `shadcn/ui Create` (8 styles, 5 base colors, 10 accents)
//! - WCAG contrast preview warnings & Radix vs Base UI mismatch guardrail
//! - Undoable Canvas variable update + explicit 1:1 Code sync (`theme.css`, `index.html`, `components.json`)

use crate::acp::files::{scoped_entry, write_scoped_file};
use crate::editor::library::execute_in_workspace;
use crate::editor::ops::{EditorOp, VariableUpdate};
use crate::editor::TransactionRequest;
use crate::error::{AppError, AppResult};
use crate::figma::parser::{DocumentRole, VariableCollection, VariableMode};
use crate::figma::shadcn_kit::{
    shadcn_style_values, SHADCN_STYLES, SHADCN_STYLE_COLLECTION_ID, SHADCN_THEME_COLLECTION_ID,
    SHADCN_THEME_DARK_MODE_ID, SHADCN_THEME_LIGHT_MODE_ID,
};
use crate::figma::tokens::DesignToken;
use crate::workspace::web_app::color::{Color, WHITE};
use crate::workspace::web_app::scheme::SHADCN_SEMANTIC_DEFAULTS;
use crate::workspace::WorkspaceState;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

mod studio;

const MAX_CSS_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShadcnThemeInput {
    pub css: Option<String>,
    pub font: Option<String>,
    pub shadow: Option<u8>,
    pub preset_text: Option<String>,
    pub style: Option<String>,
    pub base_color: Option<String>,
    pub accent_theme: Option<String>,
    pub radius: Option<String>,
    pub icon_library: Option<String>,
    pub base: Option<String>,
    pub active_color_mode: Option<String>,
    #[serde(default)]
    pub sync_to_code: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShadcnThemePreview {
    pub style: String,
    pub icon_library: Option<String>,
    pub base: Option<String>,
    pub radius: Option<String>,
    pub light_tokens: BTreeMap<String, String>,
    pub dark_tokens: BTreeMap<String, String>,
    pub style_tokens: BTreeMap<String, String>,
    pub light_css: BTreeMap<String, String>,
    pub dark_css: BTreeMap<String, String>,
    pub changes: Vec<studio::ThemeChange>,
    pub contrast_warnings: Vec<String>,
    pub base_mismatch_warning: Option<String>,
    pub ignored_tokens: Vec<String>,
}

struct ResolvedTheme {
    preview: ShadcnThemePreview,
    /// Exact CSS strings to write in `:root` (may be oklch/hsl/hex as provided).
    light_css: BTreeMap<String, String>,
    /// Exact CSS strings to write in `.dark`.
    dark_css: BTreeMap<String, String>,
    /// Radius in pixels for Figma FLOAT variable `radius/control`.
    radius_px: Option<f64>,
    effective_base: String,
}

fn known_semantic_vars() -> Vec<&'static str> {
    SHADCN_SEMANTIC_DEFAULTS.iter().map(|(k, _, _)| *k).collect()
}

fn canonical_style(raw: Option<&str>) -> AppResult<String> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok("Vega".into());
    };
    let clean = s
        .strip_prefix("radix-")
        .or_else(|| s.strip_prefix("base-"))
        .unwrap_or(s);
    SHADCN_STYLES
        .iter()
        .find(|cand| cand.eq_ignore_ascii_case(clean))
        .map(|s| (*s).to_string())
        .ok_or_else(|| {
            AppError::InvalidInput(format!(
                "Estilo shadcn desconhecido: '{s}'. Use um dos 8 estilos oficiais (Vega, Nova, Maia, Lyra, Mira, Luma, Sera, Rhea)."
            ))
        })
}

fn canonical_icon_library(raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let lower = s.to_lowercase();
    if matches!(
        lower.as_str(),
        "lucide" | "tabler" | "hugeicons" | "phosphor" | "remixicon"
    ) {
        Ok(Some(lower))
    } else {
        Err(AppError::InvalidInput(format!(
            "Biblioteca de ícones não suportada: '{s}'."
        )))
    }
}

fn canonical_base(raw: Option<&str>) -> AppResult<Option<String>> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    match s.to_lowercase().as_str() {
        "radix" | "radix-ui" => Ok(Some("radix".into())),
        "base" | "base-ui" => Ok(Some("base".into())),
        _ => Err(AppError::InvalidInput(format!(
            "Base de primitivos não suportada: '{s}'. Use 'radix' ou 'base'."
        ))),
    }
}

fn parse_radius_px(raw: &str) -> Option<(String, f64)> {
    let trimmed = raw.trim();
    if trimmed == "0" || trimmed == "0px" || trimmed == "0rem" {
        return Some(("0rem".into(), 0.0));
    }
    if let Some(rem) = trimmed.strip_suffix("rem") {
        let val: f64 = rem.trim().parse().ok()?;
        if val.is_finite() && (0.0..=4.0).contains(&val) {
            return Some((trimmed.to_string(), (val * 16.0 * 100.0).round() / 100.0));
        }
    }
    if let Some(px) = trimmed.strip_suffix("px") {
        let val: f64 = px.trim().parse().ok()?;
        if val.is_finite() && (0.0..=64.0).contains(&val) {
            return Some((trimmed.to_string(), val));
        }
    }
    None
}

fn base_color_overrides(base: &str) -> Vec<(&'static str, &'static str, &'static str)> {
    match base.to_lowercase().as_str() {
        "slate" => vec![
            ("--background", "#ffffff", "#020617"),
            ("--foreground", "#020617", "#f8fafc"),
            ("--card", "#ffffff", "#0f172a"),
            ("--card-foreground", "#020617", "#f8fafc"),
            ("--popover", "#ffffff", "#0f172a"),
            ("--popover-foreground", "#020617", "#f8fafc"),
            ("--primary", "#0f172a", "#f8fafc"),
            ("--primary-foreground", "#f8fafc", "#0f172a"),
            ("--secondary", "#f1f5f9", "#1e293b"),
            ("--secondary-foreground", "#0f172a", "#f8fafc"),
            ("--muted", "#f1f5f9", "#1e293b"),
            ("--muted-foreground", "#475569", "#94a3b8"),
            ("--accent", "#f1f5f9", "#1e293b"),
            ("--accent-foreground", "#0f172a", "#f8fafc"),
            ("--border", "#e2e8f0", "#1e293b"),
            ("--input", "#64748b", "#64748b"),
            ("--ring", "#475569", "#cbd5e1"),
            ("--sidebar", "#f8fafc", "#0f172a"),
            ("--sidebar-foreground", "#020617", "#f8fafc"),
            ("--sidebar-accent", "#e2e8f0", "#1e293b"),
            ("--sidebar-accent-foreground", "#0f172a", "#f8fafc"),
            ("--sidebar-border", "#e2e8f0", "#1e293b"),
        ],
        "stone" => vec![
            ("--background", "#ffffff", "#0c0a09"),
            ("--foreground", "#0c0a09", "#fafaf9"),
            ("--card", "#ffffff", "#1c1917"),
            ("--card-foreground", "#0c0a09", "#fafaf9"),
            ("--popover", "#ffffff", "#1c1917"),
            ("--popover-foreground", "#0c0a09", "#fafaf9"),
            ("--primary", "#1c1917", "#fafaf9"),
            ("--primary-foreground", "#fafaf9", "#1c1917"),
            ("--secondary", "#f5f5f4", "#292524"),
            ("--secondary-foreground", "#1c1917", "#fafaf9"),
            ("--muted", "#f5f5f4", "#292524"),
            ("--muted-foreground", "#57534e", "#a8a29e"),
            ("--accent", "#f5f5f4", "#292524"),
            ("--accent-foreground", "#1c1917", "#fafaf9"),
            ("--border", "#e7e5e4", "#292524"),
            ("--input", "#78716c", "#78716c"),
            ("--ring", "#57534e", "#d6d3d1"),
            ("--sidebar", "#fafaf9", "#1c1917"),
            ("--sidebar-foreground", "#0c0a09", "#fafaf9"),
            ("--sidebar-accent", "#e7e5e4", "#292524"),
            ("--sidebar-accent-foreground", "#1c1917", "#fafaf9"),
            ("--sidebar-border", "#e7e5e4", "#292524"),
        ],
        "gray" => vec![
            ("--background", "#ffffff", "#030712"),
            ("--foreground", "#030712", "#f9fafb"),
            ("--card", "#ffffff", "#111827"),
            ("--card-foreground", "#030712", "#f9fafb"),
            ("--popover", "#ffffff", "#111827"),
            ("--popover-foreground", "#030712", "#f9fafb"),
            ("--primary", "#111827", "#f9fafb"),
            ("--primary-foreground", "#f9fafb", "#111827"),
            ("--secondary", "#f3f4f6", "#1f2937"),
            ("--secondary-foreground", "#111827", "#f9fafb"),
            ("--muted", "#f3f4f6", "#1f2937"),
            ("--muted-foreground", "#4b5563", "#9ca3af"),
            ("--accent", "#f3f4f6", "#1f2937"),
            ("--accent-foreground", "#111827", "#f9fafb"),
            ("--border", "#e5e7eb", "#1f2937"),
            ("--input", "#6b7280", "#6b7280"),
            ("--ring", "#4b5563", "#d1d5db"),
            ("--sidebar", "#f9fafb", "#111827"),
            ("--sidebar-foreground", "#030712", "#f9fafb"),
            ("--sidebar-accent", "#e5e7eb", "#1f2937"),
            ("--sidebar-accent-foreground", "#111827", "#f9fafb"),
            ("--sidebar-border", "#e5e7eb", "#1f2937"),
        ],
        "neutral" => vec![
            ("--background", "#ffffff", "#0a0a0a"),
            ("--foreground", "#0a0a0a", "#fafafa"),
            ("--card", "#ffffff", "#171717"),
            ("--card-foreground", "#0a0a0a", "#fafafa"),
            ("--popover", "#ffffff", "#171717"),
            ("--popover-foreground", "#0a0a0a", "#fafafa"),
            ("--primary", "#171717", "#fafafa"),
            ("--primary-foreground", "#fafafa", "#171717"),
            ("--secondary", "#f5f5f5", "#262626"),
            ("--secondary-foreground", "#171717", "#fafafa"),
            ("--muted", "#f5f5f5", "#262626"),
            ("--muted-foreground", "#525252", "#a3a3a3"),
            ("--accent", "#f5f5f5", "#262626"),
            ("--accent-foreground", "#171717", "#fafafa"),
            ("--border", "#e5e5e5", "#262626"),
            ("--input", "#737373", "#737373"),
            ("--ring", "#525252", "#d4d4d4"),
            ("--sidebar", "#fafafa", "#171717"),
            ("--sidebar-foreground", "#0a0a0a", "#fafafa"),
            ("--sidebar-accent", "#e5e5e5", "#262626"),
            ("--sidebar-accent-foreground", "#171717", "#fafafa"),
            ("--sidebar-border", "#e5e5e5", "#262626"),
        ],
        _ => vec![], // zinc is SHADCN_SEMANTIC_DEFAULTS
    }
}

fn accent_theme_overrides(accent: &str) -> Vec<(&'static str, &'static str, &'static str)> {
    let pair = match accent.to_lowercase().as_str() {
        "blue" => Some(("#2563eb", "#ffffff", "#3b82f6", "#09090b")),
        "emerald" => Some(("#059669", "#ffffff", "#10b981", "#09090b")),
        "violet" => Some(("#7c3aed", "#ffffff", "#8b5cf6", "#fafafa")),
        "rose" => Some(("#e11d48", "#ffffff", "#f43f5e", "#fafafa")),
        "orange" => Some(("#ea580c", "#ffffff", "#f97316", "#09090b")),
        "amber" => Some(("#d97706", "#ffffff", "#f59e0b", "#09090b")),
        "green" => Some(("#16a34a", "#ffffff", "#22c55e", "#09090b")),
        "red" => Some(("#dc2626", "#ffffff", "#ef4444", "#fafafa")),
        "yellow" => Some(("#ca8a04", "#09090b", "#eab308", "#09090b")),
        _ => None,
    };
    match pair {
        Some((lp, lfg, dp, dfg)) => vec![
            ("--primary", lp, dp),
            ("--primary-foreground", lfg, dfg),
            ("--ring", lp, dp),
            ("--sidebar-primary", lp, dp),
            ("--sidebar-primary-foreground", lfg, dfg),
            ("--sidebar-ring", lp, dp),
        ],
        None => vec![],
    }
}

#[derive(Default)]
struct ParsedPresetText {
    style: Option<String>,
    base_color: Option<String>,
    accent_theme: Option<String>,
    radius: Option<String>,
    icon_library: Option<String>,
    base: Option<String>,
}

/// Parse a `shadcn/ui Create` URL query string or CLI flags completely offline.
fn parse_preset_text(raw: &str) -> ParsedPresetText {
    let mut out = ParsedPresetText::default();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return out;
    }
    if let Some((_, query)) = trimmed.split_once('?') {
        let query = query.split('#').next().unwrap_or(query);
        for part in query.split('&') {
            let Some((k, v)) = part.split_once('=') else {
                continue;
            };
            let val = v.trim().to_string();
            if val.is_empty() {
                continue;
            }
            match k.trim().to_lowercase().as_str() {
                "style" => out.style = Some(val),
                "basecolor" | "base_color" => out.base_color = Some(val),
                "theme" | "accent" | "accenttheme" => out.accent_theme = Some(val),
                "radius" => out.radius = Some(val),
                "iconlibrary" | "icon_library" => out.icon_library = Some(val),
                "base" => out.base = Some(val),
                _ => {}
            }
        }
        return out;
    }

    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    let mut idx = 0usize;
    while idx < tokens.len() {
        let tok = tokens[idx];
        let (flag, inline_val) = match tok.split_once('=') {
            Some((f, v)) => (f, Some(v)),
            None => (tok, None),
        };
        let next_val = |i: &mut usize| -> Option<String> {
            if let Some(v) = inline_val {
                Some(v.trim_matches(['"', '\'']).to_string())
            } else if *i + 1 < tokens.len() && !tokens[*i + 1].starts_with('-') {
                *i += 1;
                Some(tokens[*i].trim_matches(['"', '\'']).to_string())
            } else {
                None
            }
        };
        match flag.to_lowercase().as_str() {
            "--style" => out.style = next_val(&mut idx),
            "--base-color" | "--basecolor" => out.base_color = next_val(&mut idx),
            "--theme" | "--accent" => out.accent_theme = next_val(&mut idx),
            "--radius" => out.radius = next_val(&mut idx),
            "--icon-library" | "--iconlibrary" => out.icon_library = next_val(&mut idx),
            "--base" => out.base = next_val(&mut idx),
            _ => {}
        }
        idx += 1;
    }
    out
}

#[derive(Default)]
struct ParsedTweakcnCss {
    light_colors: BTreeMap<String, (String, String)>, // css_var -> (raw_css, hex)
    dark_colors: BTreeMap<String, (String, String)>,
    radius: Option<(String, f64)>,
    ignored: Vec<String>,
}

fn strip_css_comments_strict(input: &str) -> AppResult<String> {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("/*") {
        let before = &rest[..start];
        if before.contains("*/") {
            return Err(AppError::InvalidInput(
                "CSS inválido: fechamento de comentário inesperado (`*/`).".into(),
            ));
        }
        out.push_str(before);
        let after = &rest[start + 2..];
        let Some(end) = after.find("*/") else {
            return Err(AppError::InvalidInput(
                "CSS inválido: comentário não fechado (`/*`).".into(),
            ));
        };
        rest = &after[end + 2..];
    }
    if rest.contains("*/") {
        return Err(AppError::InvalidInput(
            "CSS inválido: fechamento de comentário inesperado (`*/`).".into(),
        ));
    }
    out.push_str(rest);
    Ok(out)
}

fn unwrap_layer_base(css: &str) -> Result<String, AppError> {
    let mut out = String::with_capacity(css.len());
    let mut pos = 0usize;
    let bytes = css.as_bytes();
    while pos < bytes.len() {
        let rest = &css[pos..];
        let trimmed = rest.trim_start();
        let ws_len = rest.len() - trimmed.len();
        if trimmed.is_empty() {
            out.push_str(rest);
            break;
        }
        if let Some(after_at) = trimmed.strip_prefix("@layer") {
            let after_at_trimmed = after_at.trim_start();
            if let Some(after_base) = after_at_trimmed.strip_prefix("base") {
                let after_base_trimmed = after_base.trim_start();
                if let Some(inner_start_str) = after_base_trimmed.strip_prefix('{') {
                    let inner_start = css.len() - inner_start_str.len();
                    let mut depth = 1usize;
                    let mut i = inner_start;
                    let mut found_end = None;
                    while i < bytes.len() {
                        match bytes[i] {
                            b'{' => depth += 1,
                            b'}' => {
                                depth -= 1;
                                if depth == 0 {
                                    found_end = Some(i);
                                    break;
                                }
                            }
                            _ => {}
                        }
                        i += 1;
                    }
                    let Some(end) = found_end else {
                        return Err(AppError::InvalidInput(
                            "CSS inválido: bloco `@layer base` não fechado com `}`.".into(),
                        ));
                    };
                    out.push_str(&css[inner_start..end]);
                    out.push('\n');
                    pos = end + 1;
                    continue;
                }
            }
        }
        // Copy until next top-level closing brace or end
        let next_open = match trimmed.find('{') {
            Some(o) => pos + ws_len + o,
            None => {
                out.push_str(rest);
                break;
            }
        };
        let next_close = match css[next_open + 1..].find('}') {
            Some(c) => next_open + 1 + c + 1,
            None => {
                out.push_str(rest);
                break;
            }
        };
        out.push_str(&css[pos..next_close]);
        pos = next_close;
    }
    Ok(out)
}

fn parse_tweakcn_css(raw: &str) -> AppResult<ParsedTweakcnCss> {
    if raw.len() > MAX_CSS_BYTES {
        return Err(AppError::InvalidInput(
            "O CSS informado excede o limite seguro de 256 KiB.".into(),
        ));
    }
    let lower = raw.to_lowercase();
    for forbidden in [
        "@import",
        "url(",
        "<style",
        "</style",
        "<script",
        "</script",
        "expression(",
        "javascript:",
    ] {
        if lower.contains(forbidden) {
            return Err(AppError::InvalidInput(format!(
                "CSS rejeitado por conter construção não permitida (`{forbidden}`)."
            )));
        }
    }

    let stripped = strip_css_comments_strict(raw)?;
    let cleaned = unwrap_layer_base(&stripped)?;
    let known = known_semantic_vars();
    let mut out = ParsedTweakcnCss::default();

    let mut pos = 0usize;
    let bytes = cleaned.as_bytes();
    while pos < bytes.len() {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let Some(open_rel) = cleaned[pos..].find('{') else {
            return Err(AppError::InvalidInput(
                "CSS inválido: esperado bloco `:root`, `.dark` ou `@theme inline`.".into(),
            ));
        };
        let selector = cleaned[pos..pos + open_rel].trim();
        let body_start = pos + open_rel + 1;
        let Some(close_rel) = cleaned[body_start..].find('}') else {
            return Err(AppError::InvalidInput(
                "CSS inválido: bloco não fechado com `}`.".into(),
            ));
        };
        let body = &cleaned[body_start..body_start + close_rel];
        if body.contains('{') {
            return Err(AppError::InvalidInput(
                "CSS rejeitado: blocos aninhados não são suportados na importação de tema.".into(),
            ));
        }
        pos = body_start + close_rel + 1;

        let target = match selector {
            ":root" => "light",
            ".dark" | ":root.dark" | "[data-theme=\"dark\"]" => "dark",
            "@theme inline" | "@theme" => "theme",
            other => {
                return Err(AppError::InvalidInput(format!(
                    "Seletor CSS não permitido na importação de tema: `{other}`. Use apenas `:root`, `.dark` ou `@theme inline`."
                )));
            }
        };

        for decl in body.split(';') {
            let decl = decl.trim();
            if decl.is_empty() {
                continue;
            }
            let Some((name, val)) = decl.split_once(':') else {
                return Err(AppError::InvalidInput(format!(
                    "Declaração CSS inválida: `{decl}`."
                )));
            };
            let name = name.trim();
            let val = val.trim();
            if !name.starts_with("--")
                || name.len() < 3
                || !name[2..]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-')
            {
                return Err(AppError::InvalidInput(format!(
                    "Apenas custom properties `--nome` são permitidas (encontrado `{name}`)."
                )));
            }
            let mapped;
            let name = if target == "theme" {
                if val.starts_with("var(") || val.starts_with("calc(") {
                    // Tailwind references already use the values from :root and .dark.
                    continue;
                }
                mapped = name.replacen("--color-", "--", 1);
                mapped.as_str()
            } else { name };
            if name == "--radius" {
                let Some(parsed_r) = parse_radius_px(val) else {
                    return Err(AppError::InvalidInput(format!(
                        "Valor de `--radius` inválido: `{val}`."
                    )));
                };
                out.radius = Some(parsed_r);
                continue;
            }
            if known.contains(&name) {
                let Some(color) = Color::parse(val) else {
                    return Err(AppError::InvalidInput(format!(
                        "Cor inválida para `{name}`: `{val}`. Use HEX, RGB, HSL ou OKLCH."
                    )));
                };
                let entry = (val.to_string(), color.to_hex());
                if target == "theme" {
                    out.light_colors.entry(name.into()).or_insert_with(|| entry.clone());
                    out.dark_colors.entry(name.into()).or_insert(entry);
                } else if target == "dark" {
                    out.dark_colors.insert(name.to_string(), entry);
                } else {
                    out.light_colors.insert(name.to_string(), entry);
                }
            } else if !out.ignored.iter().any(|k| k == name) {
                out.ignored.push(name.to_string());
            }
        }
    }

    Ok(out)
}

fn compute_wcag_warnings(
    light: &BTreeMap<String, String>,
    dark: &BTreeMap<String, String>,
) -> Vec<String> {
    let pairs: &[(&str, &str, f64)] = &[
        ("--foreground", "--background", 4.5),
        ("--card-foreground", "--card", 4.5),
        ("--popover-foreground", "--popover", 4.5),
        ("--muted-foreground", "--muted", 4.5),
        ("--primary-foreground", "--primary", 4.5),
        ("--secondary-foreground", "--secondary", 4.5),
        ("--accent-foreground", "--accent", 4.5),
        ("--destructive-foreground", "--destructive", 4.5),
        ("--sidebar-foreground", "--sidebar", 4.5),
        ("--input", "--background", 3.0),
        ("--ring", "--background", 3.0),
    ];
    let mut warnings = Vec::new();
    for (mode_label, map) in [("Light", light), ("Dark", dark)] {
        for (fg_var, bg_var, min_ratio) in pairs {
            let (Some(fg_raw), Some(bg_raw)) = (map.get(*fg_var), map.get(*bg_var)) else {
                continue;
            };
            let (Some(fg), Some(bg)) = (Color::parse(fg_raw), Color::parse(bg_raw)) else {
                continue;
            };
            let canvas = map.get("--background").and_then(|s| Color::parse(s)).unwrap_or(WHITE).over(WHITE);
            let bg_opaque = if *bg_var == "--background" { canvas } else { bg.over(canvas) };
            let fg_over = fg.over(bg_opaque);
            let ratio = fg_over.contrast(bg_opaque);
            if ratio < *min_ratio {
                warnings.push(format!(
                    "{mode_label}: {fg_var} sobre {bg_var} tem contraste {ratio:.2}:1 (mínimo WCAG {min_ratio:.1}:1)."
                ));
            }
        }
    }
    warnings
}

fn local_component_base(repo: &Path) -> Option<&'static str> {
    // A registry can add the other package without replacing the project's Button.
    let read = |path| std::fs::read_to_string(scoped_entry(repo, path).ok()?).ok();
    if let Some(button) = read("src/components/ui/button.tsx") {
        if button.contains("@base-ui/react") {
            return Some("base");
        }
        if button.contains("radix-ui") || button.contains("asChild") {
            return Some("radix");
        }
    }
    let pkg = read("package.json")?;
    let radix = pkg.contains(r#""radix-ui""#) || pkg.contains(r#""@radix-ui/"#);
    let base = pkg.contains(r#""@base-ui/react""#);
    match (radix, base) {
        (true, false) => Some("radix"),
        (false, true) => Some("base"),
        _ => None,
    }
}

fn resolve_theme(ws: &WorkspaceState, input: &ShadcnThemeInput) -> AppResult<ResolvedTheme> {
    let from_preset = input
        .preset_text
        .as_deref()
        .map(parse_preset_text)
        .unwrap_or_default();

    let style = canonical_style(input.style.as_deref().or(from_preset.style.as_deref()))?;
    let icon_library = canonical_icon_library(
        input
            .icon_library
            .as_deref()
            .or(from_preset.icon_library.as_deref()),
    )?;
    let requested_base = canonical_base(input.base.as_deref().or(from_preset.base.as_deref()))?;
    let base_color = input
        .base_color
        .as_deref()
        .or(from_preset.base_color.as_deref())
        .unwrap_or("zinc");
    let accent_theme = input
        .accent_theme
        .as_deref()
        .or(from_preset.accent_theme.as_deref())
        .unwrap_or("default");

    // Start from canonical SHADCN_SEMANTIC_DEFAULTS
    let mut light_hex: BTreeMap<String, String> = BTreeMap::new();
    let mut dark_hex: BTreeMap<String, String> = BTreeMap::new();
    let mut light_css: BTreeMap<String, String> = BTreeMap::new();
    let mut dark_css: BTreeMap<String, String> = BTreeMap::new();
    for (css_var, l, d) in SHADCN_SEMANTIC_DEFAULTS {
        light_hex.insert((*css_var).into(), l.to_uppercase());
        dark_hex.insert((*css_var).into(), d.to_uppercase());
        light_css.insert((*css_var).into(), (*l).into());
        dark_css.insert((*css_var).into(), (*d).into());
    }

    // Apply baseColor preset
    for (css_var, l, d) in base_color_overrides(base_color) {
        light_hex.insert(css_var.into(), l.to_uppercase());
        dark_hex.insert(css_var.into(), d.to_uppercase());
        light_css.insert(css_var.into(), l.into());
        dark_css.insert(css_var.into(), d.into());
    }

    // Apply accentTheme preset
    for (css_var, l, d) in accent_theme_overrides(accent_theme) {
        light_hex.insert(css_var.into(), l.to_uppercase());
        dark_hex.insert(css_var.into(), d.to_uppercase());
        light_css.insert(css_var.into(), l.into());
        dark_css.insert(css_var.into(), d.into());
    }

    // Determine radius from style default -> explicit radius -> CSS override
    let style_spec = shadcn_style_values(&style).unwrap();
    let mut radius_str = if style.eq_ignore_ascii_case("Lyra") {
        Some("0rem".to_string())
    } else {
        Some(format!("{}rem", style_spec.radius_control / 16.0))
    };
    let mut radius_px = Some(style_spec.radius_control);

    if let Some(raw_r) = input.radius.as_deref().or(from_preset.radius.as_deref()) {
        if !raw_r.trim().is_empty() && !style.eq_ignore_ascii_case("Lyra") {
            let Some((r_str, r_px)) = parse_radius_px(raw_r) else {
                return Err(AppError::InvalidInput(format!(
                    "Raio inválido: `{raw_r}`. Use valores como `0`, `0.5rem`, `0.625rem` ou `8px`."
                )));
            };
            radius_str = Some(r_str);
            radius_px = Some(r_px);
        }
    }

    let mut ignored_tokens = Vec::new();
    if let Some(css) = input.css.as_deref().filter(|s| !s.trim().is_empty()) {
        let parsed = parse_tweakcn_css(css)?;
        for (k, (raw_val, hex)) in parsed.light_colors {
            light_hex.insert(k.clone(), hex);
            light_css.insert(k, raw_val);
        }
        for (k, (raw_val, hex)) in parsed.dark_colors {
            dark_hex.insert(k.clone(), hex);
            dark_css.insert(k, raw_val);
        }
        if let Some((r_str, r_px)) = parsed.radius {
            if !style.eq_ignore_ascii_case("Lyra") {
                radius_str = Some(r_str);
                radius_px = Some(r_px);
            }
        }
        ignored_tokens = parsed.ignored;
    }

    let contrast_warnings = compute_wcag_warnings(&light_css, &dark_css);

    let local_base = ws.target_repo_path.as_deref().and_then(local_component_base);
    let effective_base = local_base.or(requested_base.as_deref()).unwrap_or_else(|| {
        if ws.active_ds().primitives == "base-ui" { "base" } else { "radix" }
    });
    let base_mismatch_warning = match (local_base, requested_base.as_deref()) {
        (Some("radix"), Some("base")) => Some(
            "Este projeto usa Radix UI (`asChild`). O tema manterá a base `radix` em `components.json` para preservar os componentes locais.".into(),
        ),
        (Some("base"), Some("radix")) => Some(
            "Este projeto usa Base UI (`render`). O tema manterá a base `base` em `components.json` para preservar os componentes locais.".into(),
        ),
        _ => None,
    };
    let effective_base = effective_base.to_owned();

    let mut preview = ShadcnThemePreview {
            style_tokens: studio::style_tokens(input)?,
            light_css: light_css.clone(),
            dark_css: dark_css.clone(),
            changes: Vec::new(),
            style,
            icon_library,
            base: requested_base,
            radius: radius_str,
            light_tokens: light_hex,
            dark_tokens: dark_hex,
            contrast_warnings,
            base_mismatch_warning,
            ignored_tokens,
    };
    preview.changes = studio::changes(ws, &preview);
    Ok(ResolvedTheme {
        preview,
        light_css,
        dark_css,
        radius_px,
        effective_base,
    })
}

pub fn preview_theme(
    ws: &WorkspaceState,
    input: &ShadcnThemeInput,
) -> AppResult<ShadcnThemePreview> {
    Ok(resolve_theme(ws, input)?.preview)
}

fn ensure_shadcn_collections(doc: &mut crate::figma::parser::ParsedFigDocument) {
    if !doc
        .variable_collections
        .iter()
        .any(|c| c.name.eq_ignore_ascii_case("Theme"))
    {
        doc.variable_collections.push(VariableCollection {
            id: SHADCN_THEME_COLLECTION_ID.into(),
            name: "Theme".into(),
            default_mode_id: SHADCN_THEME_DARK_MODE_ID.into(),
            modes: vec![
                VariableMode {
                    mode_id: SHADCN_THEME_LIGHT_MODE_ID.into(),
                    name: "Light".into(),
                },
                VariableMode {
                    mode_id: SHADCN_THEME_DARK_MODE_ID.into(),
                    name: "Dark".into(),
                },
            ],
        });
    }
    if !doc
        .variable_collections
        .iter()
        .any(|c| c.name.eq_ignore_ascii_case("Style"))
    {
        let modes = SHADCN_STYLES
            .iter()
            .filter_map(|s| shadcn_style_values(s))
            .map(|spec| VariableMode {
                mode_id: spec.mode_id.into(),
                name: spec.name.into(),
            })
            .collect();
        doc.variable_collections.push(VariableCollection {
            id: SHADCN_STYLE_COLLECTION_ID.into(),
            name: "Style".into(),
            default_mode_id: "10:21".into(),
            modes,
        });
    }
}

fn find_collection_and_mode_ids(
    ws: &WorkspaceState,
    collection_name: &str,
    mode_name: &str,
) -> Option<(String, String)> {
    for doc in &ws.documents {
        for col in &doc.variable_collections {
            if col.name.eq_ignore_ascii_case(collection_name) {
                if let Some(m) = col
                    .modes
                    .iter()
                    .find(|m| m.name.eq_ignore_ascii_case(mode_name) || m.mode_id == mode_name)
                {
                    return Some((col.id.clone(), m.mode_id.clone()));
                }
            }
        }
    }
    None
}

fn format_exact_theme_css(resolved: &ResolvedTheme, brand_color: &str) -> String {
    let brand_fg = Color::parse(brand_color)
        .map(|c| if c.over(WHITE).is_light() { "#000000" } else { "#FFFFFF" })
        .unwrap_or("#FFFFFF");
    let mut out = String::new();
    out.push_str(":root {\n");
    out.push_str(&format!("  --brand: {brand_color};\n"));
    out.push_str(&format!("  --brand-foreground: {brand_fg};\n"));
    if let Some(r) = &resolved.preview.radius {
        out.push_str(&format!("  --radius: {r};\n"));
    }
    for (k, v) in &resolved.preview.style_tokens {
        out.push_str(&format!("  {k}: {v};\n"));
    }
    for (k, v) in &resolved.light_css {
        out.push_str(&format!("  {k}: {v};\n"));
    }
    out.push_str("}\n\n.dark {\n");
    for (k, v) in &resolved.dark_css {
        out.push_str(&format!("  {k}: {v};\n"));
    }
    out.push_str("}\n");
    out
}

fn update_html_dark_class(html: &str, dark: bool) -> String {
    let Some(open) = html.find("<html") else {
        return html.to_string();
    };
    let Some(close_rel) = html[open..].find('>') else {
        return html.to_string();
    };
    let close = open + close_rel;
    let tag = &html[open..close];
    let quote_and_pos = tag
        .find("class=\"")
        .map(|p| (p, '"'))
        .or_else(|| tag.find("class='").map(|p| (p, '\'')));
    let updated_tag = if let Some((cls_pos, quote)) = quote_and_pos {
        let val_start = cls_pos + 7;
        if let Some(val_end_rel) = tag[val_start..].find(quote) {
            let val_end = val_start + val_end_rel;
            let mut classes: Vec<&str> = tag[val_start..val_end]
                .split_whitespace()
                .filter(|c| *c != "dark")
                .collect();
            if dark {
                classes.push("dark");
            }
            if classes.is_empty() {
                let before = tag[..cls_pos].trim_end();
                let after = &tag[val_end + 1..];
                format!("{before}{after}")
            } else {
                format!(
                    "{}class={quote}{}{quote}{}",
                    &tag[..cls_pos],
                    classes.join(" "),
                    &tag[val_end + 1..]
                )
            }
        } else {
            tag.to_string()
        }
    } else if dark {
        format!("{tag} class=\"dark\"")
    } else {
        tag.to_string()
    };
    format!("{}{}{}", &html[..open], updated_tag, &html[close..])
}

pub fn apply_theme_to_workspace(
    ws: &mut WorkspaceState,
    input: &ShadcnThemeInput,
    allow_disk_sync: bool,
) -> AppResult<(ShadcnThemePreview, Vec<String>)> {
    apply_theme_to_workspace_as(ws, input, allow_disk_sync, None, "user")
}

pub fn apply_theme_to_workspace_as(
    ws: &mut WorkspaceState,
    input: &ShadcnThemeInput,
    allow_disk_sync: bool,
    custom_label: Option<String>,
    source: &str,
) -> AppResult<(ShadcnThemePreview, Vec<String>)> {
    let resolved = resolve_theme(ws, input)?;
    let tx_label = custom_label
        .unwrap_or_else(|| format!("Tema shadcn ({})", resolved.preview.style));

    // 1. Update Figma variables on library doc (or inject Theme/Style into first open doc) with full Undo support
    if let Some(target_idx) = studio::target(ws) {
        let target_doc_id = ws.documents[target_idx].id.clone();

        // Capture pre-collection snapshot when injecting Theme/Style into an imported doc without library
        let injected_collections = !ws.documents[target_idx]
            .variable_collections
            .iter()
            .any(|c| c.name.eq_ignore_ascii_case("Theme"));
        let prev_cols = ws.documents[target_idx].variable_collections.clone();
        if injected_collections {
            ensure_shadcn_collections(&mut ws.documents[target_idx]);
        }

        let (theme_col_id, light_mode_id) =
            find_collection_and_mode_ids(ws, "Theme", "Light").unwrap_or((
                SHADCN_THEME_COLLECTION_ID.into(),
                SHADCN_THEME_LIGHT_MODE_ID.into(),
            ));
        let (_, dark_mode_id) = find_collection_and_mode_ids(ws, "Theme", "Dark").unwrap_or((
            SHADCN_THEME_COLLECTION_ID.into(),
            SHADCN_THEME_DARK_MODE_ID.into(),
        ));
        let (style_col_id, style_mode_id) =
            find_collection_and_mode_ids(ws, "Style", &resolved.preview.style).unwrap_or_else(
                || {
                    let spec = shadcn_style_values(&resolved.preview.style).unwrap();
                    (SHADCN_STYLE_COLLECTION_ID.into(), spec.mode_id.into())
                },
            );

        let mut updates = Vec::new();
        for (css_var, light_val) in &resolved.preview.light_tokens {
            let slug = css_var.trim_start_matches("--");
            let dark_val = resolved
                .preview
                .dark_tokens
                .get(css_var)
                .cloned()
                .unwrap_or_else(|| light_val.clone());
            let mut mode_values = HashMap::new();
            mode_values.insert(light_mode_id.clone(), Value::String(light_val.clone()));
            mode_values.insert(dark_mode_id.clone(), Value::String(dark_val));
            updates.push(VariableUpdate {
                collection_name: "Theme".into(),
                variable_name: format!("color/{slug}"),
                value_type: "COLOR".into(),
                mode_values,
            });
        }
        if let Some(r_px) = resolved.radius_px {
            let card_px = if r_px <= 0.0 { 0.0 } else { r_px + 2.0 };
            let badge_px = if r_px <= 0.0 { 0.0 } else { (r_px - 2.0).max(2.0) };
            for (vname, val) in [
                ("radius/control", r_px),
                ("radius/card", card_px),
                ("radius/badge", badge_px),
            ] {
                let mut mode_values = HashMap::new();
                mode_values.insert(style_mode_id.clone(), json!(val));
                updates.push(VariableUpdate {
                    collection_name: "Style".into(),
                    variable_name: vname.into(),
                    value_type: "FLOAT".into(),
                    mode_values,
                });
            }
        }

        for (key, value) in &resolved.preview.style_tokens {
            updates.push(VariableUpdate {
                collection_name: "Style".into(),
                variable_name: key[2..].replace('-', "/"),
                value_type: "STRING".into(),
                mode_values: HashMap::from([(style_mode_id.clone(), json!(value))]),
            });
        }

        let mut ops = vec![EditorOp::UpdateDocumentVariables {
            updates,
            create_missing: true,
        }];
        // If single-doc workspace, include mode switches in the same undoable transaction!
        if ws.documents.len() == 1 {
            let top_ids: Vec<String> = ws.documents[target_idx]
                .pages
                .iter()
                .flat_map(|p| p.children.iter().map(|c| c.id.clone()))
                .collect();
            for nid in top_ids {
                ops.push(EditorOp::SetCollectionMode {
                    node_id: nid.clone(),
                    collection_id: style_col_id.clone(),
                    mode_id: style_mode_id.clone(),
                });
                if let Some(color_mode) = input.active_color_mode.as_deref() {
                    let chosen_theme_mode = if color_mode.eq_ignore_ascii_case("light") {
                        &light_mode_id
                    } else {
                        &dark_mode_id
                    };
                    ops.push(EditorOp::SetCollectionMode {
                        node_id: nid,
                        collection_id: theme_col_id.clone(),
                        mode_id: chosen_theme_mode.clone(),
                    });
                }
            }
        }

        let req = TransactionRequest {
            doc_id: target_doc_id.clone(),
            label: tx_label.clone(),
            source: source.to_string(),
            coalesce_key: None,
            ops,
        };
        if let Err(err) = execute_in_workspace(&mut ws.documents, &mut ws.history, &req) {
            if injected_collections {
                ws.documents[target_idx].variable_collections = prev_cols;
            }
            return Err(err);
        }

        if injected_collections {
            if let Some(last) = ws
                .history
                .get_or_create(&target_doc_id)
                .undo_stack
                .last_mut()
            {
                last.before_collections = Some(prev_cols);
                last.after_collections = Some(ws.documents[target_idx].variable_collections.clone());
            }
        }

        // Apply active Style (and optional Light/Dark mode) to top-level frames of other open screen docs
        // through `execute_in_workspace` so every screen doc is undoable, marked dirty, and tracks mutated_node_ids!
        if ws.documents.len() > 1 {
            let chosen_theme_mode = input.active_color_mode.as_deref().map(|m| {
                if m.eq_ignore_ascii_case("light") {
                    light_mode_id.clone()
                } else {
                    dark_mode_id.clone()
                }
            });
            let other_docs: Vec<(String, Vec<String>)> = ws
                .documents
                .iter()
                .enumerate()
                .filter(|(idx, _)| *idx != target_idx)
                .map(|(_, doc)| {
                    let frame_ids = doc
                        .pages
                        .iter()
                        .flat_map(|p| p.children.iter().map(|c| c.id.clone()))
                        .collect();
                    (doc.id.clone(), frame_ids)
                })
                .collect();

            for (screen_doc_id, frame_ids) in other_docs {
                if frame_ids.is_empty() {
                    continue;
                }
                let mut screen_ops = Vec::new();
                for fid in frame_ids {
                    screen_ops.push(EditorOp::SetCollectionMode {
                        node_id: fid.clone(),
                        collection_id: style_col_id.clone(),
                        mode_id: style_mode_id.clone(),
                    });
                    if let Some(ref tm) = chosen_theme_mode {
                        screen_ops.push(EditorOp::SetCollectionMode {
                            node_id: fid,
                            collection_id: theme_col_id.clone(),
                            mode_id: tm.clone(),
                        });
                    }
                }
                let screen_req = TransactionRequest {
                    doc_id: screen_doc_id,
                    label: tx_label.clone(),
                    source: source.to_string(),
                    coalesce_key: None,
                    ops: screen_ops,
                };
                execute_in_workspace(&mut ws.documents, &mut ws.history, &screen_req)?;
            }
        }
    }

    // 2. Update active Design System profile tokens in memory
    let is_light_active = input
        .active_color_mode
        .as_deref()
        .is_some_and(|m| m.eq_ignore_ascii_case("light"));
    {
        let ds = ws.active_ds_mut();
        for (css_var, light_hex) in &resolved.preview.light_tokens {
            let dark_hex = resolved
                .preview
                .dark_tokens
                .get(css_var)
                .cloned()
                .unwrap_or_else(|| light_hex.clone());
            let current_val = if is_light_active {
                light_hex.clone()
            } else {
                dark_hex.clone()
            };
            let slug = css_var.trim_start_matches("--");
            if let Some(existing) = ds.reference_tokens.iter_mut().find(|t| t.css_var == *css_var) {
                existing.value = current_val;
                existing.mode_values.insert("Light".into(), light_hex.clone());
                existing.mode_values.insert("Dark".into(), dark_hex);
            } else {
                let mut tok = DesignToken::profile_token(
                    format!("shadcn-tok-{slug}"),
                    format!("color/{slug}"),
                    css_var.clone(),
                    "Theme",
                    "color",
                    current_val,
                    "Tema shadcn",
                );
                tok.mode_values.insert("Light".into(), light_hex.clone());
                tok.mode_values.insert("Dark".into(), dark_hex);
                ds.reference_tokens.push(tok);
            }
        }
        if let Some(r_px) = resolved.radius_px {
            let val = format!("{}px", r_px);
            if let Some(existing) = ds.reference_tokens.iter_mut().find(|t| t.css_var == "--radius") {
                existing.value = val;
            }
        }
        if allow_disk_sync && input.sync_to_code && resolved.preview.base_mismatch_warning.is_none() {
            if let Some(base) = resolved.preview.base.as_deref() {
                ds.primitives = if base == "base" {
                    "base-ui".into()
                } else {
                    "radix-ui".into()
                };
            }
        }
    }

    let mut synced_files = Vec::new();
    if allow_disk_sync && input.sync_to_code {
        if let Some(repo) = ws.target_repo_path.clone() {
            ws.design_systems.save_to_path(&repo)?;
            // Exact 1:1 write to src/styles/theme.css (NO complete_export color rewrites, NO @theme inline)
            let brand = ws.active_ds().brand_color.clone();
            let theme_css = format_exact_theme_css(&resolved, &brand);
            write_scoped_file(&repo, "src/styles/theme.css", &theme_css)
                .map_err(AppError::InvalidInput)?;
            synced_files.push("src/styles/theme.css".into());

            // Align `dark` class on `<html>` in index.html without touching other attributes
            if let Ok(index_path) = scoped_entry(&repo, "index.html") {
                if index_path.is_file() {
                    if let Ok(html) = std::fs::read_to_string(&index_path) {
                        let want_dark = !is_light_active;
                        let next_html = update_html_dark_class(&html, want_dark);
                        if next_html != html {
                            write_scoped_file(&repo, "index.html", &next_html)
                                .map_err(AppError::InvalidInput)?;
                            synced_files.push("index.html".into());
                        }
                    }
                }
            }

            // Update `style` and `iconLibrary` in components.json preserving `registries` and other fields
            if let Ok(comp_path) = scoped_entry(&repo, "components.json") {
                if comp_path.is_file() {
                    if let Ok(raw) = std::fs::read_to_string(&comp_path) {
                        if let Ok(mut parsed) = serde_json::from_str::<Value>(&raw) {
                            if let Some(obj) = parsed.as_object_mut() {
                                let style_slug = format!(
                                    "{}-{}",
                                    resolved.effective_base,
                                    resolved.preview.style.to_lowercase()
                                );
                                obj.insert("style".into(), Value::String(style_slug));
                                if let Some(ref icon_lib) = resolved.preview.icon_library {
                                    obj.insert(
                                        "iconLibrary".into(),
                                        Value::String(icon_lib.clone()),
                                    );
                                }
                                let pretty = serde_json::to_string_pretty(&parsed)?;
                                write_scoped_file(&repo, "components.json", &pretty)
                                    .map_err(AppError::InvalidInput)?;
                                synced_files.push("components.json".into());
                            }
                        }
                    }
                }
            }
        }
    }

    Ok((resolved.preview, synced_files))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::create_blank_document;
    use crate::figma::parser::{find_node, DocumentRole};
    use crate::workspace::project::{ProjectRequest, Source};
    use serde_json::json;

    #[test]
    fn parses_tweakcn_oklch_css_and_rejects_hostile_rules() {
        let ws = WorkspaceState::empty();
        let valid_css = r#"
:root {
  --background: oklch(1 0 0);
  --foreground: oklch(0.145 0 0);
  --primary: oklch(0.546 0.245 262.881);
  --primary-foreground: oklch(0.985 0 0);
  --radius: 0.625rem;
}
.dark {
  --background: oklch(0.145 0 0);
  --foreground: oklch(0.985 0 0);
  --primary: oklch(0.623 0.214 259.815);
  --primary-foreground: oklch(0.985 0 0);
}
"#;
        let preview = preview_theme(
            &ws,
            &ShadcnThemeInput {
                css: Some(valid_css.into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(preview.radius.as_deref(), Some("0.625rem"));
        assert!(preview.light_tokens.contains_key("--primary"));
        assert!(preview.dark_tokens.contains_key("--background"));

        let oversized = format!(":root {{ --primary: #fff; /* {} */ }}", "a".repeat(260 * 1024));
        for hostile in [
            ":root { --background: url(https://evil.invalid/x); }",
            "@import url('https://evil.invalid/a.css'); :root { --primary: #000; }",
            "body { display: none; }",
            ":root { --primary: #000; } */ </style><script>alert(1)</script>",
            oversized.as_str(),
        ] {
            assert!(
                preview_theme(
                    &ws,
                    &ShadcnThemeInput {
                        css: Some(hostile.into()),
                        ..Default::default()
                    },
                )
                .is_err(),
                "Expected rejection for hostile CSS: {hostile:.60}"
            );
        }
    }

    #[test]
    fn explicit_code_sync_writes_exact_colors_surfaces_wcag_warnings_and_toggles_html_dark_class() {
        let parent = tempfile::tempdir().unwrap();
        let store = crate::design_systems::DesignSystemStore::with_builtin_presets();
        let mut ws = ProjectRequest::Create {
            parent: parent.path().into(),
            name: "ThemeSync".into(),
            profile_id: "shadcn-ui".into(),
            source: Source::Blank {
                preset: crate::workspace::project::Preset::Desktop,
            },
        }
        .load(&store)
        .unwrap();
        let root = ws.target_repo_path.clone().unwrap();
        std::fs::write(
            root.join("components.json"),
            serde_json::to_string_pretty(&json!({
                "$schema": "https://ui.shadcn.com/schema.json",
                "style": "new-york",
                "rsc": false,
                "tsx": true,
                "tailwind": { "config": "", "css": "src/styles/index.css", "baseColor": "zinc", "cssVariables": true },
                "iconLibrary": "lucide",
                "aliases": { "components": "@/components", "ui": "@/components/ui", "utils": "@/lib/utils" },
                "registries": { "@acme": "https://acme.example/r/{name}.json" }
            }))
            .unwrap(),
        )
        .unwrap();

        let css = r#"
:root {
  --background: #ffffff;
  --foreground: #09090b;
  --input: #e4e4e7;
  --primary: #2563eb;
  --primary-foreground: #ffffff;
  --radius: 0.5rem;
}
.dark {
  --background: #09090b;
  --foreground: #fafafa;
  --primary: #3b82f6;
  --primary-foreground: #09090b;
}
"#;
        let input = ShadcnThemeInput {
            css: Some(css.into()),
            style: Some("nova".into()),
            icon_library: Some("tabler".into()),
            active_color_mode: Some("light".into()),
            sync_to_code: true,
            ..Default::default()
        };
        let (preview, synced) = apply_theme_to_workspace(&mut ws, &input, true).unwrap();
        assert!(
            preview
                .contrast_warnings
                .iter()
                .any(|w| w.contains("--input")),
            "expected WCAG warning for --input, got: {:?}",
            preview.contrast_warnings
        );
        assert!(synced.iter().any(|f| f == "src/styles/theme.css"));
        assert!(synced.iter().any(|f| f == "index.html"));
        assert!(synced.iter().any(|f| f == "components.json"));

        let theme_css = std::fs::read_to_string(root.join("src/styles/theme.css")).unwrap();
        assert!(theme_css.contains("--input: #e4e4e7;"), "exact color must be written 1:1:\n{theme_css}");
        assert!(!theme_css.contains("@theme inline"), "theme.css must not duplicate @theme inline");

        let index_html = std::fs::read_to_string(root.join("index.html")).unwrap();
        assert!(index_html.contains(r#"lang="pt-BR""#));
        assert!(!index_html.contains(r#"class="dark""#), "light mode must remove dark class:\n{index_html}");

        let comp_json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(root.join("components.json")).unwrap()).unwrap();
        assert_eq!(comp_json["style"], "radix-nova");
        assert_eq!(comp_json["iconLibrary"], "tabler");
        assert_eq!(comp_json["registries"]["@acme"], "https://acme.example/r/{name}.json");
    }

    #[test]
    fn theme_sync_preserves_the_local_components_on_both_bases() {
        let parent = tempfile::tempdir().unwrap();
        let store = crate::design_systems::DesignSystemStore::with_builtin_presets();
        for (profile, requested, expected, primitives) in [
            ("shadcn-ui", "base", "radix-maia", "radix-ui"),
            ("shadcn-base-ui", "radix", "base-maia", "base-ui"),
        ] {
            let mut ws = ProjectRequest::Create {
                parent: parent.path().into(),
                name: profile.into(),
                profile_id: profile.into(),
                source: Source::Blank {
                    preset: crate::workspace::project::Preset::Desktop,
                },
            }
            .load(&store)
            .unwrap();
            let root = ws.target_repo_path.clone().unwrap();
            let input = ShadcnThemeInput {
                style: Some("maia".into()),
                base: Some(requested.into()),
                sync_to_code: true,
                ..Default::default()
            };
            let (preview, _) = apply_theme_to_workspace(&mut ws, &input, true).unwrap();
            assert!(preview.base_mismatch_warning.is_some(), "{profile}");
            let raw = std::fs::read_to_string(root.join("components.json")).unwrap();
            let config: Value = serde_json::from_str(&raw).unwrap();
            assert_eq!(config["style"], expected);
            assert_eq!(ws.active_ds().primitives, primitives);
        }
    }

    #[test]
    fn apply_theme_works_on_imported_fig_without_shadcn_library_and_supports_undo() {
        let mut ws = WorkspaceState::empty();
        ws.design_systems.set_active("shadcn-ui").unwrap();
        let mut screen = create_blank_document("Telas.fig".into(), DocumentRole::Screen, Some("desktop"));
        let frame_id = screen.pages[0].children[0].id.clone();
        screen.pages[0].children[0]
            .bound_variables
            .insert("fill".into(), "color/background".into());
        screen.pages[0].children[0].fills[0].bound_variable = Some("color/background".into());
        let before_hex = screen.pages[0].children[0].fills[0]
            .color
            .as_ref()
            .unwrap()
            .to_hex();
        let screen_id = screen.id.clone();
        ws.documents.push(screen);

        let input = ShadcnThemeInput {
            css: Some(":root { --background: #f8fafc; } .dark { --background: #020617; }".into()),
            style: Some("lyra".into()),
            active_color_mode: Some("light".into()),
            sync_to_code: false,
            ..Default::default()
        };
        apply_theme_to_workspace(&mut ws, &input, false).unwrap();
        assert!(ws.documents[0].variable_collections.iter().any(|c| c.name == "Theme"));
        let after_hex = find_node(&ws.documents[0], &frame_id).unwrap().fills[0]
            .color
            .as_ref()
            .unwrap()
            .to_hex();
        assert_eq!(after_hex, "#F8FAFC");

        // Undo restores variables & frame color cleanly
        assert!(ws
            .history
            .get_or_create(&screen_id)
            .undo(&mut ws.documents[0]));
        let reverted_hex = find_node(&ws.documents[0], &frame_id).unwrap().fills[0]
            .color
            .as_ref()
            .unwrap()
            .to_hex();
        assert_eq!(reverted_hex, before_hex);
    }

    #[test]
    fn tweakcn_parser_unwraps_layer_base_and_tracks_multi_doc_screen_history() {
        let css = r#"
        @layer base {
            :root {
                --background: #ffffff;
                --primary: oklch(0.55 0.22 260);
                --radius: 0.75rem;
            }
            .dark {
                --background: #09090b;
                --primary: oklch(0.7 0.2 260);
            }
        }
        "#;
        let parsed = parse_tweakcn_css(css).unwrap();
        assert_eq!(parsed.light_colors["--background"].1, "#FFFFFF");
        assert_eq!(parsed.dark_colors["--background"].1, "#09090B");
        assert_eq!(parsed.radius.as_ref().map(|(s, _)| s.as_str()), Some("0.75rem"));

        let parent = tempfile::tempdir().unwrap();
        let store = crate::design_systems::DesignSystemStore::with_builtin_presets();
        let mut ws = ProjectRequest::Create {
            parent: parent.path().into(),
            name: "MultiDocTheme".into(),
            profile_id: "shadcn-ui".into(),
            source: Source::Blank {
                preset: crate::workspace::project::Preset::Desktop,
            },
        }
        .load(&store)
        .unwrap();
        let screen_id = ws
            .documents
            .iter()
            .find(|d| d.role == DocumentRole::Screen)
            .unwrap()
            .id
            .clone();
        assert!(!ws.history.get_or_create(&screen_id).dirty);

        // Apply Lyra + Light with sync_to_code=false: screen doc must be dirty + undoable, and radius stays 0rem!
        let input = ShadcnThemeInput {
            css: Some(css.into()),
            style: Some("lyra".into()),
            active_color_mode: Some("light".into()),
            base: Some("base".into()),
            sync_to_code: false,
            ..Default::default()
        };
        let (preview, synced) = apply_theme_to_workspace(&mut ws, &input, true).unwrap();
        assert_eq!(preview.radius.as_deref(), Some("0rem"));
        assert!(synced.is_empty());
        assert_eq!(ws.active_ds().primitives, "radix-ui");
        assert!(ws.history.get_or_create(&screen_id).dirty);
        assert!(!ws.history.get_or_create(&screen_id).undo_stack.is_empty());
        assert!(!ws.history.get_or_create(&screen_id).mutated_node_ids.is_empty());
    }
}
