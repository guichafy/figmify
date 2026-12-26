//! Parse pasted text locally. Only validated fields and declarations reach the draft.
use super::*;

const MAX_CSS_BYTES: usize = 256 * 1024;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ThemeImportKind {
    Preset,
    Css,
}

#[derive(Default, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeImportResult {
    pub source_version: Option<String>,
    pub font: Option<String>,
    pub radius_source: Option<RadiusSource>,
    pub style: Option<String>,
    pub base_color: Option<String>,
    pub accent_theme: Option<String>,
    pub radius: Option<String>,
    pub icon_library: Option<String>,
    pub base: Option<String>,
    pub light_css: BTreeMap<String, String>,
    pub dark_css: BTreeMap<String, String>,
    pub ignored: Vec<String>,
    pub incompatible: Vec<String>,
}

pub(super) fn no_values() -> AppError {
    AppError::InvalidInput(
        "Nenhum valor compatível encontrado. Importe CSS ou parâmetros explícitos do Create."
            .into(),
    )
}

pub fn parse_theme_import(kind: ThemeImportKind, text: &str) -> AppResult<ThemeImportResult> {
    match kind {
        ThemeImportKind::Css => {
            let css = parse_tweakcn_css(text)?;
            let literals = |colors: BTreeMap<String, (String, String)>| {
                colors
                    .into_iter()
                    .map(|(key, (value, _))| (key, value))
                    .collect()
            };
            Ok(ThemeImportResult {
                radius: css.radius.map(|(value, _)| value),
                light_css: literals(css.light_colors),
                dark_css: literals(css.dark_colors),
                ignored: css.ignored,
                ..Default::default()
            })
        }
        ThemeImportKind::Preset => {
            if text.len() > MAX_CSS_BYTES {
                return Err(AppError::InvalidInput(
                    "O preset excede o limite de 256 KiB.".into(),
                ));
            }
            let raw = text.trim();
            if !raw.is_empty()
                && !raw.contains('?')
                && !raw.starts_with('-')
                && !raw.contains(char::is_whitespace)
            {
                return presets::decode_preset(raw);
            }
            presets::resolve(preset_parameters(raw))
        }
    }
}

// MCP still resolves explicit arguments before unnormalized fields from presetText.
pub(super) fn parse_preset_text(raw: &str) -> ThemeImportResult {
    preset_parameters(raw).fields
}

fn preset_parameters(raw: &str) -> presets::Parameters {
    let mut params = presets::Parameters::default();
    let out = &mut params.fields;
    let mut record = |key: &str, value: &str| {
        let key = key.trim();
        let field = match key.to_ascii_lowercase().as_str() {
            "preset" => &mut params.code,
            "menucolor" | "menu-color" => &mut params.menu_color,
            "menuaccent" | "menu-accent" => &mut params.menu_accent,
            "chartcolor" | "chart-color" => &mut params.chart_color,
            "fontheading" | "font-heading" => &mut params.font_heading,
            "font" => &mut out.font,
            "style" => &mut out.style,
            "basecolor" | "base_color" | "base-color" => &mut out.base_color,
            "theme" | "accent" | "accenttheme" => &mut out.accent_theme,
            "radius" => &mut out.radius,
            "iconlibrary" | "icon_library" | "icon-library" => &mut out.icon_library,
            "base" => &mut out.base,
            _ => {
                // Never include unknown parameter values or addresses in diagnostics.
                if key.len() <= 48
                    && key
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
                {
                    out.ignored.push(key.to_owned());
                }
                return;
            }
        };
        if field.replace(value.trim().into()).is_some() {
            out.ignored.push(format!("{key} (valor anterior)"));
        }
    };
    if let Some((_, query)) = raw.trim().split_once('?') {
        if let Ok(url) = reqwest::Url::parse(&format!("https://example.invalid/?{query}")) {
            for (key, value) in url.query_pairs() {
                record(&key, &value);
            }
        }
    } else {
        let mut tokens = raw.split_whitespace().peekable();
        while let Some(token) = tokens.next() {
            let flag = match token {
                "-p" => "preset",
                "-b" => "base",
                _ => {
                    let Some(flag) = token.strip_prefix("--") else {
                        continue;
                    };
                    flag
                }
            };
            let (key, value) = flag.split_once('=').unwrap_or_else(|| {
                (
                    flag,
                    tokens.next_if(|s| !s.starts_with('-')).unwrap_or_default(),
                )
            });
            record(key, value.trim_matches(['"', '\'']));
        }
    }
    params
}

#[derive(Default)]
pub(super) struct ParsedTweakcnCss {
    pub(super) light_colors: BTreeMap<String, (String, String)>, // css_var -> (raw_css, hex)
    pub(super) dark_colors: BTreeMap<String, (String, String)>,
    pub(super) radius: Option<(String, f64)>,
    pub(super) ignored: Vec<String>,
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

pub(super) fn parse_tweakcn_css(raw: &str) -> AppResult<ParsedTweakcnCss> {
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
    let mut common = BTreeMap::<String, _>::new();
    let mut ignored = std::collections::BTreeSet::new();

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
            _ => {
                return Err(AppError::InvalidInput(
                    "Seletor CSS não permitido. Use `:root`, `.dark` ou `@theme inline`.".into(),
                ));
            }
        };

        for decl in body.split(';') {
            let decl = decl.trim();
            if decl.is_empty() {
                continue;
            }
            let Some((name, val)) = decl.split_once(':') else {
                return Err(AppError::InvalidInput("Declaração CSS inválida.".into()));
            };
            let name = name.trim();
            let val = val.trim();
            if !name.starts_with("--")
                || name.len() < 3
                || !name[2..]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-')
            {
                return Err(AppError::InvalidInput(
                    "Apenas propriedades personalizadas `--nome` são permitidas.".into(),
                ));
            }
            let mapped;
            let name = if target == "theme" {
                if val.starts_with("var(") || val.starts_with("calc(") {
                    ignored.insert(name.to_string());
                    continue;
                }
                mapped = name.replacen("--color-", "--", 1);
                mapped.as_str()
            } else {
                name
            };
            if name == "--radius" {
                let Some(parsed_r) = parse_radius_px(val) else {
                    return Err(AppError::InvalidInput(
                        "Valor de `--radius` inválido. Use de 0 a 4rem ou de 0 a 64px.".into(),
                    ));
                };
                out.radius = Some(parsed_r);
                continue;
            }
            if known.contains(&name) {
                let Some(color) = Color::parse(val) else {
                    return Err(AppError::InvalidInput(format!(
                        "Cor inválida para `{name}`. Use HEX, RGB, HSL ou OKLCH."
                    )));
                };
                let entry = (val.to_string(), color.to_hex());
                if target == "theme" {
                    common.insert(name.into(), entry);
                } else if target == "dark" {
                    out.dark_colors.insert(name.to_string(), entry);
                } else {
                    out.light_colors.insert(name.to_string(), entry);
                }
            } else {
                ignored.insert(name.to_string());
            }
        }
    }

    // Specific mode declarations outrank @theme regardless of block order.
    for (key, value) in common {
        out.light_colors
            .entry(key.clone())
            .or_insert_with(|| value.clone());
        out.dark_colors.entry(key).or_insert(value);
    }
    out.ignored = ignored.into_iter().collect();
    if out.light_colors.is_empty() && out.dark_colors.is_empty() && out.radius.is_none() {
        return Err(no_values());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn official_preset_roundtrips_supported_fields() {
        let parse = |text: &str| parse_theme_import(ThemeImportKind::Preset, text);
        // shadcn@4.24.1 public shadcn/preset.decodePreset examples.
        let legacy = parse("a2r6bw").unwrap();
        assert_eq!(legacy.style.as_deref(), Some("nova"));
        assert_eq!(legacy.base_color.as_deref(), Some("neutral"));
        assert_eq!(legacy.icon_library.as_deref(), Some("remixicon"));
        assert_eq!(legacy.base, None);
        assert_eq!(legacy.accent_theme, None);
        for value in ["indigo", "roboto", "medium"] {
            assert!(legacy.incompatible.iter().any(|line| line.contains(value)));
        }
        let default = parse("b0").unwrap();
        assert_eq!(
            default.source_version.as_deref(),
            Some(crate::design_systems::shadcn_cli::PACKAGE)
        );
        assert_eq!(default.font.as_deref(), Some("Inter"));
        assert_eq!(default.radius_source, Some(RadiusSource::Style));
        assert_eq!(default.style.as_deref(), Some("nova"));
        assert_eq!(default.base_color.as_deref(), Some("neutral"));
        assert_eq!(default.accent_theme.as_deref(), Some("default"));
        assert_eq!(default.icon_library.as_deref(), Some("lucide"));
        assert!(default
            .ignored
            .iter()
            .any(|line| line.contains("chartColor")));
        for base in ["radix", "base"] {
            let url = format!("https://ui.shadcn.com/create?preset=bJfiLvE&base={base}");
            let config = parse(&url).unwrap();
            assert_eq!(config.base.as_deref(), Some(base));
            assert_eq!(config.base_color.as_deref(), Some("gray"));
            assert_eq!(config.accent_theme.as_deref(), Some("green"));
            assert_eq!(config.style.as_deref(), Some("vega"));
            assert_eq!(config.icon_library.as_deref(), Some("lucide"));
        }
        let lyra = parse("--preset buHOyOm --base base").unwrap();
        assert_eq!(lyra.font.as_deref(), Some("JetBrains Mono"));
        assert_eq!(lyra.base.as_deref(), Some("base"));
        assert_eq!(lyra.style.as_deref(), Some("lyra"));
        assert_eq!(lyra.accent_theme.as_deref(), Some("blue"));
        assert_eq!(lyra.radius.as_deref(), Some("0rem"));
        let extended = parse("b8TBUtqxaN").unwrap();
        assert_eq!(extended.style.as_deref(), Some("rhea"));
        assert_eq!(extended.icon_library.as_deref(), Some("phosphor"));
        assert_eq!(extended.accent_theme.as_deref(), Some("yellow"));
        assert_eq!(extended.base_color, None);
        for value in ["instrument-serif", "ibm-plex-sans", "taupe", "large"] {
            assert!(extended
                .incompatible
                .iter()
                .any(|line| line.contains(value)));
        }
        for value in ["inverted-translucent", "bold", "teal"] {
            assert!(extended.ignored.iter().any(|line| line.contains(value)));
        }
        let overridden = parse("-b radix -p b0 --style maia --theme green").unwrap();
        assert_eq!(overridden.base.as_deref(), Some("radix"));
        assert_eq!(overridden.style.as_deref(), Some("maia"));
        assert_eq!(overridden.accent_theme.as_deref(), Some("green"));
        for invalid in [
            "b",
            "b!!",
            "b-invalid",
            "b4",
            "c0",
            "bzzzzzzzzz",
            "?preset=c0&style=nova",
            "--preset",
        ] {
            let error = parse(invalid).unwrap_err().to_string();
            assert!(error.contains("CSS") && error.contains("parâmetros"));
        }
    }

    #[test]
    fn create_parameters_are_merged_before_normalization() {
        let parse = |text: &str| parse_theme_import(ThemeImportKind::Preset, text).unwrap();
        for text in ["?preset=b0&radius=none", "--preset b0 --radius none"] {
            let flat = parse(text);
            assert_eq!(flat.radius.as_deref(), Some("0rem"));
            assert_eq!(flat.radius_source, None);
            assert!(flat.incompatible.is_empty());
        }
        let neutral = parse("?preset=b0&theme=neutral");
        assert_eq!(neutral.accent_theme.as_deref(), Some("default"));
        assert!(neutral.incompatible.is_empty());
        let stone = parse("--preset b0 --theme stone --base-color stone --radius default");
        assert_eq!(stone.accent_theme.as_deref(), Some("default"));
        assert_eq!(stone.radius_source, Some(RadiusSource::Style));
        assert!(stone.incompatible.is_empty());
        for text in [
            "?preset=a2r6bw&theme=green&font=inter&radius=0rem",
            "--preset a2r6bw --theme green --font inter --radius 0rem",
        ] {
            let updated = parse(text);
            assert_eq!(updated.accent_theme.as_deref(), Some("green"));
            assert_eq!(updated.radius.as_deref(), Some("0rem"));
            assert_eq!(updated.font.as_deref(), Some("Inter"));
            assert!(
                updated.incompatible.is_empty(),
                "{:?}",
                updated.incompatible
            );
        }
        let private = parse("?preset=b0&font=private-value&theme=private-value");
        assert_eq!(private.incompatible, ["Destaque", "Fonte"]);
        let labels =
            parse("?preset=b8TBUtqxaN&fontHeading=inherit&chartColor=gray&menuColor=default");
        assert!(!labels
            .incompatible
            .iter()
            .any(|line| line.contains("fontHeading")));
        assert_eq!(
            labels.ignored,
            [
                "menuColor (default)",
                "menuAccent (bold)",
                "chartColor (gray)"
            ]
        );
    }

    #[test]
    fn preset_fields_reach_draft_once() {
        let preset = parse_theme_import(
            ThemeImportKind::Preset,
            "?style=nova&theme=blue&radius=0.75rem&iconLibrary=tabler&baseColor=slate",
        )
        .unwrap();
        assert_eq!(preset.style.as_deref(), Some("nova"));
        assert_eq!(preset.base_color.as_deref(), Some("slate"));
        assert_eq!(preset.radius.as_deref(), Some("0.75rem"));
        assert_eq!(preset.icon_library.as_deref(), Some("tabler"));
        assert_eq!(preset.accent_theme.as_deref(), Some("blue"));
        let flags =
            parse_theme_import(ThemeImportKind::Preset, "--style lyra --theme blue").unwrap();
        assert_eq!(flags.style.as_deref(), Some("lyra"));
        assert_eq!(flags.accent_theme.as_deref(), Some("blue"));
        let encoded = parse_theme_import(
            ThemeImportKind::Preset,
            "?style=maia&style=%6eova&theme=%62lue",
        )
        .unwrap();
        assert_eq!(encoded.style.as_deref(), Some("nova"));
        assert_eq!(encoded.accent_theme.as_deref(), Some("blue"));
        assert!(!encoded.ignored.is_empty());
        let partial = parse_theme_import(
            ThemeImportKind::Preset,
            "?style=lyra&theme=invalid&foo=bar&radius=90px&base=base",
        )
        .unwrap();
        assert_eq!(partial.base.as_deref(), Some("base"));
        assert!(partial.accent_theme.is_none());
        assert!(partial.radius.is_none());
        assert_eq!(partial.incompatible.len(), 2);
        assert_eq!(partial.ignored, ["foo"]);
        for preset in ["", "--style invalid", "?base=radix", "?foo=bar"] {
            assert!(parse_theme_import(ThemeImportKind::Preset, preset).is_err());
        }
    }

    #[test]
    fn import_errors_do_not_repeat_pasted_values() {
        for css in [
            ":root { --primary: private-value }",
            "private-value { --primary: #fff }",
        ] {
            let error = parse_theme_import(ThemeImportKind::Css, css).unwrap_err();
            assert!(!error.to_string().contains("private-value"));
        }
    }

    #[test]
    fn rejects_empty_css_and_keeps_last_literal_for_each_mode() {
        for css in [
            "",
            ":root { --not-a-color: #fff; }",
            ":root { --primary: #fff; } .dark { --primary: invalid }",
        ] {
            assert!(parse_tweakcn_css(css).is_err());
        }
        let css = "@theme inline { --color-primary: #fff; --color-primary: #11223380 } :root { --primary: #000; --primary: #123; }";
        let padded = css.to_owned() + &" ".repeat(256 * 1024 - css.len());
        let parsed = parse_tweakcn_css(&padded).unwrap();
        let result = parse_theme_import(ThemeImportKind::Css, &padded).unwrap();
        assert_eq!(result.light_css["--primary"], "#123");
        assert_eq!(result.dark_css["--primary"], "#11223380");
        assert_eq!(parsed.dark_colors["--primary"].1, "#11223380");
        assert_eq!(parsed.light_colors["--primary"].1, "#112233");
        assert!(parse_tweakcn_css(&(padded + " ")).is_err());
    }
}
