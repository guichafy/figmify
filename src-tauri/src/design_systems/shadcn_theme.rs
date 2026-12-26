//! Dynamic theming engine for shadcn/ui:
//! - Safe offline parser for `tweakcn` / shadcn CSS (`:root`, `.dark`, `@theme inline`) with OKLCH/HSL/RGB/HEX
//! - Offline presets & URL/flag parser for `shadcn/ui Create` (8 styles, 5 base colors, 10 accents)
//! - WCAG contrast preview warnings & Radix vs Base UI mismatch guardrail
//! - Undoable Canvas variable update + explicit 1:1 Code sync (`theme.css`, `index.html`, `components.json`)

use crate::acp::files::scoped_entry;
use crate::editor::library::execute_in_workspace;
use crate::editor::ops::{EditorOp, VariableUpdate};
use crate::editor::TransactionRequest;
use crate::error::{AppError, AppResult};
use crate::figma::parser::{DocumentRole, VariableCollection, VariableMode};
use crate::figma::shadcn_kit::{
    shadcn_style_values, SHADCN_STYLES,
};
#[cfg(test)]
use crate::figma::shadcn_kit::{
    SHADCN_THEME_COLLECTION_ID,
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

mod current;
mod import;
use import::{parse_preset_text, parse_tweakcn_css};
pub use import::{parse_theme_import, ThemeImportKind, ThemeImportResult};
mod plan;
mod presets;
pub(crate) mod saved;
mod studio;
mod sync;
pub(crate) use sync::{reconcile_theme_history, PendingThemeReferences};
use plan::{prepare_theme, ThemePlan};

pub use current::{theme_context, theme_dialog_context, ThemeContext, ThemeDialogContext};
pub use studio::{RadiusSource, ThemeMetrics};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShadcnThemeInput {
    pub saved: Option<saved::SavedValues>,
    pub doc_id: Option<String>,
    pub frame_id: Option<String>,
    pub source_revision: Option<String>,
    #[serde(default)]
    pub edits: Vec<String>,
    pub metric_overrides: Option<BTreeMap<String, f64>>,
    pub site_mode: Option<String>,
    pub css: Option<String>,
    pub font: Option<String>,
    pub shadow: Option<u8>,
    pub preset_text: Option<String>,
    pub style: Option<String>,
    pub base_color: Option<String>,
    pub accent_theme: Option<String>,
    pub radius: Option<String>,
    pub radius_source: Option<RadiusSource>,
    pub icon_library: Option<String>,
    pub base: Option<String>,
    pub active_color_mode: Option<String>,
    #[serde(default)]
    pub sync_to_code: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShadcnThemePreview {
    pub shadow: Option<u8>,
    pub metrics: ThemeMetrics,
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
    pub affected_frames: Vec<plan::AffectedFrame>,
    pub profile_changes: Vec<studio::ThemeChange>,
    pub css_declarations: String,
    pub code_review: Option<sync::CodeReview>,
    pub review_id: String,
    pub requires_review: bool,
    pub warnings: Vec<String>,
    pub contrast_pairs: Vec<studio::ContrastPair>,
    pub contrast_warnings: Vec<String>,
    pub base_mismatch_warning: Option<String>,
    pub ignored_tokens: Vec<String>,
}

struct ResolvedTheme {
    context: Option<ThemeContext>,
    preview: ShadcnThemePreview,
    style_updates: BTreeMap<String, String>,
    density_updates: BTreeMap<&'static str, f64>,
    change_style: bool,
    change_radius: bool,
    /// Exact CSS strings to write in `:root` (may be oklch/hsl/hex as provided).
    light_css: BTreeMap<String, String>,
    /// Exact CSS strings to write in `.dark`.
    dark_css: BTreeMap<String, String>,
    code_style: Option<String>,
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

fn local_component_base(repo: &Path) -> Option<&'static str> {
    // A registry can add the other package without replacing the project's Button.
    let read = |path| crate::dev_server::read_limited(&scoped_entry(repo, path).ok()?).ok();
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
    let context = input.source_revision.as_ref().map(|_| {
        theme_context(ws, input.doc_id.as_deref(), input.frame_id.as_deref())
    }).transpose()?;
    resolve_with_context(ws, input, context)
}

fn resolve_with_context(
    ws: &WorkspaceState,
    input: &ShadcnThemeInput,
    context: Option<ThemeContext>,
) -> AppResult<ResolvedTheme> {
    let edited = context.as_ref().map(|ctx| current::edited_input(input, ctx)).transpose()?;
    let input = edited.as_ref().unwrap_or(input);
    let from_preset = input
        .preset_text
        .as_deref()
        .map(parse_preset_text)
        .unwrap_or_default();

    let style_request = input.style.as_deref().or(from_preset.style.as_deref());
    let style = match (&context, style_request) {
        (Some(ctx), None) => ctx.style.clone(),
        _ => canonical_style(style_request)?,
    };
    let icon_library = canonical_icon_library(
        input
            .icon_library
            .as_deref()
            .or(from_preset.icon_library.as_deref()),
    )?;
    let requested_base = canonical_base(input.base.as_deref().or(from_preset.base.as_deref()))?;
    let base_color = input.base_color.as_deref().or(from_preset.base_color.as_deref());
    let accent = input.accent_theme.as_deref().or(from_preset.accent_theme.as_deref());
    let replace = input.edits.iter().any(|edit| edit == "replace");
    if let Some(saved) = &input.saved {
        saved.validate()?;
    }
    let (mut light_css, mut dark_css) = if let Some(saved) = &input.saved {
        (saved.light_tokens.clone(), saved.dark_tokens.clone())
    } else if let Some(ctx) = context.as_ref().filter(|_| !replace) {
        (ctx.light_tokens.clone(), ctx.dark_tokens.clone())
    } else {
        let mut light = BTreeMap::new();
        let mut dark = BTreeMap::new();
        for (key, l, d) in SHADCN_SEMANTIC_DEFAULTS {
            light.insert((*key).into(), (*l).into());
            dark.insert((*key).into(), (*d).into());
        }
        (light, dark)
    };
    let mut base_values = base_color.map(base_color_overrides).unwrap_or_default();
    let mut accent_values = accent.map(accent_theme_overrides).unwrap_or_default();
    if context.is_some() {
        // Zinc and Default had no overrides when the initial palette was always Zinc.
        let accent_key = |key: &str| matches!(key,
            "--primary" | "--primary-foreground" | "--ring" |
            "--sidebar-primary" | "--sidebar-primary-foreground" | "--sidebar-ring");
        if base_color.is_some_and(|name| name.eq_ignore_ascii_case("zinc")) {
            base_values.extend(SHADCN_SEMANTIC_DEFAULTS.iter().copied().filter(|(key, _, _)| {
                !key.starts_with("--chart-") && !key.starts_with("--destructive")
            }));
        }
        if accent.is_none() {
            base_values.retain(|(key, _, _)| !accent_key(key));
        } else if accent.is_some_and(|name| name.eq_ignore_ascii_case("default")) {
            accent_values.extend(SHADCN_SEMANTIC_DEFAULTS.iter().copied().filter(|(key, _, _)| {
                accent_key(key) && !base_values.iter().any(|(k, _, _)| k == key)
            }));
        }
    }
    for (key, light, dark) in base_values.into_iter().chain(accent_values) {
        light_css.insert(key.into(), light.into());
        dark_css.insert(key.into(), dark.into());
    }
    let as_hex = |values: &BTreeMap<String, String>| -> BTreeMap<String, String> {
        values.iter().map(|(key, value)| (key.clone(), value.to_uppercase())).collect()
    };
    let mut light_hex = as_hex(&light_css);
    let mut dark_hex = as_hex(&dark_css);

    let doc = match &context {
        Some(ctx) => ws.documents.iter().find(|d| Some(&d.id) == ctx.target_doc_id.as_ref()),
        None => studio::target(ws).map(|i| &ws.documents[i]),
    };
    let styles = doc.and_then(|d| d.variable_collections.iter().find(|c| match &context {
        Some(ctx) => Some(&c.id) == ctx.style_collection_id.as_ref(),
        None => c.name.eq_ignore_ascii_case("Style"),
    }));
    let modes = context.as_ref().map(|ctx| ctx.modes.clone()).unwrap_or_default();
    let original = current::style_values(doc, styles, modes, &style);
    let mut metrics = original.metrics.clone();
    let saved_metrics = input.saved.as_ref().filter(|s| s.style == style).map(|s| &s.metrics);
    let mut density = BTreeMap::new();
    if let Some(m) = saved_metrics {
        for (key, px) in [
            ("spacingControlX", m.spacing_control_x), ("spacingControlY", m.spacing_control_y),
            ("spacingCard", m.spacing_card), ("spacingGap", m.spacing_gap),
            ("sizeControlSm", m.size_control_sm), ("sizeControlMd", m.size_control_md),
            ("sizeControlLg", m.size_control_lg),
        ] {
            density.insert(key.to_owned(), px);
        }
    }
    density.extend(input.metric_overrides.clone().unwrap_or_default());
    let density_updates = metrics.apply_density(Some(&density))?;
    let mut radius = None;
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
        radius = parsed.radius;
        ignored_tokens = parsed.ignored;
    }

    let locked = style.eq_ignore_ascii_case("Lyra");
    if locked || input.radius_source == Some(RadiusSource::Style) {
        let defaults = ThemeMetrics::resolve(&style, |_| None);
        metrics.radius_control = defaults.radius_control;
        metrics.radius_card = defaults.radius_card;
        metrics.radius_badge = defaults.radius_badge;
        radius = None;
    } else {
        if let Some(m) = saved_metrics {
            metrics.radius_control = m.radius_control;
            metrics.radius_card = m.radius_card;
            metrics.radius_badge = m.radius_badge;
        }
        if let Some(raw) = input.radius.as_deref()
            .or_else(|| if radius.is_none() { from_preset.radius.as_deref() } else { None })
            .filter(|r| !r.trim().is_empty())
        {
            radius = Some(parse_radius_px(raw).ok_or_else(|| AppError::InvalidInput(format!(
                "Raio inválido: `{raw}`. Use valores como `0`, `0.5rem`, `0.625rem` ou `8px`."
            )))?);
        }
        if let Some((_, px)) = radius {
            metrics.set_radius(px);
        }
    }
    let radius_str = radius.clone().map(|(raw, _)| raw)
        .unwrap_or_else(|| format!("{}rem", metrics.radius_control / 16.));

    let local_base = context.as_ref().map(|ctx| ctx.base.as_str())
        .or_else(|| ws.target_repo_path.as_deref().and_then(local_component_base));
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
    let code_style = style_request.map(|_| format!("{effective_base}-{}", style.to_lowercase()));

    let reset_font = context.is_some() && input.edits.iter().any(|field| field == "font");
    let font = input.font.clone().or_else(|| {
        reset_font.then(|| ThemeMetrics::resolve(&style, |_| None).font_sans)
    });
    if let Some(font) = &font {
        metrics.font_sans = font.clone();
    }
    // An inherited font or shadow may be an alias. Only explicit edits can replace it.
    let style_updates = studio::style_tokens(&ShadcnThemeInput {
        font,
        shadow: input.shadow,
        ..Default::default()
    })?;
    let mut style_tokens = studio::style_tokens(&ShadcnThemeInput {
        font: Some(original.metrics.font_sans.clone()).filter(|font| studio::supported_font(font)),
        shadow: original.shadow,
        ..Default::default()
    })?;
    style_tokens.extend(style_updates.clone());
    let change_style = context.is_none() || style_request.is_some();
    let change_radius = saved_metrics.is_some() || radius.is_some() || input.radius_source == Some(RadiusSource::Style)
        || (change_style && locked);
    let preview = ShadcnThemePreview {
            shadow: input.shadow.or(original.shadow),
            css_declarations: String::new(),
            code_review: None,
            review_id: String::new(),
            requires_review: false,
            affected_frames: vec![],
            profile_changes: vec![],
            warnings: vec![],
            style_tokens,
            light_css: light_css.clone(),
            dark_css: dark_css.clone(),
            changes: Vec::new(),
            style,
            icon_library,
            base: requested_base,
            radius: Some(radius_str),
            metrics,
            light_tokens: light_hex,
            dark_tokens: dark_hex,
            contrast_pairs: vec![],
            contrast_warnings: vec![],
            base_mismatch_warning,
            ignored_tokens,
    };
    Ok(ResolvedTheme {
        change_style,
        change_radius,
        context,
        preview,
        style_updates,
        density_updates,
        light_css,
        dark_css,
        code_style,
    })
}

pub fn preview_theme(
    ws: &WorkspaceState,
    input: &ShadcnThemeInput,
) -> AppResult<ShadcnThemePreview> {
    Ok(prepare_theme(ws, input)?.resolved.preview)
}

fn format_exact_theme_css(resolved: &ResolvedTheme, brand_color: &str) -> String {
    let brand_color = if brand_color.starts_with('#') && Color::parse(brand_color).is_some() {
        brand_color
    } else {
        "#6366F1"
    };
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

#[cfg(test)]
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
    let mut input = input.clone();
    input.sync_to_code &= allow_disk_sync;
    let plan = plan::prepare_theme_as(ws, &input, custom_label, source)?;
    publish_theme(ws, plan)
}

pub fn apply_reviewed_theme(
    ws: &mut WorkspaceState,
    input: &ShadcnThemeInput,
    review_id: &str,
) -> AppResult<(ShadcnThemePreview, Vec<String>)> {
    let plan = prepare_theme(ws, input)?;
    if input.source_revision.is_none() || plan.resolved.preview.review_id != review_id {
        return Err(AppError::InvalidInput("O tema mudou. Atualize a revisão antes de aplicar.".into()));
    }
    publish_theme(ws, plan)
}

fn publish_theme(
    ws: &mut WorkspaceState,
    plan: ThemePlan,
) -> AppResult<(ShadcnThemePreview, Vec<String>)> {
    let resolved = plan.resolved;
    let synced_files = match plan.code_sync {
        Some(sync) => sync.publish()?,
        None if resolved.preview.code_review.is_some() => {
            return Err(AppError::InvalidInput("Sincronização indisponível. Desmarque a opção para aplicar apenas ao Canvas.".into()));
        }
        None => Vec::new(),
    };
    sync::record_publication(ws, &resolved);
    ws.documents = plan.documents;
    ws.history = plan.history;
    ws.design_systems = plan.design_systems;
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
    fn opens_existing_theme_without_changes() {
        let bytes = crate::figma::shadcn_kit::generate_shadcn_design_system_fig().unwrap();
        let (library, _) = crate::figma::parser::parse_fig_bytes_with_archive(
            &bytes, None, "Biblioteca.ds.fig".into(), DocumentRole::DesignSystem,
        ).unwrap();
        for prefix in ["", "other-"] {
            let mut ws = WorkspaceState::empty();
            let mut doc = library.clone();
            for col in &mut doc.variable_collections {
                col.id.insert_str(0, prefix);
                col.default_mode_id.insert_str(0, prefix);
                for mode in &mut col.modes {
                    mode.mode_id.insert_str(0, prefix);
                }
            }
            for var in &mut doc.variables {
                var.collection_id.insert_str(0, prefix);
                var.mode_values = var.mode_values.drain()
                    .map(|(id, value)| (format!("{prefix}{id}"), value)).collect();
            }
            let mut screen = create_blank_document("Telas.fig".into(), DocumentRole::Screen, None);
            screen.pages[0].active_modes.insert(format!("{prefix}10:1"), format!("{prefix}10:11"));
            screen.pages[0].children[0].active_modes.insert(format!("{prefix}10:2"), format!("{prefix}10:23"));
            ws.documents = vec![doc, screen];
            let screen = &ws.documents[1];
            let ctx = theme_context(&ws, Some(&screen.id), Some("1:10")).unwrap();
            assert_eq!(ctx.color_mode, "light");
            let input = ShadcnThemeInput {
                doc_id: ctx.doc_id, frame_id: ctx.frame_id,
                source_revision: Some(ctx.source_revision),
                base_color: Some("neutral".into()),
                ..Default::default()
            };
            let preview = preview_theme(&ws, &input).unwrap();
            assert!(preview.changes.is_empty());
            assert_eq!(preview.style, "Maia");
            assert_eq!(preview.radius.as_deref(), Some("0.875rem"));
            let mut edit = input.clone();
            edit.edits = vec!["css".into()];
            edit.css = Some(":root { --primary: #123456; }".into());
            let (result, _) = apply_theme_to_workspace(&mut ws, &edit, false).unwrap();
            assert_eq!(result.changes.len(), 1);
            let reopened = theme_context(&ws, input.doc_id.as_deref(), input.frame_id.as_deref()).unwrap();
            assert_eq!(reopened.style, "Maia");
            assert_eq!(reopened.color_mode, "light");
            assert_eq!(reopened.light_tokens["--primary"], "#123456");
            assert_eq!(reopened.dark_tokens, preview.dark_tokens);
            assert!(preview_theme(&ws, &edit).is_err());
        }
    }

    #[test]
    fn explicit_palette_edits_keep_unrelated_values_and_validate_the_profile() {
        let mut ws = WorkspaceState::empty();
        let ds = ws.active_ds_mut();
        for (key, value) in [("--primary", "#123456"), ("--card", "#AABBCC")] {
            let token = ds.reference_tokens.iter_mut().find(|t| t.css_var == key).unwrap();
            token.mode_values.insert("Light".into(), value.into());
        }
        let ctx = theme_context(&ws, None, None).unwrap();
        let mut input = ShadcnThemeInput {
            source_revision: Some(ctx.source_revision),
            edits: vec!["baseColor".into()],
            base_color: Some("zinc".into()),
            accent_theme: Some("default".into()),
            ..Default::default()
        };
        let preview = preview_theme(&ws, &input).unwrap();
        assert_eq!(preview.light_tokens["--primary"], "#123456");
        assert_eq!(preview.light_tokens["--card"], "#FFFFFF");
        input.edits = vec!["accentTheme".into()];
        let preview = preview_theme(&ws, &input).unwrap();
        assert_eq!(preview.light_tokens["--primary"], "#18181B");
        assert_eq!(preview.light_tokens["--card"], "#AABBCC");
        ws.active_ds_mut().brand_color = "#CC8844".into();
        assert!(preview_theme(&ws, &input).is_err());
    }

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
