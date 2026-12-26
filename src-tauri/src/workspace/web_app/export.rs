//! Completes the stylesheets exported from Tokens. The default target in an app created by Figmify is
//! its theme file, which also has the brand and only colors that are legible on the page.
use super::color::Color;
use super::scheme::{self, shown, Theme};
use super::theme::{is_written, readable_on, replaced_comment};
use super::{Stack, THEME_FILE};
use crate::design_systems::mui_modes::MuiModes;
use crate::dev_server::{read_limited, read_up_to, safe_file};
use crate::figma::css::is_value;
use crate::figma::tokens::{DesignToken, EXPORT_HEADER};
use regex::Regex;
use std::path::Path;

/// A person may paste a lot into the theme, and giving up on reading it would lose the brand.
const MAX_THEME_BYTES: u64 = 8 * 1024 * 1024;

const START: &str = "\n\n/* What the app needs from this file besides the tokens. */\n";

/// True only when `root` matches the concrete layout of an app created by Figmify.
pub(crate) fn is_figmify_app(root: &Path) -> bool {
    App::read(root).is_some()
}

/// Adds what the app in `root` needs to an export, which may already have it from an earlier call.
/// Other repositories and other contents stay the same.
pub(crate) fn complete_export(root: &Path, content: &str, tokens: &[DesignToken]) -> String {
    if !content.starts_with(EXPORT_HEADER) {
        return content.into();
    }
    let export = content.split(START).next().unwrap_or(content);
    let Some(mut app) = App::read(root) else {
        return content.into();
    };
    let tokens: Vec<_> = tokens.iter().map(|token| app.in_mode(token)).collect();
    app.take_brand(&tokens);
    let css = app.complete(export, &tokens);
    // The variables in the brand may not exist anymore, because the export replaces the whole file.
    if !app.finds(&css, "--brand", &app.brand) {
        app.ignore_brand();
    } else if !app.finds(&css, "--brand-foreground", &app.brand_foreground) {
        app.brand_foreground = readable_on(&app.brand).into();
    } else {
        return css;
    }
    app.complete(export, &tokens)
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
    /// `None` when a person made it switch modes or when nothing says which one it has.
    light: Option<bool>,
    styles: String,
    project_brand: String,
    /// Whether the app uses the brand of the styles, and not only the one of the project.
    reads_brand: bool,
    brand: String,
    brand_foreground: String,
    /// Brands that the app cannot have, for the comment that lists the colors it ignores.
    ignored: Vec<String>,
}

impl App {
    fn read(root: &Path) -> Option<Self> {
        let read = |path: &str| read_limited(&safe_file(root, path).ok()??).ok();
        let styles = read("src/styles/index.css")?;
        if !matches(&styles, r#"@import\s+["']\./theme\.css["']"#) {
            return None;
        }
        let project_brand = captured(&read("src/project.ts")?, r#"\bbrand:\s*["']([^"']+)["']"#)?;
        Color::parse(&project_brand)?;

        let mui =
            read("src/theme.ts").filter(|theme| theme.contains("var(--md-sys-color-surface,"));
        let mut reads_brand = true;
        let (stack, light) = if let Some(theme) = mui {
            reads_brand = theme.contains("var(--brand,");
            let mut modes = MuiModes::default();
            modes.read(&theme);
            (Stack::Mui, modes.only_light())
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
        // Modes in the export do not count: they do not change a page that is always light or dark.
        let follows_system = matches(&styles, r"prefers-color-scheme\s*:\s*(?:dark|light)");
        let mut app = Self {
            stack,
            light: light.filter(|_| !follows_system),
            styles,
            reads_brand,
            brand_foreground: readable_on(&project_brand).into(),
            brand: project_brand.clone(),
            project_brand,
            ignored: Vec::new(),
        };
        let read_theme = || read_up_to(&safe_file(root, THEME_FILE).ok()??, MAX_THEME_BYTES).ok()?;
        if let Some(theme) = read_theme().filter(|_| reads_brand) {
            app.keep_brand(&theme);
        }
        Some(app)
    }

    /// Keeps the brand that a person or an earlier export wrote in the styles.
    fn keep_brand(&mut self, theme: &str) {
        // An earlier export may have tokens with the same names above what the app needs.
        let own = theme.split_once(START).map_or(theme, |(_, own)| own);
        let comments = Regex::new(r"(?s)/\*.*?\*/").expect("valid pattern");
        let own = comments.replace_all(own, " ");
        let value = |name: &str| {
            let value = captured(&own, &format!(r"[\s{{;]{name}\s*:([^;}}]+)"))?;
            Some(value.split_whitespace().collect::<Vec<_>>().join(" "))
        };
        let Some(brand) = value("--brand") else {
            return;
        };
        self.brand_foreground = value("--brand-foreground")
            .filter(|foreground| is_value(foreground))
            .unwrap_or_else(|| readable_on(&brand).into());
        self.brand = brand;
        if !is_value(&self.brand) {
            self.ignore_brand();
        }
    }

    /// A token that a person mapped to the brand replaces the one of the app.
    fn take_brand(&mut self, tokens: &[DesignToken]) {
        let mut mapped = tokens
            .iter()
            .filter(|token| token.mapped_code_token.as_deref() == Some("--brand"));
        let Some(token) = mapped.find(|token| Color::parse(&token.value).is_some()) else {
            return;
        };
        self.brand.clone_from(&token.value);
        self.brand_foreground = readable_on(&self.brand).into();
        if !self.reads_brand {
            self.ignore_brand();
        }
    }

    /// Goes back to the brand of the project.
    fn ignore_brand(&mut self) {
        let ignored = format!("--brand: {} (ignored)", shown(&self.brand));
        self.ignored.push(ignored);
        self.brand.clone_from(&self.project_brand);
        self.brand_foreground = readable_on(&self.brand).into();
    }

    /// Whether the variables in the value of `name` are in the export or in the styles.
    fn finds(&self, css: &str, name: &str, value: &str) -> bool {
        let variable = Regex::new(r"var\(\s*(--[^\s,()]+)\s*\)").expect("valid pattern");
        let mut names = variable.captures_iter(value);
        names.all(|found| {
            let declaration = format!("{}:", &found[1]);
            &found[1] != name
                && [css, &self.styles]
                    .iter()
                    .any(|css| css.contains(&declaration))
        })
    }

    /// The export with the brand and the values that the page reads.
    fn complete(&self, export: &str, tokens: &[DesignToken]) -> String {
        let mut css = format!(
            "{export}{START}:root {{\n  --brand: {};\n  --brand-foreground: {};\n}}\n",
            self.brand, self.brand_foreground
        );
        let mut replaced = self.ignored.clone();
        if let Some(light) = self.light {
            let theme = scheme::resolve(tokens, &self.brand, self.stack, Some(light));
            let values = needed(export, &theme);
            if !values.is_empty() {
                let page = if light { "light" } else { "dark" };
                let (selector, change) = self.selector();
                css += &format!(
                    "\n/*\n * Values for the page as it is now, which is {page}. They replace the ones above, whatever the\n * mode of the system is, until <html> {change} or gets the attribute data-theme.\n */\n{selector} {{\n{values}}}\n"
                );
            }
            replaced.extend(theme.replaced);
        } else {
            css += "\n/*\n * The page switches modes, or its mode is unknown, so only the brand was added. Variables that are\n * not above have the values in the styles of the app. Check the contrast in each mode.\n */\n";
        }
        css + &replaced_comment(&replaced)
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

    /// Only the page as it is now, so the modes of the export still work in a page that changes. Also
    /// says which change that is.
    fn selector(&self) -> (&'static str, &'static str) {
        match (self.stack, self.light) {
            (Stack::Shadcn | Stack::Cupertino, Some(false)) => {
                (":root.dark:not([data-theme])", "loses the class dark")
            }
            _ => (":root:not(.dark):not([data-theme])", "gets the class dark"),
        }
    }
}

fn matches(source: &str, pattern: &str) -> bool {
    Regex::new(pattern).expect("valid pattern").is_match(source)
}

fn captured(source: &str, pattern: &str) -> Option<String> {
    let pattern = Regex::new(pattern).expect("valid pattern");
    Some(pattern.captures(source)?[1].to_owned())
}

fn has_dark_class(html: &str) -> bool {
    let classes = captured(html, r#"<html\b[^>]*\bclass=["']([^"']*)["']"#);
    classes.is_some_and(|classes| classes.split_whitespace().any(|class| class == "dark"))
}
