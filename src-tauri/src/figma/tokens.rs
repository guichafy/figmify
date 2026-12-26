//! W3C Design Tokens Community Group (DTCG) extractor, exporter (JSON / CSS / Tailwind v4),
//! 3-tier Figma token resolver (Variables -> Styles -> Observed layers), and Drift Detector.

use crate::design_systems::{DesignSystemTokenConfig, TokenMappingEntry};
use crate::editor::modes::VariableEnv;
use crate::figma::css::{css_value, is_length, is_name};
use crate::figma::parser::{extract_variable_alias_guid, FigNode, ParsedFigDocument, RgbaColor};
use crate::workspace::web_app::color::Color;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

fn default_source_kind() -> String {
    "figma_variable".into()
}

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
    /// Document ID owning this variable or style (for live editing via EditorOp)
    #[serde(default)]
    pub source_doc_id: Option<String>,
    /// Variable collection ID in the owning document (for Figma variables)
    #[serde(default)]
    pub collection_id: Option<String>,
    /// Raw Figma variable value type ("COLOR" | "FLOAT" | "STRING" | "BOOLEAN")
    #[serde(default)]
    pub raw_value_type: Option<String>,
    /// figma_variable | figma_style | inferred_layer | profile | repo
    #[serde(default = "default_source_kind")]
    pub source_kind: String,
    /// Resolved mode values keyed by readable mode name (e.g. "Light" -> "#FFFFFF", "Dark" -> "#09090B")
    #[serde(default)]
    pub mode_values: BTreeMap<String, String>,
    /// Target variable name when resolved through a Figma VARIABLE_ALIAS
    #[serde(default)]
    pub alias_of: Option<String>,
    /// Mapped code token identifier from the active Design System's `token_config`
    #[serde(default)]
    pub mapped_code_token: Option<String>,
    /// Optional usage hint from the active Design System (e.g. "bg-primary", "theme.palette.primary.main")
    #[serde(default)]
    pub usage_hint: Option<String>,
    /// Seen in a screen of the open documents. Never saved with a profile.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_use: bool,
}

impl DesignToken {
    pub fn profile_token(
        id: impl Into<String>,
        name: impl Into<String>,
        css_var: impl Into<String>,
        collection: impl Into<String>,
        token_type: impl Into<String>,
        value: impl Into<String>,
        source_doc: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            css_var: css_var.into(),
            collection: collection.into(),
            token_type: token_type.into(),
            value: value.into(),
            source_doc: source_doc.into(),
            source_doc_id: None,
            collection_id: None,
            raw_value_type: None,
            source_kind: "profile".into(),
            mode_values: BTreeMap::new(),
            alias_of: None,
            mapped_code_token: None,
            usage_hint: None,
            in_use: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObservedLayerToken {
    /// color | typography | radius | spacing
    pub kind: String,
    pub value: String,
    pub count: usize,
    pub roles: Vec<String>,
    pub sample_layers: Vec<String>,
    pub suggested_css_var: String,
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
    #[serde(default)]
    pub observed_tokens: Vec<ObservedLayerToken>,
    pub dtcg_json: String,
    pub css_variables: String,
    pub tailwind_theme: String,
    #[serde(default)]
    pub shadcn_css: String,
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
    extract_design_tokens_with_config(documents, &[], None)
}

/// Extract Design Tokens combining `.fig` variables/styles with active Design System reference tokens.
pub fn extract_design_tokens_with_profile(
    documents: &[ParsedFigDocument],
    profile_reference_tokens: &[DesignToken],
) -> TokenExportBundle {
    extract_design_tokens_with_config(documents, profile_reference_tokens, None)
}

/// Extract Design Tokens across all 3 tiers (Figma Variables -> Figma Styles -> Observed layers),
/// combined with the active Design System's reference tokens and `token_config` mappings.
pub fn extract_design_tokens_with_config(
    documents: &[ParsedFigDocument],
    profile_reference_tokens: &[DesignToken],
    token_config: Option<&DesignSystemTokenConfig>,
) -> TokenExportBundle {
    let mut tokens: Vec<DesignToken> = Vec::new();
    let mut seen_vars: HashSet<String> = HashSet::new();
    let mappings = token_config
        .map(|cfg| cfg.mappings.as_slice())
        .unwrap_or(&[]);

    // Tier 1: Real Figma Variables decoded from open `.fig` documents (with aliases & modes).
    for doc in documents {
        let mode_names = build_mode_name_map(doc);
        let mut aliases = None;
        for var in &doc.variables {
            let css_var = normalize_css_var(&var.name);
            if !seen_vars.insert(css_var.clone()) {
                continue;
            }
            let mut display_value = |raw: &Value, mode: Option<&str>| {
                let resolved = extract_variable_alias_guid(raw).and_then(|_| {
                    let env = aliases
                        .get_or_insert_with(|| VariableEnv::from_documents(std::slice::from_ref(doc)));
                    // No frame is selected here. Other collections use their own defaults.
                    let mut modes = HashMap::new();
                    if let Some(id) = mode {
                        modes.insert(var.collection_id.clone(), id.to_owned());
                    }
                    env.resolve_value(&var.id, &modes, None)
                });
                format_variable_value(&var.value_type, resolved.as_ref().unwrap_or(raw))
            };
            let (token_type, value) = display_value(&var.value, None);
            let mut mode_values = BTreeMap::new();
            for (raw_mode_id, raw_val) in &var.mode_values {
                let mode_label = mode_names
                    .get(raw_mode_id)
                    .cloned()
                    .unwrap_or_else(|| raw_mode_id.clone());
                let (_, formatted) = display_value(raw_val, Some(raw_mode_id));
                mode_values.insert(mode_label, formatted);
            }
            let mapping = find_token_mapping(mappings, &var.name, &css_var);
            tokens.push(DesignToken {
                id: var.id.clone(),
                name: var.name.clone(),
                css_var,
                collection: var.collection_name.clone(),
                token_type,
                value,
                source_doc: doc.name.clone(),
                source_doc_id: Some(doc.id.clone()),
                collection_id: Some(var.collection_id.clone()),
                raw_value_type: Some(var.value_type.clone()),
                source_kind: "figma_variable".into(),
                mode_values,
                alias_of: var.alias_target.clone(),
                mapped_code_token: mapping.map(|m| m.code_token.clone()),
                usage_hint: mapping.and_then(|m| m.usage_hint.clone()),
                in_use: false,
            });
        }
    }

    // Tier 2: Local Figma Paint/Text Styles (`FILL` and `TEXT`) from open `.fig` documents.
    for doc in documents {
        for style in &doc.styles {
            let css_var = normalize_css_var(&style.name);
            if !seen_vars.insert(css_var.clone()) {
                continue;
            }
            let (token_type, value, collection) = match style.style_type.as_str() {
                "FILL" => (
                    "color".to_string(),
                    style.value.as_str().unwrap_or("#000000").to_string(),
                    "Estilos de cor".to_string(),
                ),
                "TEXT" => {
                    let css = style
                        .value
                        .get("css")
                        .and_then(|v| v.as_str())
                        .map(str::to_owned)
                        .unwrap_or_else(|| style.value.to_string());
                    (
                        "typography".to_string(),
                        css,
                        "Estilos de texto".to_string(),
                    )
                }
                _ => continue,
            };
            let mapping = find_token_mapping(mappings, &style.name, &css_var);
            tokens.push(DesignToken {
                id: style.id.clone(),
                name: style.name.clone(),
                css_var,
                collection,
                token_type,
                value,
                source_doc: doc.name.clone(),
                source_doc_id: Some(doc.id.clone()),
                collection_id: None,
                raw_value_type: None,
                source_kind: "figma_style".into(),
                mode_values: BTreeMap::new(),
                alias_of: None,
                mapped_code_token: mapping.map(|m| m.code_token.clone()),
                usage_hint: mapping.and_then(|m| m.usage_hint.clone()),
                in_use: false,
            });
        }
    }

    // Profile Reference Tokens (active DS baseline — never masks real `.fig` tokens).
    for tok in profile_reference_tokens {
        if !seen_vars.insert(tok.css_var.clone()) {
            continue;
        }
        let mut cloned = tok.clone();
        if cloned.source_kind.is_empty() || cloned.source_kind == "figma_variable" {
            cloned.source_kind = "profile".into();
        }
        if let Some(mapping) = find_token_mapping(mappings, &cloned.name, &cloned.css_var) {
            cloned.mapped_code_token = Some(mapping.code_token.clone());
            cloned.usage_hint = mapping.usage_hint.clone();
        }
        tokens.push(cloned);
    }

    // Tier 3: Deterministic summary of recurring values observed directly on visible layers
    // (critical fallback for `.fig` files without Variables/Styles and `Cmd+V` clipboard pastes).
    let observed_tokens = collect_observed_layer_tokens(documents);

    let mut bundle = TokenExportBundle {
        dtcg_json: String::new(),
        css_variables: String::new(),
        tailwind_theme: String::new(),
        shadcn_css: String::new(),
        observed_tokens,
        tokens,
    };
    let every: Vec<_> = bundle.tokens.iter().collect();
    let formats = Formats::of(&every, token_config);
    bundle.set_formats(formats);
    bundle
}

struct Formats {
    dtcg_json: String,
    css_variables: String,
    tailwind_theme: String,
    shadcn_css: String,
}

impl Formats {
    fn of(tokens: &[&DesignToken], config: Option<&DesignSystemTokenConfig>) -> Self {
        // A linked token takes the place of the one that already had that name.
        let linked: HashSet<&str> = tokens.iter().filter_map(|token| token.mapped_code_token.as_deref()).collect();
        let tokens: Vec<_> = tokens
            .iter()
            .copied()
            .filter(|token| token.mapped_code_token.is_some() || !linked.contains(token.css_var.as_str()))
            .collect();
        let tokens = tokens.as_slice();
        Self {
            dtcg_json: build_dtcg_json(tokens),
            css_variables: build_css_variables(tokens, config),
            tailwind_theme: build_tailwind_v4_theme(tokens, config),
            shadcn_css: build_shadcn_css(tokens),
        }
    }
}

impl TokenExportBundle {
    fn set_formats(&mut self, formats: Formats) {
        self.dtcg_json = formats.dtcg_json;
        self.css_variables = formats.css_variables;
        self.tailwind_theme = formats.tailwind_theme;
        self.shadcn_css = formats.shadcn_css;
    }

    /// Marks the tokens that the screens show and returns the ones worth exporting: those, the linked
    /// ones and the ones that the profile or shadcn/ui define, which the components read by name.
    /// Without any token in use, as in a library or in a pasted frame, all of them stay.
    pub fn mark_in_use(&mut self, used: &HashSet<String>, reference_tokens: &[DesignToken]) -> Vec<DesignToken> {
        for token in &mut self.tokens {
            token.in_use = used.contains(&token.css_var);
        }
        if !self.tokens.iter().any(|token| token.in_use) {
            return self.tokens.clone();
        }
        let needed: HashSet<&str> = reference_tokens
            .iter()
            .map(|token| token.css_var.as_str())
            .chain(crate::workspace::web_app::scheme::SHADCN_SEMANTIC_DEFAULTS.iter().map(|(name, _, _)| *name))
            .collect();
        self.tokens
            .iter()
            .filter(|token| {
                token.in_use
                    || token.mapped_code_token.is_some()
                    || token.source_kind == "profile"
                    || needed.contains(token.css_var.as_str())
            })
            .cloned()
            .collect()
    }

    /// Writes the formats again with only these tokens. The list keeps all of them.
    pub fn export_only(&mut self, tokens: &[DesignToken], config: Option<&DesignSystemTokenConfig>) {
        self.set_formats(Formats::of(&tokens.iter().collect::<Vec<_>>(), config));
    }
}

fn in_rem(value: &str) -> Option<String> {
    match value.strip_suffix("px").and_then(|number| number.trim().parse::<f64>().ok()) {
        Some(px) => Some(format!("{}rem", (px / 16.0 * 1000.0).round() / 1000.0)),
        None => (!value.trim().is_empty()).then(|| value.to_owned()),
    }
}

/// Emit standalone `tweakcn` / shadcn Tailwind v4 CSS (`:root`, `.dark`, `@theme inline`).
fn build_shadcn_css(tokens: &[&DesignToken]) -> String {
    let mut light_map: BTreeMap<String, String> = BTreeMap::new();
    let mut dark_map: BTreeMap<String, String> = BTreeMap::new();
    for (css_var, l, d) in crate::workspace::web_app::scheme::SHADCN_SEMANTIC_DEFAULTS {
        light_map.insert((*css_var).into(), l.to_uppercase());
        dark_map.insert((*css_var).into(), d.to_uppercase());
    }
    let stripped = |name: &str| match name.strip_prefix("--color-") {
        Some(rest) => format!("--{rest}"),
        None => name.to_owned(),
    };
    let in_mode = |tok: &DesignToken, mode: &str| {
        tok.mode_values.iter().find(|(name, _)| name.eq_ignore_ascii_case(mode)).map(|(_, value)| value.clone())
    };
    let mut radius = String::from("0.5rem");
    let (linked, named): (Vec<&DesignToken>, Vec<&DesignToken>) =
        tokens.iter().copied().partition(|tok| tok.mapped_code_token.is_some());
    for tok in named {
        let name = stripped(&tok.css_var);
        if name == "--radius" || tok.name.eq_ignore_ascii_case("radius/control") {
            radius = in_rem(&tok.value).unwrap_or(radius);
            continue;
        }
        if light_map.contains_key(&name) {
            if let Some(value) = in_mode(tok, "light") {
                light_map.insert(name.clone(), value);
            }
            if let Some(value) = in_mode(tok, "dark") {
                dark_map.insert(name, value);
            } else if tok.mode_values.is_empty() {
                dark_map.insert(name, tok.value.clone());
            }
        }
    }
    // What a person linked wins over a token that only has the same name. Files with a single mode
    // describe one page, so its background says which of the two sides the values are for.
    let target = |tok: &DesignToken| tok.mapped_code_token.as_deref().map(stripped).unwrap_or_default();
    let single_is_dark = linked
        .iter()
        .find(|tok| target(tok) == "--background")
        .and_then(|tok| Color::parse(&tok.value))
        .is_some_and(|background| !background.is_light());
    for tok in linked {
        let name = target(tok);
        if name == "--radius" {
            radius = in_rem(&tok.value).unwrap_or(radius);
            continue;
        }
        if !light_map.contains_key(&name) {
            continue;
        }
        let (light, dark) = (in_mode(tok, "light"), in_mode(tok, "dark"));
        if light.is_none() && dark.is_none() {
            let side = if single_is_dark { &mut dark_map } else { &mut light_map };
            side.insert(name, tok.value.clone());
            continue;
        }
        if let Some(value) = light {
            light_map.insert(name.clone(), value);
        }
        if let Some(value) = dark {
            dark_map.insert(name, value);
        }
    }

    let mut lines = vec![
        format!("{EXPORT_HEADER} — shadcn/ui + tweakcn Tailwind v4 theme */"),
        ":root {".to_string(),
        format!("  --radius: {};", css_value(&radius)),
    ];
    for (k, v) in &light_map {
        lines.push(format!("  {k}: {};", css_value(v)));
    }
    lines.push("}".to_string());
    lines.push(String::new());
    lines.push(".dark {".to_string());
    for (k, v) in &dark_map {
        lines.push(format!("  {k}: {};", css_value(v)));
    }
    lines.push("}".to_string());
    lines.push(String::new());
    lines.push("@theme inline {".to_string());
    lines.push("  --radius-sm: calc(var(--radius) - 4px);".to_string());
    lines.push("  --radius-md: calc(var(--radius) - 2px);".to_string());
    lines.push("  --radius-lg: var(--radius);".to_string());
    lines.push("  --radius-xl: calc(var(--radius) + 4px);".to_string());
    for k in light_map.keys() {
        let slug = k.trim_start_matches("--");
        lines.push(format!("  --color-{slug}: var({k});"));
    }
    lines.push("}".to_string());
    lines.join("\n")
}

fn build_mode_name_map(doc: &ParsedFigDocument) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for col in &doc.variable_collections {
        for mode in &col.modes {
            map.insert(mode.mode_id.clone(), mode.name.clone());
        }
    }
    map
}

fn format_variable_value(value_type: &str, value: &Value) -> (String, String) {
    match value_type {
        "COLOR" => (
            "color".to_string(),
            value.as_str().unwrap_or("#000000").to_string(),
        ),
        "FLOAT" => {
            let num = value.as_f64().unwrap_or(0.0);
            ("dimension".to_string(), format!("{}px", trim_float(num)))
        }
        "BOOLEAN" => (
            "boolean".to_string(),
            value.as_bool().unwrap_or(false).to_string(),
        ),
        _ => (
            "string".to_string(),
            value
                .as_str()
                .map(|s| s.to_string())
                .unwrap_or_else(|| value.to_string()),
        ),
    }
}

pub fn find_token_mapping<'a>(
    mappings: &'a [TokenMappingEntry],
    name: &str,
    css_var: &str,
) -> Option<&'a TokenMappingEntry> {
    mappings.iter().find(|m| {
        m.figma_token_name.eq_ignore_ascii_case(name)
            || normalize_css_var(&m.figma_token_name) == css_var
            || m.figma_token_name.eq_ignore_ascii_case(css_var)
    })
}

fn collect_observed_layer_tokens(documents: &[ParsedFigDocument]) -> Vec<ObservedLayerToken> {
    struct Acc {
        count: usize,
        roles: BTreeSet<String>,
        samples: Vec<String>,
    }

    let mut colors: HashMap<String, Acc> = HashMap::new();
    let mut typography: HashMap<String, Acc> = HashMap::new();
    let mut radii: HashMap<i64, Acc> = HashMap::new();
    let mut spacings: HashMap<i64, Acc> = HashMap::new();

    fn record<K: Eq + std::hash::Hash>(
        map: &mut HashMap<K, Acc>,
        key: K,
        role: &str,
        layer_name: &str,
    ) {
        let entry = map.entry(key).or_insert_with(|| Acc {
            count: 0,
            roles: BTreeSet::new(),
            samples: Vec::new(),
        });
        entry.count += 1;
        entry.roles.insert(role.to_string());
        if entry.samples.len() < 3 && !entry.samples.iter().any(|s| s == layer_name) {
            entry.samples.push(layer_name.chars().take(48).collect());
        }
    }

    fn walk(
        node: &FigNode,
        is_root: bool,
        colors: &mut HashMap<String, Acc>,
        typography: &mut HashMap<String, Acc>,
        radii: &mut HashMap<i64, Acc>,
        spacings: &mut HashMap<i64, Acc>,
    ) {
        if !node.visible {
            return;
        }
        let lower_name = node.name.to_lowercase();
        let is_text = node.node_type == "TEXT";
        let is_button_like = lower_name.contains("button")
            || lower_name.contains("btn")
            || lower_name.contains("cta")
            || lower_name.contains("primary");

        for fill in node.fills.iter().filter(|f| f.visible && f.paint_type == "SOLID") {
            if let Some(color) = &fill.color {
                let role = if is_text {
                    "text"
                } else if is_root {
                    "background"
                } else if is_button_like {
                    "accent"
                } else if lower_name.contains("card") || lower_name.contains("surface") {
                    "surface"
                } else {
                    "fill"
                };
                record(colors, color.to_hex(), role, &node.name);
            }
        }
        for stroke in node
            .strokes
            .iter()
            .filter(|s| s.visible && s.paint_type == "SOLID")
        {
            if let Some(color) = &stroke.color {
                record(colors, color.to_hex(), "border", &node.name);
            }
        }
        if let Some(text) = &node.text {
            let role = if text.font_size >= 20.0 {
                "heading"
            } else if text.font_size <= 12.0 {
                "caption"
            } else {
                "body"
            };
            let spec = match text.line_height {
                Some(lh) => format!(
                    "{} {}px/{}px \"{}\"",
                    text.font_weight,
                    text.font_size.round() as i64,
                    lh.round() as i64,
                    text.font_family
                ),
                None => format!(
                    "{} {}px \"{}\"",
                    text.font_weight,
                    text.font_size.round() as i64,
                    text.font_family
                ),
            };
            record(typography, spec, role, &node.name);
        }
        if node.corner_radius >= 1.0 {
            let r = node.corner_radius.round() as i64;
            record(radii, r, "radius", &node.name);
        }
        if let Some(al) = &node.auto_layout {
            if al.spacing >= 1.0 {
                record(spacings, al.spacing.round() as i64, "gap", &node.name);
            }
            for pad in [al.padding_top, al.padding_left] {
                if pad >= 1.0 {
                    record(spacings, pad.round() as i64, "padding", &node.name);
                }
            }
        }

        for child in &node.children {
            walk(child, false, colors, typography, radii, spacings);
        }
    }

    for doc in documents {
        for page in &doc.pages {
            for frame in &page.children {
                walk(
                    frame,
                    true,
                    &mut colors,
                    &mut typography,
                    &mut radii,
                    &mut spacings,
                );
            }
        }
    }

    let mut out = Vec::new();

    let mut color_list: Vec<(String, Acc)> = colors.into_iter().collect();
    color_list.sort_by(|a, b| b.1.count.cmp(&a.1.count).then(a.0.cmp(&b.0)));
    for (idx, (hex, acc)) in color_list.into_iter().take(24).enumerate() {
        let roles: Vec<String> = acc.roles.into_iter().collect();
        let primary_role = roles.first().map(String::as_str).unwrap_or("color");
        let suggested_css_var = format!("--observed-{}-{}", primary_role, idx + 1);
        out.push(ObservedLayerToken {
            kind: "color".into(),
            value: hex,
            count: acc.count,
            roles,
            sample_layers: acc.samples,
            suggested_css_var,
        });
    }

    let mut typo_list: Vec<(String, Acc)> = typography.into_iter().collect();
    typo_list.sort_by(|a, b| b.1.count.cmp(&a.1.count).then(a.0.cmp(&b.0)));
    for (idx, (spec, acc)) in typo_list.into_iter().take(12).enumerate() {
        let roles: Vec<String> = acc.roles.into_iter().collect();
        let primary_role = roles.first().map(String::as_str).unwrap_or("text");
        let suggested_css_var = format!("--font-{}-{}", primary_role, idx + 1);
        out.push(ObservedLayerToken {
            kind: "typography".into(),
            value: spec,
            count: acc.count,
            roles,
            sample_layers: acc.samples,
            suggested_css_var,
        });
    }

    let mut radius_list: Vec<(i64, Acc)> = radii.into_iter().collect();
    radius_list.sort_by(|a, b| b.1.count.cmp(&a.1.count).then(a.0.cmp(&b.0)));
    for (r, acc) in radius_list.into_iter().take(8) {
        out.push(ObservedLayerToken {
            kind: "radius".into(),
            value: format!("{r}px"),
            count: acc.count,
            roles: acc.roles.into_iter().collect(),
            sample_layers: acc.samples,
            suggested_css_var: format!("--radius-{r}"),
        });
    }

    let mut spacing_list: Vec<(i64, Acc)> = spacings.into_iter().collect();
    spacing_list.sort_by(|a, b| b.1.count.cmp(&a.1.count).then(a.0.cmp(&b.0)));
    for (s, acc) in spacing_list.into_iter().take(8) {
        out.push(ObservedLayerToken {
            kind: "spacing".into(),
            value: format!("{s}px"),
            count: acc.count,
            roles: acc.roles.into_iter().collect(),
            sample_layers: acc.samples,
            suggested_css_var: format!("--spacing-{s}"),
        });
    }

    out
}

fn trim_float(v: f64) -> String {
    if (v.fract()).abs() < 1e-4 {
        format!("{}", v.round() as i64)
    } else {
        format!("{:.2}", v)
    }
}

fn build_dtcg_json(tokens: &[&DesignToken]) -> String {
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
        let mut ext = json!({
            "cssVar": tok.css_var,
            "collection": tok.collection,
            "source": tok.source_doc,
            "sourceKind": tok.source_kind
        });
        if !tok.mode_values.is_empty() {
            ext["modes"] = json!(tok.mode_values);
        }
        if let Some(mapped) = &tok.mapped_code_token {
            ext["mappedCodeToken"] = json!(mapped);
        }
        if let Some(hint) = &tok.usage_hint {
            ext["usageHint"] = json!(hint);
        }
        if let Some(alias) = &tok.alias_of {
            ext["aliasOf"] = json!(alias);
        }
        map.insert(
            path[0].to_string(),
            json!({
                "$type": tok.token_type,
                "$value": tok.value,
                "$extensions": {
                    "dev.figmify": ext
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

/// The name of the token in a stylesheet. A name that CSS cannot have gives way to the next one, and a
/// token without any other is left out.
fn effective_css_var(tok: &DesignToken, config: Option<&DesignSystemTokenConfig>) -> Option<String> {
    if let Some(mapped) = tok.mapped_code_token.as_deref().filter(|s| is_name(s)) {
        return Some(mapped.to_string());
    }
    if let Some(prefix) = config
        .and_then(|c| c.css_prefix.as_deref())
        .map(str::trim)
        .filter(|p| p.starts_with("--") && *p != "--")
    {
        let prefixed = format!("{}{}", prefix, tok.css_var.trim_start_matches("--"));
        if !tok.css_var.starts_with(prefix) && is_name(&prefixed) {
            return Some(prefixed);
        }
    }
    Some(tok.css_var.clone()).filter(|name| is_name(name))
}

fn mode_entries(tokens: &[&DesignToken], config: Option<&DesignSystemTokenConfig>) -> (Vec<(String, String)>, BTreeMap<String, Vec<(String, String)>>) {
    let mut root_vars = Vec::new();
    let mut per_mode: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();

    for tok in tokens {
        let Some(var_name) = effective_css_var(tok, config) else {
            continue;
        };
        // Prefer an explicit Light/Default mode value for `:root` when multiple modes exist.
        let root_val = tok
            .mode_values
            .iter()
            .find(|(m, _)| {
                let l = m.to_lowercase();
                l == "light" || l == "default"
            })
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| tok.value.clone());
        root_vars.push((var_name.clone(), root_val.clone()));

        for (mode_name, mode_val) in &tok.mode_values {
            let lower = mode_name.to_lowercase();
            if lower == "default" || lower == "light" {
                continue;
            }
            if mode_val != &root_val {
                per_mode
                    .entry(mode_name.clone())
                    .or_default()
                    .push((var_name.clone(), mode_val.clone()));
            }
        }
    }

    (root_vars, per_mode)
}

fn append_mode_blocks(
    lines: &mut Vec<String>,
    per_mode: &BTreeMap<String, Vec<(String, String)>>,
    mode_strategy: &str,
) {
    if per_mode.is_empty() {
        return;
    }
    if mode_strategy == "none" {
        // Leaving the values out would lose them without notice.
        lines.push(String::new());
        lines.push(
            "/* The project is set to a single mode. These values only apply where data-theme is set. */"
                .to_string(),
        );
    }
    for (mode_name, entries) in per_mode {
        if entries.is_empty() {
            continue;
        }
        let slug = mode_name
            .trim()
            .to_lowercase()
            .replace(|c: char| !c.is_ascii_alphanumeric(), "-");
        let slug = slug.trim_matches('-');
        lines.push(String::new());
        if mode_strategy == "media" && slug == "dark" {
            lines.push("@media (prefers-color-scheme: dark) {".to_string());
            lines.push("  :root {".to_string());
            for (k, v) in entries {
                lines.push(format!("    {k}: {};", css_value(v)));
            }
            lines.push("  }".to_string());
            lines.push("}".to_string());
        } else if mode_strategy == "class-dark" && slug == "dark" {
            lines.push(".dark {".to_string());
            for (k, v) in entries {
                lines.push(format!("  {k}: {};", css_value(v)));
            }
            lines.push("}".to_string());
        } else {
            lines.push(format!("[data-theme=\"{slug}\"] {{"));
            for (k, v) in entries {
                lines.push(format!("  {k}: {};", css_value(v)));
            }
            lines.push("}".to_string());
        }
    }
}

/// How every stylesheet written by an export starts.
pub(crate) const EXPORT_HEADER: &str = "/* Generated by Figmify";

fn build_css_variables(
    tokens: &[&DesignToken],
    config: Option<&DesignSystemTokenConfig>,
) -> String {
    let mut lines = vec![
        format!("{EXPORT_HEADER} — W3C Design Tokens */"),
        ":root {".to_string(),
    ];
    let (root_vars, per_mode) = mode_entries(tokens, config);
    for (k, v) in &root_vars {
        lines.push(format!("  {k}: {};", css_value(v)));
    }
    lines.push("}".to_string());
    let strategy = config
        .map(|c| c.mode_strategy.as_str())
        .unwrap_or("data-theme");
    append_mode_blocks(&mut lines, &per_mode, strategy);
    lines.join("\n")
}

/// Tailwind writes the values of these variables of `@theme` in `@media` and `@container`, where
/// anything but a length is an error. The values of all others only go to declarations.
fn is_used_in_at_rules(name: &str) -> bool {
    ["--breakpoint", "--container"].iter().any(|namespace| {
        let rest = name.strip_prefix(namespace);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
    })
}

fn build_tailwind_v4_theme(
    tokens: &[&DesignToken],
    config: Option<&DesignSystemTokenConfig>,
) -> String {
    let mut lines = vec![
        format!("{EXPORT_HEADER} — Tailwind CSS v4 @theme */"),
        "@theme {".to_string(),
    ];
    let mut grouped: BTreeMap<String, String> = BTreeMap::new();
    let (_, per_mode) = mode_entries(tokens, config);
    for tok in tokens {
        let Some(base_var) = effective_css_var(tok, config) else {
            continue;
        };
        let tw_name = if tok.token_type == "color" && !base_var.starts_with("--color-") {
            format!("--color-{}", base_var.trim_start_matches("--"))
        } else {
            base_var
        };
        let root_val = tok
            .mode_values
            .iter()
            .find(|(m, _)| {
                let l = m.to_lowercase();
                l == "light" || l == "default"
            })
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| tok.value.clone());
        grouped.insert(tw_name, root_val);
    }
    let (theme, plain): (Vec<_>, Vec<_>) = grouped
        .into_iter()
        .partition(|(k, v)| !is_used_in_at_rules(k) || is_length(v));
    for (k, v) in theme {
        lines.push(format!("  {k}: {};", css_value(&v)));
    }
    lines.push("}".to_string());
    if !plain.is_empty() {
        lines.push(String::new());
        lines.push(":root {".to_string());
        for (k, v) in plain {
            lines.push(format!("  {k}: {};", css_value(&v)));
        }
        lines.push("}".to_string());
    }

    if !per_mode.is_empty() {
        let strategy = config
            .map(|c| c.mode_strategy.as_str())
            .unwrap_or("class-dark");
        let tw_modes: BTreeMap<String, Vec<(String, String)>> = per_mode
            .into_iter()
            .map(|(mode, entries)| {
                let mapped = entries
                    .into_iter()
                    .map(|(k, v)| {
                        let tw_k = if !k.starts_with("--color-")
                            && tokens
                                .iter()
                                .any(|t| effective_css_var(t, config).as_ref() == Some(&k) && t.token_type == "color")
                        {
                            format!("--color-{}", k.trim_start_matches("--"))
                        } else {
                            k
                        };
                        (tw_k, v)
                    })
                    .collect();
                (mode, mapped)
            })
            .collect();
        append_mode_blocks(&mut lines, &tw_modes, strategy);
    }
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

    best.filter(|(dist, _)| *dist < 140.0).map(|(_, tok)| {
        let label = tok
            .usage_hint
            .clone()
            .or_else(|| tok.mapped_code_token.clone())
            .unwrap_or_else(|| tok.name.clone());
        (label, tok.value.clone())
    })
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::figma::parser::{
        DocumentRole, Paint, RawFigmaStyle, RawFigmaVariable, VariableCollection, VariableMode,
    };

    #[test]
    fn extracts_modes_styles_mappings_and_observed_fallback() {
        let doc = ParsedFigDocument {
            id: "doc-1".into(),
            name: "DS.fig".into(),
            file_path: None,
            role: DocumentRole::DesignSystem,
            figma_version: 20,
            magic: "fig-kiwi".into(),
            node_count: 2,
            pages: vec![FigNode::new(crate::figma::parser::Layer {
                id: "0:1".into(),
                doc_id: "doc-1".into(),
                name: "Page".into(),
                node_type: "CANVAS".into(),
                visible: true,
                locked: false,
                clips_content: false,
                grid: None,
                live_control: None,
                layout_positioning: "AUTO".into(),
                opacity: 1.0,
                rotation: 0.0,
                blend_mode: "NORMAL".into(),
                is_mask: false,
                constraints: None,
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 0.0,
                corner_radius: 0.0,
                corner_radii: None,
                fills: vec![],
                strokes: vec![],
                stroke_weight: 0.0,
                effects: vec![],
                auto_layout: None,
                text: None,
                component_key: None,
                is_component_set: false,
                instance_ref: None,
                bound_variables: HashMap::new(),
                vector_paths: vec![],
                vector_network: None,
                active_mode_id: None,
                active_modes: HashMap::new(),
                variant_properties: HashMap::new(),
                component_prop_defs: vec![],
                component_prop_refs: HashMap::new(),
                interactions: vec![],
                flow_start: None,
                color_styles: vec![],
                mirror: None,
                arc: None,
                conversions: Default::default(),
                children: vec![FigNode::new(crate::figma::parser::Layer {
                    id: "1:1".into(),
                    doc_id: "doc-1".into(),
                    name: "Primary Button".into(),
                    node_type: "FRAME".into(),
                    visible: true,
                    locked: false,
                    clips_content: false,
                    grid: None,
                    live_control: None,
                    layout_positioning: "AUTO".into(),
                    opacity: 1.0,
                    rotation: 0.0,
                    blend_mode: "NORMAL".into(),
                    is_mask: false,
                    constraints: None,
                    x: 0.0,
                    y: 0.0,
                    width: 120.0,
                    height: 40.0,
                    corner_radius: 8.0,
                    corner_radii: None,
                    fills: vec![Paint {
                        paint_type: "SOLID".into(),
                        visible: true,
                        opacity: 1.0,
                        color: Some(RgbaColor { r: 0.31, g: 0.275, b: 0.898, a: 1.0 }),
                        image_hash: None,
                        bound_variable: None,
                        gradient_stops: vec![],
                        gradient_transform: None,
                        image_scale_mode: None,
                    }],
                    strokes: vec![],
                    stroke_weight: 0.0,
                    effects: vec![],
                    auto_layout: None,
                    text: None,
                    component_key: None,
                    is_component_set: false,
                    instance_ref: None,
                    bound_variables: HashMap::new(),
                    vector_paths: vec![],
                    vector_network: None,
                    active_mode_id: None,
                    active_modes: HashMap::new(),
                    variant_properties: HashMap::new(),
                    component_prop_defs: vec![],
                    component_prop_refs: HashMap::new(),
                    interactions: vec![],
                    flow_start: None,
                    color_styles: vec![],
                    mirror: None,
                    arc: None,
                    conversions: Default::default(),
                    children: vec![],
                })],
            })].into(),
            internal_sets: vec![],
            components: vec![],
            variables: vec![RawFigmaVariable {
                id: "1:10".into(),
                doc_id: "doc-1".into(),
                name: "Brand/Primary".into(),
                collection_id: "1:1".into(),
                collection_name: "Semantic".into(),
                value_type: "COLOR".into(),
                value: Value::String("#4F46E5".into()),
                mode_values: HashMap::from([
                    ("m:1".into(), Value::String("#4F46E5".into())),
                    ("m:2".into(), Value::String("#818CF8".into())),
                ]),
                color_formulas: Default::default(),
                alias_target: Some("palette/indigo-600".into()),
            }],
            styles: vec![RawFigmaStyle {
                id: "1:20".into(),
                doc_id: "doc-1".into(),
                name: "Heading/H1".into(),
                style_type: "TEXT".into(),
                value: json!({"css": "700 24px/32px \"Inter\""}),
            }],
            closed_instances: 0,
            variable_collections: vec![VariableCollection {
                id: "1:1".into(),
                name: "Semantic".into(),
                default_mode_id: "m:1".into(),
                modes: vec![
                    VariableMode { mode_id: "m:1".into(), name: "Light".into() },
                    VariableMode { mode_id: "m:2".into(), name: "Dark".into() },
                ],
            }],
            images: HashMap::new(),
            thumbnail_data_uri: None,
        };

        let cfg = DesignSystemTokenConfig {
            format: "shadcn-css-vars".into(),
            target_files: vec!["src/index.css".into()],
            css_prefix: None,
            mode_strategy: "class-dark".into(),
            mappings: vec![TokenMappingEntry {
                id: "m-1".into(),
                figma_token_name: "Brand/Primary".into(),
                figma_collection: Some("Semantic".into()),
                token_type: "color".into(),
                code_token: "--primary".into(),
                usage_hint: Some("bg-primary".into()),
                mode_values: BTreeMap::new(),
                source: "agent_suggested".into(),
                notes: None,
            }],
            notes: None,
        };

        let bundle = extract_design_tokens_with_config(&[doc], &[], Some(&cfg));
        assert_eq!(bundle.tokens.len(), 2);
        assert_eq!(bundle.tokens[0].source_kind, "figma_variable");
        assert_eq!(bundle.tokens[0].source_doc_id.as_deref(), Some("doc-1"));
        assert_eq!(bundle.tokens[0].collection_id.as_deref(), Some("1:1"));
        assert_eq!(bundle.tokens[0].raw_value_type.as_deref(), Some("COLOR"));
        assert_eq!(bundle.tokens[0].mapped_code_token.as_deref(), Some("--primary"));
        assert_eq!(bundle.tokens[0].mode_values.get("Dark").map(String::as_str), Some("#818CF8"));
        assert_eq!(bundle.tokens[1].source_kind, "figma_style");
        assert_eq!(bundle.tokens[1].source_doc_id.as_deref(), Some("doc-1"));
        assert_eq!(bundle.tokens[1].collection_id, None);
        assert_eq!(bundle.tokens[1].raw_value_type, None);
        assert!(bundle.css_variables.contains("--primary: #4F46E5;"));
        assert!(bundle.css_variables.contains(".dark {\n  --primary: #818CF8;"));
        assert!(bundle.observed_tokens.iter().any(|o| o.kind == "color"));
        assert!(bundle.observed_tokens.iter().any(|o| o.kind == "radius" && o.value == "8px"));
    }

    // One text variable could otherwise break the build of the whole app.
    #[test]
    fn exported_texts_cannot_break_the_stylesheet() {
        for (value, expected) in [
            ("Comprar agora", "Comprar agora"),
            ("700 24px/32px \"Inter\"", "700 24px/32px \"Inter\""),
            ("'Inter', sans-serif", "'Inter', sans-serif"),
            ("cubic-bezier(0.4, 0, 0.2, 1)", "cubic-bezier(0.4, 0, 0.2, 1)"),
            ("Marca d'água", "\"Marca d'água\""),
            ("a; } body { x: \"y\"", "\"a; } body { x: \\\"y\\\"\""),
            ("fim */ (", "\"fim */ (\""),
            ("duas\nlinhas \\", "\"duas\\a linhas \\\\\""),
            ("a ) b (", "\"a ) b (\""),
            ("Compre agora!", "\"Compre agora!\""),
            ("(a] b", "\"(a] b\""),
            ("([)]", "\"([)]\""),
            ("url(a b)", "\"url\" \"(a b)\""),
            ("url(a'b')", "\"url\" \"(a'b')\""),
        ] {
            let mut token = DesignToken::profile_token("t", "t", "--t", "Base", "string", value, "DS.fig");
            token.mode_values = BTreeMap::from([("Light".into(), "x".into()), ("Dark".into(), value.into())]);
            let plain = DesignToken { mode_values: BTreeMap::new(), css_var: "--p".into(), ..token.clone() };
            for css in [
                build_css_variables(&[&token, &plain], None),
                build_tailwind_v4_theme(&[&token, &plain], None),
            ] {
                for name in ["--t", "--p"] {
                    assert!(css.contains(&format!("\n  {name}: {expected};\n")), "{css}");
                }
            }
        }
    }

    // Tailwind writes these in `@media` and `@container`, which only accept lengths.
    #[test]
    fn only_lengths_become_breakpoints_and_containers_of_tailwind() {
        let export = |name: &str, value: &str| {
            let mut token = DesignToken::profile_token("t", "t", name, "Base", "string", value, "DS.fig");
            token.mode_values = BTreeMap::from([("Light".into(), value.into()), ("Dark".into(), "x".into())]);
            build_tailwind_v4_theme(&[&token], None)
        };
        for name in ["--breakpoint-sm", "--breakpoint", "--container-tablet"] {
            for value in ["640px", "40rem", "-1.5EM", "0"] {
                let css = export(name, value);
                assert!(css.contains(&format!("@theme {{\n  {name}: {value};\n}}\n\n.dark {{")), "{css}");
            }
            for value in ["Tablet", "Até 640!", "640", "50%", "1fr", "640px 2px", "var(--x)", "initial", "none"] {
                let css = export(name, value);
                let written = css_value(value);
                assert!(css.contains(&format!("@theme {{\n}}\n\n:root {{\n  {name}: {written};\n}}\n\n.dark {{")), "{css}");
            }
        }
        for name in ["--breakpoints", "--text-sm", "--containers-sm"] {
            assert!(export(name, "Tablet").contains(&format!("@theme {{\n  {name}: Tablet;\n}}")));
        }
    }

    // Mappings, prefixes and profiles are edited by hand.
    #[test]
    fn only_valid_names_are_exported() {
        let export = |mapped: Option<&str>, prefix: Option<&str>, own: &str| {
            let mut token = DesignToken::profile_token("t", "t", own, "Base", "color", "#111111", "DS.fig");
            token.mapped_code_token = mapped.map(Into::into);
            token.mode_values = BTreeMap::from([("Light".into(), "#111111".into()), ("Dark".into(), "#222222".into())]);
            let config = DesignSystemTokenConfig { css_prefix: prefix.map(Into::into), ..Default::default() };
            [build_css_variables(&[&token], Some(&config)), build_tailwind_v4_theme(&[&token], Some(&config))]
        };
        for (mapped, prefix, own, written) in [
            (Some("--primary"), None, "--t", Some("--primary")),
            (Some("--minha_var"), None, "--t", Some("--minha_var")),
            (Some("--água"), None, "--t", Some("--água")),
            (Some("--spacing-1\\.5"), None, "--t", Some("--spacing-1\\.5")),
            (Some("--a: red; } body {"), None, "--t", Some("--t")),
            (Some("--a b"), None, "--t", Some("--t")),
            (Some("--color-*"), None, "--t", Some("--t")),
            (Some("--"), None, "--t", Some("--t")),
            (Some("--a b"), Some("--ds-"), "--t", Some("--ds-t")),
            (None, Some("--ds }"), "--t", Some("--t")),
            (None, None, "--x;}body{", None),
            // The name of a variable with only emoji.
            (None, None, "--", None),
        ] {
            let [css, tailwind] = export(mapped, prefix, own);
            for (css, prefix) in [(css, "--"), (tailwind, "--color-")] {
                let lines: Vec<_> = css.lines().filter(|line| line.contains(": #")).map(str::trim).collect();
                let name = written.map(|name| name.replacen("--", prefix, 1));
                let expected: Vec<_> = name.iter()
                    .flat_map(|name| [format!("{name}: #111111;"), format!("{name}: #222222;")])
                    .collect();
                assert_eq!(lines, expected, "{mapped:?} {prefix:?} {own}: {css}");
            }
        }
    }

    #[test]
    fn exports_keep_every_mode_of_the_file() {
        let mut token = DesignToken::profile_token("bg", "bg", "--bg", "Base", "color", "#FFFFFF", "DS.fig");
        token.mode_values = BTreeMap::from([
            ("Light".into(), "#FFFFFF".into()),
            ("Dark".into(), "#09090B".into()),
        ]);
        let mut config = DesignSystemTokenConfig::default();
        for (strategy, selector) in [
            ("none", "[data-theme=\"dark\"]"),
            ("data-theme", "[data-theme=\"dark\"]"),
            ("unknown", "[data-theme=\"dark\"]"),
            ("class-dark", ".dark"),
            ("media", "@media (prefers-color-scheme: dark)"),
        ] {
            config.mode_strategy = strategy.into();
            for (css, name) in [
                (build_css_variables(&[&token], Some(&config)), "--bg"),
                (build_tailwind_v4_theme(&[&token], Some(&config)), "--color-bg"),
            ] {
                assert!(css.contains(&format!("{name}: #FFFFFF;")), "{strategy}: {css}");
                let modes = css.split_once(selector).unwrap_or_else(|| panic!("{strategy}: {css}")).1;
                assert!(modes.contains(&format!("{name}: #09090B;")), "{strategy}: {css}");
                assert_eq!(css.contains("single mode"), strategy == "none", "{css}");
            }
        }
        token.mode_values.clear();
        config.mode_strategy = "none".into();
        assert!(!build_css_variables(&[&token], Some(&config)).contains("single mode"));
    }

    #[test]
    fn token_export_bundle_emits_tweakcn_compatible_shadcn_css_with_theme_inline() {
        let mut store = crate::design_systems::DesignSystemStore::with_builtin_presets();
        let ds = store.set_active("shadcn-ui").unwrap().clone();
        let bundle = extract_design_tokens_with_config(&[], &ds.reference_tokens, Some(&ds.token_config));
        assert!(bundle.shadcn_css.contains(":root {"));
        assert!(bundle.shadcn_css.contains(".dark {"));
        assert!(bundle.shadcn_css.contains("@theme inline {"));
        assert!(bundle.shadcn_css.contains("--color-background: var(--background);"));
        assert!(bundle.shadcn_css.contains("--radius-sm: calc(var(--radius) - 4px);"));
    }

    fn color(name: &str, value: &str, mapped: Option<&str>) -> DesignToken {
        let mut token = DesignToken::profile_token(name, name, normalize_css_var(name), "Tokens", "color", value, "a.fig");
        token.source_kind = "figma_variable".into();
        token.mapped_code_token = mapped.map(str::to_owned);
        token
    }

    #[test]
    fn the_shadcn_theme_follows_the_links() {
        let page = |background: &str| {
            build_shadcn_css(&[
                &color("Primary", "#111111", None),
                &color("Brand Color/Primary", "#222222", Some("--primary")),
                &color("Surface/Default", background, Some("--background")),
                &color("Gray/500", "#333333", None),
            ])
        };
        let light = page("#F8FAFC");
        let (root, dark) = light.split_once(".dark {").unwrap();
        assert!(root.contains("--primary: #222222;") && root.contains("--background: #F8FAFC;"), "{root}");
        assert!(!dark.contains("#222222") && !light.contains("#333333"), "{light}");

        let night = page("#0B0B0C");
        let (root, dark) = night.split_once(".dark {").unwrap();
        assert!(dark.contains("--primary: #222222;") && dark.contains("--background: #0B0B0C;"), "{dark}");
        assert!(!root.contains("#222222"), "{root}");
    }

    #[test]
    fn an_export_leaves_out_the_scales_that_no_screen_uses() {
        let mut bundle = extract_design_tokens(&[]);
        let mut profile = color("Profile", "#444444", None);
        profile.source_kind = "profile".into();
        bundle.tokens = vec![
            color("Gray/50", "#050505", None),
            color("Gray/900", "#090909", None),
            color("Brand/Primary", "#101010", Some("--primary")),
            color("Card", "#202020", None),
            color("Primary", "#ABCDEF", None),
            color("Sidebar Size", "#303030", None),
            profile,
        ];
        let reference = [color("Sidebar Size", "#000000", None)];
        let names = |tokens: &[DesignToken]| tokens.iter().map(|token| token.name.clone()).collect::<Vec<_>>();

        let exported = bundle.mark_in_use(&HashSet::from(["--gray-50".to_owned()]), &reference);
        assert_eq!(names(&exported), ["Gray/50", "Brand/Primary", "Card", "Primary", "Sidebar Size", "Profile"]);
        bundle.export_only(&exported, None);
        for format in [&bundle.css_variables, &bundle.tailwind_theme, &bundle.dtcg_json] {
            assert!(format.contains("#050505") && !format.contains("#090909"), "{format}");
        }
        assert!(!bundle.css_variables.contains("#ABCDEF"), "the linked token has this name now");
        assert_eq!(bundle.tokens.len(), 7);
        assert_eq!(bundle.tokens.iter().filter(|token| token.in_use).count(), 1);

        let everything = bundle.mark_in_use(&HashSet::new(), &reference);
        assert_eq!(everything.len(), 7, "a library has no screens, so nothing is left out");
    }
}
