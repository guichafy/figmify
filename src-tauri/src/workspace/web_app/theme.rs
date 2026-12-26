//! Turns profile values into text that is safe inside the generated files.
use super::color::Color;
use super::scheme::Theme;
use crate::design_systems::DesignSystemProfile;
use crate::figma::tokens::DesignToken;
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

pub(crate) const THEME_FILE: &str = "src/styles/theme.css";

const DEFAULT_BRAND: &str = "#6366F1";
const DEFAULT_PACKAGE: &str = "projeto-web";
const MAX_PACKAGE_NAME: usize = 214;
const SEPARATORS: [char; 3] = ['.', '_', '-'];
const HEX: &str = "#(?:[0-9A-Fa-f]{3,4}|[0-9A-Fa-f]{6}|[0-9A-Fa-f]{8})";

fn whole(pattern: &str) -> Regex {
    Regex::new(&format!("^(?:{pattern})$")).expect("valid pattern")
}

/// The profile's brand color, or the default one when it is not hexadecimal.
pub(super) fn brand(ds: &DesignSystemProfile) -> &str {
    if whole(HEX).is_match(&ds.brand_color) {
        &ds.brand_color
    } else {
        DEFAULT_BRAND
    }
}

/// Black or white, whichever has the higher WCAG contrast. Ignores transparency.
pub(crate) fn readable_on(hex: &str) -> &'static str {
    if Color::parse(hex).is_some_and(|color| color.opaque().is_light()) {
        "#000000"
    } else {
        "#FFFFFF"
    }
}

/// Whether a name can be written as a CSS variable.
pub(super) fn is_variable(name: &str) -> bool {
    static NAME: LazyLock<Regex> = LazyLock::new(|| whole("--[A-Za-z0-9][A-Za-z0-9-]{0,63}"));
    NAME.is_match(name)
}

/// Whether a stylesheet of the app can have the token.
pub(super) fn is_written(token: &DesignToken) -> bool {
    static DIMENSION: LazyLock<Regex> =
        LazyLock::new(|| whole(r"-?(?:[0-9]+(?:\.[0-9]+)?|\.[0-9]+)(?:px|rem|em|%)"));
    is_variable(&token.css_var)
        && match token.token_type.as_str() {
            "color" => Color::parse(&token.value).is_some(),
            "dimension" => DIMENSION.is_match(&token.value),
            _ => false,
        }
}

pub(super) fn theme_css(ds: &DesignSystemProfile, theme: &Theme) -> String {
    let brand = brand(ds);
    let mut css = format!(
        ":root {{\n  --brand: {brand};\n  --brand-foreground: {};\n",
        readable_on(brand)
    );
    let mut seen = HashSet::from(["--brand", "--brand-foreground"]);
    for token in &theme.tokens {
        if is_written(token) && seen.insert(&token.css_var) {
            css += &format!("  {}: {};\n", token.css_var, token.value);
        }
    }
    css + "}\n" + &replaced_comment(&theme.replaced)
}

pub(super) fn replaced_comment(replaced: &[String]) -> String {
    if replaced.is_empty() {
        return String::new();
    }
    format!(
        "\n/*\n * Colors of the Design System that this app changes, because they would be hard to see on its\n * background, or ignores, because it cannot read their format:\n * {}\n */\n",
        replaced.join("\n * ")
    )
}

/// Lower case letters without accents, digits, `.`, `_` and `-`. Empty when nothing else is left.
pub(super) fn slug(name: &str) -> String {
    let mut package = String::new();
    for c in name.to_lowercase().chars() {
        let c = match c {
            // Combining accents: macOS may give folder names in decomposed form.
            '\u{300}'..='\u{36f}' => continue,
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            'a'..='z' | '0'..='9' | '.' | '_' => c,
            _ => '-',
        };
        if c != '-' || !package.ends_with('-') {
            package.push(c);
        }
    }
    package.trim_matches(SEPARATORS).to_owned()
}

/// A valid npm name for a folder name, which may have accents, spaces or emoji.
pub(crate) fn package_name(name: &str) -> String {
    let mut package = slug(name);
    package.truncate(MAX_PACKAGE_NAME);
    let package = package.trim_end_matches(SEPARATORS);
    // npm refuses these two names.
    if matches!(package, "" | "node_modules" | "favicon.ico") {
        return DEFAULT_PACKAGE.into();
    }
    package.into()
}
