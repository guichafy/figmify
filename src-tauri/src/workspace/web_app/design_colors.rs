//! The profile of a project with the colors of its design, so that the app, the agent and later
//! exports of the tokens agree on them.
use super::color::Color;
use super::scheme::{self, SHADCN_SEMANTIC_DEFAULTS};
use super::theme::theme_css;
use super::{stack_for, Stack};
use crate::design_systems::{DesignSystemProfile, TokenMappingEntry};
use crate::figma::parser::{FigNode, Paint};
use crate::figma::tokens::DesignToken;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

const PAGE: &str = "--background";
const SOURCE: &str = "Telas.fig";

/// What the app shows with the colors of a profile.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Look {
    pub light: bool,
    pub colors: BTreeMap<&'static str, String>,
    pub css: String,
    /// Colors that would be hard to see and that the app changes.
    pub adjusted: usize,
}

pub(crate) fn look(ds: &DesignSystemProfile) -> Look {
    let theme = scheme::theme(ds, stack_for(ds));
    let css = theme_css(ds, &theme);
    Look { light: theme.light, adjusted: theme.replaced.len(), colors: theme.colors, css }
}

/// `None` when the design says nothing about the colors, or when the app does not read them.
pub(crate) fn with_design_colors(
    ds: &DesignSystemProfile,
    tokens: &[DesignToken],
    mappings: &[TokenMappingEntry],
    screens: &[&FigNode],
) -> Option<DesignSystemProfile> {
    if stack_for(ds) != Stack::Shadcn {
        return None;
    }
    let linked: Vec<(&'static str, &DesignToken)> = SHADCN_SEMANTIC_DEFAULTS
        .iter()
        .filter_map(|(name, ..)| Some((*name, find(tokens, mappings, name)?)))
        .collect();
    let page = page_color(screens);
    let mode = page.as_deref().and_then(|page| mode_like(&linked, page));
    let mut colors: BTreeMap<&'static str, String> = linked
        .iter()
        .map(|(name, token)| {
            let of_mode = mode.and_then(|mode| token.mode_values.get(mode));
            (*name, of_mode.filter(|value| Color::parse(value).is_some()).unwrap_or(&token.value).clone())
        })
        .collect();
    // What the screens show wins over the name of a variable.
    let same_page = page.is_none() || page.as_ref() == colors.get(PAGE);
    colors.extend(page.map(|page| (PAGE, page)));
    if colors.is_empty() {
        return None;
    }

    let mut next = ds.clone();
    let was_light = scheme::theme(ds, Stack::Shadcn).light;
    let changes_mode = colors.get(PAGE).and_then(|page| Color::parse(page)).is_some_and(|page| page.is_light() != was_light);
    next.reference_tokens.retain(|token| match semantic_name(token) {
        // The other colors of the profile were chosen for the opposite background.
        Some(name) => !changes_mode && !colors.contains_key(name),
        None => true,
    });
    for (name, value) in &colors {
        next.reference_tokens.push(DesignToken::profile_token(*name, *name, *name, "Design", "color", value, SOURCE));
    }
    if let Some(primary) = colors.get("--primary").and_then(|value| Color::parse(value)) {
        next.brand_color = primary.opaque().to_hex();
    }
    let known = &mut next.token_config.mappings;
    for mapping in mappings {
        let name = mapping.code_token.trim();
        let used = linked.iter().any(|(linked, token)| *linked == name && is_named(token, mapping));
        if used && (name != PAGE || same_page) && !known.iter().any(|entry| entry.code_token == name) {
            known.push(mapping.clone());
        }
    }
    Some(next)
}

fn is_named(token: &DesignToken, mapping: &TokenMappingEntry) -> bool {
    token.name.eq_ignore_ascii_case(mapping.figma_token_name.trim())
        && mapping.figma_collection.as_ref().is_none_or(|collection| *collection == token.collection)
}

/// The color of the design for a variable: linked in this step, linked before or with the same name.
fn find<'a>(tokens: &'a [DesignToken], mappings: &[TokenMappingEntry], name: &str) -> Option<&'a DesignToken> {
    let colors = || {
        tokens.iter().filter(|token| {
            token.token_type == "color"
                && matches!(token.source_kind.as_str(), "figma_variable" | "figma_style")
                && Color::parse(&token.value).is_some()
        })
    };
    let linked = mappings.iter().filter(|mapping| mapping.code_token.trim() == name);
    linked
        .flat_map(|mapping| colors().find(|token| is_named(token, mapping)))
        .next()
        .or_else(|| colors().find(|token| semantic_name(token) == Some(name)))
}

fn semantic_name(token: &DesignToken) -> Option<&'static str> {
    if token.token_type != "color" {
        return None;
    }
    let name = token.mapped_code_token.as_deref().unwrap_or(&token.css_var);
    let mut names = SHADCN_SEMANTIC_DEFAULTS.iter().map(|(name, ..)| *name);
    names.find(|known| name == *known || name.strip_prefix("--color-") == known.strip_prefix("--"))
}

/// The mode of the variables that the screens were drawn in, when it is not the first one.
fn mode_like<'a>(linked: &[(&str, &'a DesignToken)], page: &str) -> Option<&'a str> {
    let is_light = |value: &str| Color::parse(value).map(Color::is_light);
    let (_, background) = linked.iter().find(|(name, _)| *name == PAGE)?;
    let wanted = is_light(page)?;
    if is_light(&background.value)? == wanted {
        return None;
    }
    let mut modes = background.mode_values.iter();
    modes.find(|(_, value)| is_light(value) == Some(wanted)).map(|(mode, _)| mode.as_str())
}

/// The background that most screens have. `None` when it is a picture, a gradient or see-through.
fn page_color(screens: &[&FigNode]) -> Option<String> {
    let mut found: Vec<String> = Vec::new();
    let mut count: HashMap<String, usize> = HashMap::new();
    for screen in screens {
        let top = screen.fills.iter().rev().find(|paint: &&Paint| paint.visible && paint.opacity > 0.0);
        let solid = top.filter(|paint| paint.paint_type == "SOLID").and_then(|paint| Some((paint, paint.color.as_ref()?)));
        if let Some((_, color)) = solid.filter(|(paint, color)| paint.opacity * color.a > 0.99) {
            let hex = color.to_hex();
            *count.entry(hex.clone()).or_default() += 1;
            found.push(hex);
        }
    }
    let most = count.values().max().copied()?;
    found.into_iter().find(|hex| count[hex] == most)
}
