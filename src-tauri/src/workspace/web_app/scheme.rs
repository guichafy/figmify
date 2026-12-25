//! Chooses the colors of the shadcn, Cupertino and Material apps. The page is light or dark like the
//! background of the profile, and the other colors must be legible on it.
use super::color::{Color, BLACK, WHITE};
use super::theme::brand;
use super::Stack;
use crate::design_systems::DesignSystemProfile;
use crate::figma::tokens::DesignToken;
use std::collections::BTreeMap;

const TEXT: f64 = 4.5;
const CONTROL: f64 = 3.0;

/// How much of the brand goes into `brandTone`, in `theme.ts`.
const BRAND_SHARE: f64 = 0.3;

/// The variables that the styles of a stack read.
struct Variables {
    page: &'static str,
    /// Share their texts with the page, so they must be light or dark like it.
    surfaces: &'static [&'static str],
    /// Text or control, what is behind it and the minimum contrast.
    pairs: &'static [(&'static str, &'static [&'static str], f64)],
    /// Values when the profile has none. The first is for light pages. The second is the one in the
    /// styles, which already have it, or empty when the styles only read the variable in light pages.
    defaults: &'static [(&'static str, &'static str, &'static str)],
    /// Name of the variable in Figma, when it is not the same with or without `color/`.
    figma_names: &'static [(&'static str, &'static str)],
}

const SHADCN: Variables = Variables {
    page: "--background",
    surfaces: &["--card", "--popover"],
    pairs: &[
        (
            "--foreground",
            &["--background", "--card", "--popover"],
            TEXT,
        ),
        ("--card-foreground", &["--card"], TEXT),
        ("--popover-foreground", &["--popover"], TEXT),
        (
            "--muted-foreground",
            &["--background", "--card", "--popover"],
            TEXT,
        ),
        ("--primary-foreground", &["--primary"], TEXT),
        ("--secondary-foreground", &["--secondary"], TEXT),
        ("--accent-foreground", &["--accent"], TEXT),
        ("--destructive-foreground", &["--destructive"], TEXT),
        ("--sidebar-foreground", &["--sidebar"], TEXT),
        ("--sidebar-primary-foreground", &["--sidebar-primary"], TEXT),
        ("--sidebar-accent-foreground", &["--sidebar-accent"], TEXT),
        ("--input", &["--background"], CONTROL),
        ("--ring", &["--background"], CONTROL),
    ],
    defaults: &[
        ("--background", "#ffffff", "#09090b"),
        ("--foreground", "#09090b", "#fafafa"),
        ("--card", "#ffffff", "#18181b"),
        ("--card-foreground", "#09090b", "#fafafa"),
        ("--popover", "#ffffff", "#18181b"),
        ("--popover-foreground", "#09090b", "#fafafa"),
        ("--primary", "#18181b", "#fafafa"),
        ("--primary-foreground", "#fafafa", "#18181b"),
        ("--secondary", "#f4f4f5", "#27272a"),
        ("--secondary-foreground", "#18181b", "#fafafa"),
        ("--muted", "#f4f4f5", "#27272a"),
        ("--muted-foreground", "#3f3f46", "#a1a1aa"),
        ("--accent", "#f4f4f5", "#27272a"),
        ("--accent-foreground", "#18181b", "#fafafa"),
        ("--destructive", "#b91c1c", "#b91c1c"),
        ("--destructive-foreground", "#fafafa", "#fafafa"),
        ("--border", "#e4e4e7", "#27272a"),
        ("--input", "#71717a", "#71717a"),
        ("--ring", "#52525b", "#d4d4d8"),
        ("--chart-1", "#2563eb", "#3b82f6"),
        ("--chart-2", "#047857", "#10b981"),
        ("--chart-3", "#b45309", "#f59e0b"),
        ("--chart-4", "#9333ea", "#a855f7"),
        ("--chart-5", "#e11d48", "#f43f5e"),
        ("--sidebar", "#fafafa", "#18181b"),
        ("--sidebar-foreground", "#09090b", "#fafafa"),
        ("--sidebar-primary", "#18181b", "#fafafa"),
        ("--sidebar-primary-foreground", "#fafafa", "#18181b"),
        ("--sidebar-accent", "#e4e4e7", "#27272a"),
        ("--sidebar-accent-foreground", "#18181b", "#fafafa"),
        ("--sidebar-border", "#e4e4e7", "#27272a"),
        ("--sidebar-ring", "#52525b", "#d4d4d8"),
    ],
    figma_names: &[],
};

const CUPERTINO: Variables = Variables {
    page: "--cupertino-window",
    surfaces: &["--cupertino-material"],
    pairs: &[
        (
            "--cupertino-text",
            &["--cupertino-window", "--cupertino-material"],
            TEXT,
        ),
        (
            "--cupertino-text-secondary",
            &["--cupertino-window", "--cupertino-material"],
            TEXT,
        ),
        ("--cupertino-accent", &["--cupertino-window"], CONTROL),
    ],
    defaults: &[
        ("--cupertino-window", "#f5f5f7", "#1c1c1e"),
        ("--cupertino-material", "#ffffff", "#2c2c2e"),
        ("--cupertino-text", "#1d1d1f", "#f5f5f7"),
        ("--cupertino-text-secondary", "#48484a", "#aeaeb2"),
        ("--cupertino-accent", "#007aff", "#007aff"),
        ("--cupertino-control", "#e5e5ea", "#48484a"),
        ("--cupertino-fill", "#e5e5ea", "#3a3a3c"),
        (
            "--cupertino-separator",
            "rgb(0 0 0 / 0.12)",
            "rgb(255 255 255 / 0.12)",
        ),
        (
            "--cupertino-field-border",
            "rgb(0 0 0 / 0.5)",
            "rgb(255 255 255 / 0.4)",
        ),
        ("--cupertino-blue", "#007aff", "#0a84ff"),
        ("--cupertino-green", "#248a3d", "#30d158"),
        ("--cupertino-orange", "#c93400", "#ff9f0a"),
        ("--cupertino-purple", "#8944ab", "#bf5af2"),
        ("--cupertino-red", "#d70015", "#ff453a"),
    ],
    figma_names: &[
        ("--cupertino-window", "--color-macos-window-bg"),
        ("--cupertino-material", "--color-macos-material-card"),
        ("--cupertino-accent", "--color-macos-accent-blue"),
    ],
};

const MATERIAL: Variables = Variables {
    page: "--md-sys-color-surface",
    surfaces: &["--md-sys-color-surface-container"],
    pairs: &[
        (
            ON_SURFACE,
            &["--md-sys-color-surface", "--md-sys-color-surface-container"],
            TEXT,
        ),
        (
            "--md-sys-color-on-surface-variant",
            &["--md-sys-color-surface", "--md-sys-color-surface-container"],
            TEXT,
        ),
        (
            "--md-sys-color-error",
            &["--md-sys-color-surface", "--md-sys-color-surface-container"],
            TEXT,
        ),
        ("--md-sys-color-on-error", &["--md-sys-color-error"], TEXT),
        (
            "--md-sys-color-secondary",
            &["--md-sys-color-surface", "--md-sys-color-surface-container"],
            TEXT,
        ),
        (
            "--md-sys-color-on-secondary",
            &["--md-sys-color-secondary"],
            TEXT,
        ),
        (
            "--md-sys-color-outline",
            &["--md-sys-color-surface", "--md-sys-color-surface-container"],
            CONTROL,
        ),
    ],
    defaults: &[
        ("--md-sys-color-surface", "#FFFFFF", "#131314"),
        ("--md-sys-color-surface-container", "#F0F4F9", "#1E1F20"),
        (ON_SURFACE, "#1F1F1F", "#E3E3E3"),
        ("--md-sys-color-on-surface-variant", "#444746", "#C4C7C5"),
        ("--md-sys-color-outline", "#747775", "#8E918F"),
        ("--md-sys-color-error", "#B3261E", "#F2B8B5"),
        ("--md-sys-color-on-error", "#FFFFFF", "#601410"),
        ("--md-sys-color-secondary", "#7B1FA2", ""),
        ("--md-sys-color-on-secondary", "#FFFFFF", ""),
    ],
    figma_names: &[],
};

const ON_SURFACE: &str = "--md-sys-color-on-surface";

pub(super) struct Theme {
    pub light: bool,
    pub tokens: Vec<DesignToken>,
    /// Colors of the profile that the app replaces, because they would be hard to see.
    pub replaced: Vec<String>,
}

pub(super) fn theme(ds: &DesignSystemProfile, stack: Stack) -> Theme {
    let variables = match stack {
        // Its styles have fixed colors and only read the brand.
        Stack::Tailwind => {
            return Theme {
                light: true,
                tokens: ds.reference_tokens.clone(),
                replaced: vec![],
            }
        }
        Stack::Shadcn => &SHADCN,
        Stack::Cupertino => &CUPERTINO,
        Stack::Mui => &MATERIAL,
    };
    let page = variables
        .find(&ds.reference_tokens, variables.page)
        .and_then(|token| Color::parse(&token.value));
    let light = page.is_some_and(|page| page.over(WHITE).is_light());

    let mut tokens = ds.reference_tokens.clone();
    if light {
        // The presets are dark, and a file rarely has all of their tokens.
        tokens.retain(|token| {
            token.token_type != "color" || !token.source_doc.starts_with("Preset: ")
        });
    }
    let tone_of = (stack == Stack::Mui)
        .then(|| Color::parse(brand(ds)))
        .flatten();
    let (chosen, replaced) = choose(variables, &tokens, light, tone_of);

    let value_of = |name: &str| chosen.get(name).map(String::as_str);
    tokens.retain(|token| value_of(&token.css_var).is_none_or(|value| value == token.value));
    for (name, _, dark) in variables.defaults {
        let Some(value) = chosen.get(name) else {
            continue;
        };
        // The styles already have the values for dark pages.
        if (light || value != dark) && !tokens.iter().any(|token| token.css_var == *name) {
            tokens.push(DesignToken::profile_token(
                *name, *name, *name, "", "color", value, "",
            ));
        }
    }
    Theme {
        light,
        tokens,
        replaced,
    }
}

/// A value for each variable. The ones of the profile are kept when they are legible.
fn choose(
    variables: &Variables,
    tokens: &[DesignToken],
    light: bool,
    tone_of: Option<Color>,
) -> (BTreeMap<&'static str, String>, Vec<String>) {
    let default = |name: &str| {
        let mut found = variables
            .defaults
            .iter()
            .filter(|(variable, ..)| *variable == name);
        let (_, on_light, on_dark) = found.next().expect("variable with a default");
        if light {
            *on_light
        } else {
            *on_dark
        }
    };
    let mut replaced = Vec::new();
    let mut chosen: BTreeMap<&'static str, String> = BTreeMap::new();
    for (name, ..) in variables.defaults {
        if default(name).is_empty() {
            continue;
        }
        let own = variables
            .find(tokens, name)
            .filter(|token| Color::parse(&token.value).is_some());
        chosen.insert(
            name,
            own.map_or(default(name), |token| &token.value).to_owned(),
        );
    }

    let color = |value: &str| Color::parse(value).expect("valid color");
    let page = color(&chosen[variables.page]).over(if light { WHITE } else { BLACK });
    for name in variables.surfaces {
        if color(&chosen[name]).over(page).is_light() != light {
            replaced.push(format!("{name}: {}", chosen[name]));
            chosen.insert(name, default(name).to_owned());
        }
    }
    for (name, behind, minimum) in variables.pairs {
        if !chosen.contains_key(name) {
            continue;
        }
        let behind: Vec<Color> = behind
            .iter()
            .map(|name| color(&chosen[name]).over(page))
            .collect();
        let legible = |value: &str| {
            let color = color(value);
            let tone = tone_of.filter(|_| *name == ON_SURFACE);
            behind.iter().all(|behind| {
                let visible = |color: Color| color.over(*behind).contrast(*behind) >= *minimum;
                visible(color) && tone.is_none_or(|brand| visible(brand.mixed(BRAND_SHARE, color)))
            })
        };
        if legible(&chosen[name]) {
            continue;
        }
        if chosen[name] != default(name) {
            replaced.push(format!("{name}: {}", chosen[name]));
        }
        let value = if legible(default(name)) {
            default(name)
        } else if behind[0].is_light() {
            "#000000"
        } else {
            "#FFFFFF"
        };
        chosen.insert(name, value.to_owned());
    }
    (chosen, replaced)
}

impl Variables {
    /// The color of the profile for a variable: mapped by a person, with the same name, or with the
    /// name that it has after a sync with Figma.
    fn find<'a>(&self, tokens: &'a [DesignToken], name: &str) -> Option<&'a DesignToken> {
        let figma_name = self
            .figma_names
            .iter()
            .find(|(variable, _)| *variable == name);
        let prefixed = format!("--color-{}", name.trim_start_matches("--"));
        let colors = || tokens.iter().filter(|token| token.token_type == "color");
        colors()
            .find(|token| token.mapped_code_token.as_deref() == Some(name))
            .or_else(|| colors().find(|token| token.css_var == name))
            .or_else(|| colors().find(|token| token.css_var == prefixed))
            .or_else(|| {
                colors().find(|token| figma_name.is_some_and(|(_, figma)| token.css_var == *figma))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design_systems::DesignSystemStore;

    const STACKS: [(&str, Stack); 3] = [
        ("shadcn-ui", Stack::Shadcn),
        ("cupertino-ui", Stack::Cupertino),
        ("material-design-3", Stack::Mui),
    ];

    fn variables(stack: Stack) -> &'static Variables {
        match stack {
            Stack::Shadcn => &SHADCN,
            Stack::Cupertino => &CUPERTINO,
            _ => &MATERIAL,
        }
    }

    fn builtin(id: &str) -> DesignSystemProfile {
        let profiles = DesignSystemStore::with_builtin_presets().profiles;
        profiles.into_iter().find(|ds| ds.id == id).unwrap()
    }

    fn token(name: &str, value: &str) -> DesignToken {
        DesignToken::profile_token(name, name, name, "Cores", "color", value, "DS.fig")
    }

    fn value<'a>(theme: &'a Theme, name: &str) -> Option<&'a str> {
        let mut found = theme.tokens.iter().filter(|token| token.css_var == name);
        let value = found.next().map(|token| token.value.as_str());
        assert!(found.next().is_none(), "{name} is written twice");
        value
    }

    #[test]
    fn builtin_profiles_keep_their_colors() {
        for (id, stack) in STACKS {
            let ds = builtin(id);
            let theme = theme(&ds, stack);
            let written: Vec<_> = theme
                .tokens
                .iter()
                .map(|t| (&t.css_var, &t.value))
                .collect();
            let own: Vec<_> = ds
                .reference_tokens
                .iter()
                .map(|t| (&t.css_var, &t.value))
                .collect();
            assert_eq!(written, own, "{id}");
            assert!(
                !theme.light && theme.replaced.is_empty(),
                "{id}: {:?}",
                theme.replaced
            );
        }
    }

    #[test]
    fn the_background_decides_the_scheme() {
        for (id, stack) in STACKS {
            for (background, light) in [
                (Some("#fff"), true),
                (Some("#F5F5F7FF"), true),
                (Some("rgb(250, 250, 250)"), true),
                (Some("hsl(40 30% 96%)"), true),
                (Some("oklch(97% 0.01 90)"), true),
                (Some("#8A8A8A"), true),
                (Some("#111"), false),
                (Some("hsl(240 10% 4%)"), false),
                (Some("oklch(0.2 0.02 260 / 0.9)"), false),
                (Some("branco"), false),
                (Some("rgb(255, 255)"), false),
                (None, false),
            ] {
                let mut ds = builtin(id);
                let page = variables(stack).page;
                ds.reference_tokens.retain(|token| token.css_var != page);
                ds.reference_tokens
                    .extend(background.map(|value| token(page, value)));
                assert_eq!(theme(&ds, stack).light, light, "{id}: {background:?}");
            }
        }
    }

    // Whatever the profile has, each text and control of the app must be visible.
    #[test]
    fn every_pair_is_legible_on_any_background() {
        for (_, stack) in STACKS {
            let variables = variables(stack);
            for page in [
                "#FFFFFF", "#D8CFC0", "#8A8A8A", "#777777", "#5A5A5A", "#2B2930", "#000000",
            ] {
                for other in [
                    None,
                    Some("#FFFFFF"),
                    Some("#808080"),
                    Some("#FACC15"),
                    Some("#00000040"),
                    Some("#000000"),
                ] {
                    for brand in ["#FFFDE7", "#000080", "#000000"] {
                        let mut ds = builtin("acme-ds");
                        ds.brand_color = brand.into();
                        ds.reference_tokens = vec![token(variables.page, page)];
                        for (name, ..) in variables.defaults {
                            ds.reference_tokens.extend(
                                other
                                    .filter(|_| *name != variables.page)
                                    .map(|value| token(name, value)),
                            );
                        }
                        let theme = theme(&ds, stack);
                        let default = |name: &str| {
                            let mut all = variables.defaults.iter();
                            all.find(|(variable, ..)| *variable == name).unwrap().2
                        };
                        let color = |name: &str| {
                            Color::parse(value(&theme, name).unwrap_or(default(name))).unwrap()
                        };
                        let page_color = color(variables.page);
                        for (name, behind, minimum) in variables.pairs {
                            // Not read by the styles for dark pages.
                            if !theme.light && default(name).is_empty() {
                                continue;
                            }
                            for behind in *behind {
                                let below = color(behind).over(page_color);
                                let contrast = color(name).over(below).contrast(below);
                                assert!(
                                    contrast >= *minimum,
                                    "{name} on {behind}: {contrast:.2} ({page}, {other:?})"
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn colors_of_the_profile_are_found_by_their_figma_names() {
        let mut ds = builtin("shadcn-ui");
        let mut mapped = token("--surface-card", "#FFF7ED");
        mapped.mapped_code_token = Some("--card".into());
        ds.reference_tokens = vec![
            token("--color-background", "#FFFBEB"),
            token("--color-primary", "#4F46E5"),
            token("--color-input", "#FDE68A"),
            mapped,
        ];
        let theme = theme(&ds, Stack::Shadcn);
        assert_eq!(value(&theme, "--background"), Some("#FFFBEB"));
        assert_eq!(value(&theme, "--primary"), Some("#4F46E5"));
        assert_eq!(value(&theme, "--card"), Some("#FFF7ED"));
        assert_eq!(value(&theme, "--input"), Some("#71717a"));
        assert_eq!(value(&theme, "--color-input"), Some("#FDE68A"));
        assert_eq!(theme.replaced, ["--input: #FDE68A"]);
    }

    // The values for dark pages are also in the styles, which work without this module.
    #[test]
    fn defaults_are_the_ones_in_the_styles() {
        let variable = regex::Regex::new(r"var\((--[\w-]+), ((?:#|rgb\()[^)]+\)?)\)").unwrap();
        for (id, stack) in STACKS {
            let files = super::super::render("Loja", &builtin(id)).unwrap();
            let path = if stack == Stack::Mui {
                "src/theme.ts"
            } else {
                "src/styles/index.css"
            };
            let styles = files
                .into_iter()
                .find(|file| file.path == path)
                .unwrap()
                .bytes;
            let styles = String::from_utf8(styles).unwrap();
            let mut read: Vec<_> = variable
                .captures_iter(&styles)
                .map(|c| (c[1].to_owned(), c[2].to_owned()))
                .collect();
            let mut known: Vec<_> = variables(stack)
                .defaults
                .iter()
                .filter(|(_, _, dark)| !dark.is_empty())
                .map(|(name, _, dark)| (name.to_string(), dark.to_string()))
                .collect();
            read.sort();
            read.dedup();
            known.sort();
            assert_eq!(read, known, "{id}");
        }
    }
}
