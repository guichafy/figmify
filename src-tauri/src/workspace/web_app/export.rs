//! Completes the stylesheets exported from Tokens. The default target in an app created by Figmify is
//! its theme file, which also has the brand and only colors that are legible on the page.
use super::color::Color;
use super::scheme::{self, Theme};
use super::theme::{is_written, readable_on, replaced_comment};
use super::{Stack, THEME_FILE};
use crate::acp::files::scoped_entry;
use crate::figma::tokens::{DesignToken, EXPORT_HEADER};
use regex::Regex;
use std::path::Path;

const START: &str = "\n\n/* What the app needs from this file besides the tokens. */\n";

/// Adds what the app in `root` needs to an export, which may already have it from an earlier call.
/// Other repositories and other contents stay the same.
pub(crate) fn complete_export(root: &Path, content: &str, tokens: &[DesignToken]) -> String {
    let app = App::read(root).filter(|_| content.starts_with(EXPORT_HEADER));
    let Some(app) = app else {
        return content.into();
    };
    let export = content.split(START).next().unwrap_or(content);
    let tokens: Vec<_> = tokens.iter().map(|token| app.in_mode(token)).collect();
    let mut css = format!(
        "{export}{START}:root {{\n  --brand: {};\n  --brand-foreground: {};\n}}\n",
        app.brand, app.brand_foreground
    );
    let Some(light) = app.light else {
        return css;
    };
    let theme = scheme::resolve(&tokens, &app.brand, app.stack, Some(light));
    let values = needed(export, &theme);
    if !values.is_empty() {
        let page = if light { "light" } else { "dark" };
        css += &format!(
            "\n/*\n * Values for the page as it is now, which is {page}. They replace the ones above.\n * In a page with another mode, the ones above apply.\n */\n{} {{\n{values}}}\n",
            app.selector()
        );
    }
    css + &replaced_comment(&theme)
}

/// The variables of the app that the export lacks or gives another value to.
fn needed(export: &str, theme: &Theme) -> String {
    let sizes = theme
        .tokens
        .iter()
        .filter(|token| token.token_type == "dimension" && is_written(token))
        .map(|token| (token.css_var.as_str(), token.value.as_str()));
    let colors = theme
        .colors
        .iter()
        .map(|(name, value)| (*name, value.as_str()));
    // `@theme` is only for Tailwind, which may leave out variables or use them for its utilities.
    let read_by_the_app = !export.contains("\n@theme {");
    colors
        .chain(sizes)
        .filter(|(name, value)| {
            let declared = export.matches(&format!("  {name}: ")).count();
            let same = export.contains(&format!("\n  {name}: {value};\n"));
            !(read_by_the_app && declared == 1 && same)
        })
        .map(|(name, value)| format!("  {name}: {value};\n"))
        .collect()
}

/// An app created by Figmify, as its files are now.
struct App {
    stack: Stack,
    /// `None` when a person made it switch modes.
    light: Option<bool>,
    brand: String,
    brand_foreground: String,
}

impl App {
    fn read(root: &Path) -> Option<Self> {
        let read = |path: &str| std::fs::read_to_string(scoped_entry(root, path).ok()?).ok();
        let styles = read("src/styles/index.css")?;
        if !styles.contains(r#"@import "./theme.css";"#) {
            return None;
        }
        let project_brand = color_after(&read("src/project.ts")?, r#"\bbrand: ""#)?;

        let mui =
            read("src/theme.ts").filter(|theme| theme.contains("var(--md-sys-color-surface,"));
        let (stack, light) = if let Some(theme) = mui {
            (Stack::Mui, literal_mode(&theme))
        } else if styles.contains("var(--background,") {
            (Stack::Shadcn, Some(!has_dark_class(&read("index.html")?)))
        } else if styles.contains("var(--cupertino-window,") {
            (
                Stack::Cupertino,
                Some(!has_dark_class(&read("index.html")?)),
            )
        } else if styles.contains("var(--brand)") {
            (Stack::Tailwind, Some(true))
        } else {
            return None;
        };
        // A person may have changed the brand in the styles. MUI only reads the one of the project.
        let theme = read(THEME_FILE).filter(|_| stack != Stack::Mui);
        // An earlier export may have tokens with the same names above what the app needs.
        let theme = theme.map(|css| match css.split_once(START) {
            Some((_, needed)) => needed.to_owned(),
            None => css,
        });
        let changed = |name: &str| color_after(theme.as_deref()?, &format!(r"\s{name}: "));
        let brand = changed("--brand").unwrap_or(project_brand);
        Some(Self {
            stack,
            light,
            brand_foreground: changed("--brand-foreground")
                .unwrap_or_else(|| readable_on(&brand).into()),
            brand,
        })
    }

    /// The token with the value that it has in the mode of the page.
    fn in_mode(&self, token: &DesignToken) -> DesignToken {
        let names: &[&str] = match self.light {
            Some(false) => &["dark"],
            _ => &["light", "default"],
        };
        let mut modes = token.mode_values.iter();
        let found = modes.find(|(mode, _)| names.contains(&mode.to_lowercase().as_str()));
        let mut token = token.clone();
        if let Some((_, value)) = found {
            token.value = value.clone();
        }
        token
    }

    /// Only the page as it is now, so the modes of the export still work in a page that changes.
    fn selector(&self) -> &'static str {
        match (self.stack, self.light) {
            (Stack::Shadcn | Stack::Cupertino, Some(false)) => ":root.dark:not([data-theme])",
            (Stack::Shadcn | Stack::Cupertino, _) => ":root:not(.dark):not([data-theme])",
            _ => ":root:not([data-theme])",
        }
    }
}

fn color_after(source: &str, prefix: &str) -> Option<String> {
    let color = Regex::new(&format!(r"{prefix}([^;\x22\n]+)")).expect("valid pattern");
    let value = color.captures(source)?[1].to_owned();
    Color::parse(&value).map(|_| value)
}

/// Whether the theme is light, when it has one mode.
fn literal_mode(theme: &str) -> Option<bool> {
    let mode = Regex::new(r#"\bmode:\s*["'](light|dark)["']"#).expect("valid pattern");
    Some(&mode.captures(theme)?[1] == "light")
}

fn has_dark_class(html: &str) -> bool {
    let class = Regex::new(r#"<html\b[^>]*\bclass="([^"]*)""#).expect("valid pattern");
    let classes = class.captures(html);
    classes.is_some_and(|found| found[1].split_whitespace().any(|class| class == "dark"))
}
