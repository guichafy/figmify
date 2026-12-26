//! All strings reaching CSS are either validated colors or generated here.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContrastSuggestion {
    pub color: String,
    pub ratio: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContrastPair {
    pub mode: String,
    pub foreground: String,
    pub background: String,
    pub ratio: f64,
    pub minimum: f64,
    pub grade: String,
    pub suggestion: Option<ContrastSuggestion>,
}

fn contrast_grade(ratio: f64, minimum: f64) -> &'static str {
    if ratio < minimum {
        "fail"
    } else if minimum == 3. {
        "pass"
    } else if ratio >= 7. {
        "AAA"
    } else {
        "AA"
    }
}

// Surfaces in paint order, from the page to the nearest background.
// The field repeats the page color as its fill. Its focus outline lies on the card.
const PAIRS: [(&str, &[&str], f64); 11] = [
    ("--foreground", &["--background"], 4.5),
    ("--card-foreground", &["--background", "--card"], 4.5),
    ("--popover-foreground", &["--background", "--popover"], 4.5),
    ("--muted-foreground", &["--background", "--muted"], 4.5),
    (
        "--primary-foreground",
        &["--background", "--card", "--primary"],
        4.5,
    ),
    (
        "--secondary-foreground",
        &["--background", "--card", "--secondary"],
        4.5,
    ),
    ("--accent-foreground", &["--background", "--accent"], 4.5),
    (
        "--destructive-foreground",
        &["--background", "--card", "--destructive"],
        4.5,
    ),
    (
        "--sidebar-foreground",
        &["--background", "--card", "--sidebar"],
        4.5,
    ),
    ("--input", &["--background", "--card", "--background"], 3.),
    ("--ring", &["--background", "--card"], 3.),
];

impl ShadcnThemePreview {
    pub(super) fn evaluate_contrast(&mut self, depends_on: impl Fn(&str, &str, &str) -> bool) {
        self.contrast_pairs.clear();
        // Use the same quantized sRGB values as the Canvas. Keep CSS literals for export.
        for (mode, tokens) in [("light", &self.light_tokens), ("dark", &self.dark_tokens)] {
            let color = |key: &str| tokens.get(key).and_then(|value| Color::parse(value));
            'pairs: for (foreground, layers, minimum) in PAIRS {
                let (Some(fg), Some(&background)) = (color(foreground), layers.last()) else {
                    continue;
                };
                let mut surface = WHITE;
                let mut visible = 0;
                for (index, layer) in layers.iter().enumerate() {
                    let Some(paint) = color(layer) else {
                        continue 'pairs;
                    };
                    if paint == paint.opaque() {
                        visible = index;
                    }
                    surface = paint.over(surface);
                }
                let ratio = fg.over(surface).contrast(surface);
                let grade = contrast_grade(ratio, minimum);
                // A fixed-background prediction is valid only when none of the
                // visible layers follows the foreground through an alias or formula.
                let changes_surface = || {
                    layers[visible..]
                        .iter()
                        .any(|layer| depends_on(mode, layer, foreground))
                };
                let suggestion = if grade == "fail" && minimum == 4.5 && !changes_surface() {
                    ["#09090B", "#FFFFFF"].into_iter().find_map(|color| {
                        let ratio = Color::parse(color)?.contrast(surface);
                        (ratio >= minimum).then(|| ContrastSuggestion {
                            color: color.into(),
                            ratio,
                        })
                    })
                } else {
                    None
                };
                self.contrast_pairs.push(ContrastPair {
                    mode: mode.into(),
                    foreground: foreground.into(),
                    background: background.into(),
                    ratio,
                    minimum,
                    grade: grade.into(),
                    suggestion,
                });
            }
        }
        self.contrast_warnings = self
            .contrast_pairs
            .iter()
            .filter(|p| p.grade == "fail")
            .map(|p| {
                let mode = if p.mode == "light" { "Claro" } else { "Escuro" };
                format!(
                    "{mode} · {} sobre {} tem contraste {:.2}∶1 (mínimo WCAG {}∶1)",
                    p.foreground, p.background, p.ratio, p.minimum
                )
                .replace('.', ",")
            })
            .collect();
    }

    pub(super) fn passes_contrast(&self) -> bool {
        self.contrast_pairs.len() == 2 * PAIRS.len() && self.contrast_warnings.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeChange {
    pub doc_id: String,
    pub doc_name: String,
    pub collection_id: String,
    pub mode_id: String,
    pub variable_id: Option<String>,
    pub frame_id: Option<String>,
    pub frame_name: Option<String>,
    pub conversion: Option<String>,
    pub derived: bool,
    pub mode: String,
    pub token: String,
    pub before: Option<String>,
    pub after: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RadiusSource {
    Current,
    Style,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemeMetrics {
    pub radius_control: f64,
    pub radius_card: f64,
    pub radius_badge: f64,
    pub spacing_control_x: f64,
    pub spacing_control_y: f64,
    pub spacing_card: f64,
    pub spacing_gap: f64,
    pub size_control_sm: f64,
    pub size_control_md: f64,
    pub size_control_lg: f64,
    pub font_sans: String,
}

impl ThemeMetrics {
    pub(super) fn resolve(style: &str, value: impl Fn(&str) -> Option<Value>) -> Self {
        let kit =
            shadcn_style_values(style).unwrap_or_else(|| shadcn_style_values("Vega").unwrap());
        let px = |key: &str, default| {
            value(key)
                .and_then(|v| v.as_f64())
                .filter(|px| *px >= 0.)
                .unwrap_or(default)
        };
        Self {
            radius_control: px("radius/control", kit.radius_control),
            radius_card: px("radius/card", kit.radius_card),
            radius_badge: px("radius/badge", kit.radius_badge),
            spacing_control_x: px("spacing/control-x", kit.spacing_control_x),
            spacing_control_y: px("spacing/control-y", kit.spacing_control_y),
            spacing_card: px("spacing/card", kit.spacing_card),
            spacing_gap: px("spacing/gap", kit.spacing_gap),
            size_control_sm: px("size/control-sm", kit.size_control_sm),
            size_control_md: px("size/control-md", kit.size_control_md),
            size_control_lg: px("size/control-lg", kit.size_control_lg),
            font_sans: value("font/sans")
                .and_then(|v| v.as_str().map(String::from))
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| kit.font_sans.into()),
        }
    }

    pub(super) fn apply_density(
        &mut self,
        overrides: Option<&BTreeMap<String, f64>>,
    ) -> AppResult<BTreeMap<&'static str, f64>> {
        let mut updates = BTreeMap::new();
        for (key, &value) in overrides.into_iter().flatten() {
            let (name, current) = match key.as_str() {
                "spacingControlX" => ("spacing/control-x", &mut self.spacing_control_x),
                "spacingControlY" => ("spacing/control-y", &mut self.spacing_control_y),
                "spacingCard" => ("spacing/card", &mut self.spacing_card),
                "spacingGap" => ("spacing/gap", &mut self.spacing_gap),
                "sizeControlSm" => ("size/control-sm", &mut self.size_control_sm),
                "sizeControlMd" => ("size/control-md", &mut self.size_control_md),
                "sizeControlLg" => ("size/control-lg", &mut self.size_control_lg),
                _ => {
                    return Err(AppError::InvalidInput(
                        "Medida de densidade desconhecida.".into(),
                    ))
                }
            };
            if !value.is_finite() || value < 0. {
                return Err(AppError::InvalidInput(
                    "Informe uma medida finita e não negativa.".into(),
                ));
            }
            if *current != value {
                *current = value;
                updates.insert(name, value);
            }
        }
        Ok(updates)
    }

    pub(super) fn validate_heights(&self) -> AppResult<()> {
        if !(0. < self.size_control_sm
            && self.size_control_sm < self.size_control_md
            && self.size_control_md < self.size_control_lg)
        {
            return Err(AppError::InvalidInput(
                "Informe alturas positivas em ordem crescente.".into(),
            ));
        }
        Ok(())
    }

    pub(super) fn measurements(&self) -> [(&'static str, f64); 10] {
        [
            ("radius/control", self.radius_control),
            ("radius/card", self.radius_card),
            ("radius/badge", self.radius_badge),
            ("spacing/control-x", self.spacing_control_x),
            ("spacing/control-y", self.spacing_control_y),
            ("spacing/card", self.spacing_card),
            ("spacing/gap", self.spacing_gap),
            ("size/control-sm", self.size_control_sm),
            ("size/control-md", self.size_control_md),
            ("size/control-lg", self.size_control_lg),
        ]
    }

    pub(super) fn radii(&self) -> [(&'static str, &'static str, f64); 3] {
        [
            ("--radius", "radius/control", self.radius_control),
            ("--radius-card", "radius/card", self.radius_card),
            ("--radius-badge", "radius/badge", self.radius_badge),
        ]
    }

    pub(super) fn set_radius(&mut self, px: f64) {
        self.radius_control = px;
        self.radius_card = if px == 0. { 0. } else { px + 2. };
        self.radius_badge = if px == 0. { 0. } else { (px - 2.).max(2.) };
    }
}

pub(super) fn target(ws: &WorkspaceState) -> Option<usize> {
    ws.documents
        .iter()
        .position(|d| {
            d.role == DocumentRole::DesignSystem
                && d.variable_collections
                    .iter()
                    .any(|c| c.name.eq_ignore_ascii_case("Theme"))
        })
        .or_else(|| {
            ws.documents
                .iter()
                .position(|d| d.role == DocumentRole::DesignSystem)
        })
        .or_else(|| (!ws.documents.is_empty()).then_some(0))
}

pub(super) fn supported_font(font: &str) -> bool {
    matches!(
        font,
        "Inter" | "JetBrains Mono" | "Arial" | "Georgia" | "system-ui"
    )
}

pub(super) fn style_tokens(input: &ShadcnThemeInput) -> AppResult<BTreeMap<String, String>> {
    let mut tokens = BTreeMap::new();
    if let Some(font) = input.font.as_deref() {
        if !supported_font(font) {
            return Err(AppError::InvalidInput("Escolha uma fonte da lista.".into()));
        }
        tokens.insert("--font-sans".into(), font.into());
    }
    if let Some(depth) = input.shadow {
        if depth > 8 {
            return Err(AppError::InvalidInput("Escala de sombras inválida.".into()));
        }
        for (size, multiplier) in [("sm", 1), ("md", 2), ("lg", 4)] {
            let y = depth * multiplier;
            let value = if y == 0 {
                "none".to_owned()
            } else {
                format!("0 {y}px {}px rgb(0 0 0 / 18%)", y * 3)
            };
            tokens.insert(format!("--shadow-{size}"), value);
        }
    }
    Ok(tokens)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contrast_composes_transparent_controls_on_the_card() {
        let preview = preview_theme(&WorkspaceState::empty(), &ShadcnThemeInput {
            css: Some(":root { --background: #FFF; --card: #000; --primary: #0000; --primary-foreground: #FFF; --secondary: #FFF0; --secondary-foreground: #FFF; --ring: #FFF; }".into()),
            ..Default::default()
        }).unwrap();
        for token in ["--primary-foreground", "--secondary-foreground", "--ring"] {
            let pair = preview
                .contrast_pairs
                .iter()
                .find(|p| p.mode == "light" && p.foreground == token)
                .unwrap();
            assert!((pair.ratio - 21.).abs() < 1e-8, "{pair:?}");
            assert!(pair.suggestion.is_none());
        }
    }

    #[test]
    fn contrast_fix_only_changes_failing_mode() {
        let ws = WorkspaceState::empty();
        let mut input = ShadcnThemeInput {
            base_color: Some("gray".into()),
            accent_theme: Some("green".into()),
            ..Default::default()
        };
        let preview = |input: &ShadcnThemeInput| preview_theme(&ws, input).unwrap();
        let primary = |theme: &ShadcnThemePreview| {
            theme
                .contrast_pairs
                .iter()
                .filter(|p| p.background == "--primary")
                .map(|p| format!("{:.2}", p.ratio))
                .collect::<Vec<_>>()
        };
        let before = preview(&input);
        assert_eq!(primary(&before), ["3.30", "8.73"]);
        let pair = before
            .contrast_pairs
            .iter()
            .find(|p| p.background == "--primary" && p.mode == "light")
            .unwrap();
        let fix = pair.suggestion.as_ref().unwrap();
        assert_eq!(fix.color, "#09090B");
        assert_eq!(format!("{:.2}", fix.ratio), "6.04");
        input.css = Some(format!(":root {{ {}: {}; }}", pair.foreground, fix.color));
        let after = preview(&input);
        assert_eq!(primary(&after), ["6.04", "8.73"]);
        assert_eq!(after.dark_tokens, before.dark_tokens);
        let mut expected = before.light_tokens;
        expected.insert(pair.foreground.clone(), fix.color.clone());
        assert_eq!(after.light_tokens, expected);
        assert!(after.contrast_warnings.is_empty());
    }

    #[test]
    fn contrast_grades_canvas_colors_before_rounding_and_keeps_css() {
        assert_eq!(contrast_grade(4.499, 4.5), "fail");
        assert_eq!(contrast_grade(4.5, 4.5), "AA");
        assert_eq!(contrast_grade(7., 4.5), "AAA");
        assert_eq!(contrast_grade(3., 3.), "pass");
        let preview = preview_theme(&WorkspaceState::empty(), &ShadcnThemeInput {
            css: Some(":root { --background: #0000; --foreground: rgb(0 0 0 / 50%); --card: #0000; --card-foreground: #fff; --primary: #777; --primary-foreground: #fff; --input: #fff; --ring: #fff; } .dark { --foreground: #09090b; }".into()),
            ..Default::default()
        }).unwrap();
        assert!(preview
            .css_declarations
            .contains("--foreground: rgb(0 0 0 / 50%);"));
        let pairs = &preview.contrast_pairs;
        let find = |name| {
            pairs
                .iter()
                .find(|p| p.mode == "light" && p.foreground == name)
                .unwrap()
        };
        assert!(
            (find("--foreground").ratio - Color::parse("#7F7F7F").unwrap().contrast(WHITE)).abs()
                < 1e-8
        );
        assert_eq!(find("--card-foreground").ratio, 1.);
        assert!(find("--primary-foreground").suggestion.is_none());
        assert!(find("--ring").suggestion.is_none());
        assert_eq!(find("--input").minimum, 3.);
        assert_eq!(
            pairs.iter().filter(|p| p.grade == "fail").count(),
            preview.contrast_warnings.len()
        );
        assert!(preview.contrast_warnings.len() > 4);
        assert_eq!(
            pairs
                .iter()
                .find(|p| p.mode == "dark" && p.foreground == "--foreground")
                .unwrap()
                .suggestion
                .as_ref()
                .unwrap()
                .color,
            "#FFFFFF"
        );
    }

    #[test]
    fn all_accent_contrast_reports_cover_both_modes() {
        for accent in [
            "default", "blue", "violet", "green", "emerald", "orange", "amber", "red", "rose",
            "yellow",
        ] {
            let preview = preview_theme(
                &WorkspaceState::empty(),
                &ShadcnThemeInput {
                    accent_theme: Some(accent.into()),
                    ..Default::default()
                },
            )
            .unwrap();
            for mode in ["light", "dark"] {
                let pairs = preview
                    .contrast_pairs
                    .iter()
                    .filter(|p| p.mode == mode)
                    .collect::<Vec<_>>();
                assert_eq!(pairs.len(), 11);
                assert_eq!(pairs.iter().filter(|p| p.minimum == 3.).count(), 2);
                for pair in pairs {
                    assert_eq!(pair.grade == "fail", pair.ratio < pair.minimum);
                    if let Some(fix) = &pair.suggestion {
                        assert_eq!(pair.grade, "fail");
                        assert!(fix.ratio >= pair.minimum);
                    }
                }
            }
        }
    }

    #[test]
    fn style_metrics_follow_native_kit() {
        let samples: Value =
            serde_json::from_str(include_str!("../../../../tests/studio/shadcn-metrics.json"))
                .unwrap();
        for name in SHADCN_STYLES {
            let spec = shadcn_style_values(name).unwrap();
            let preview = preview_theme(
                &WorkspaceState::empty(),
                &ShadcnThemeInput {
                    style: Some(name.to_string()),
                    base_color: Some("gray".into()),
                    accent_theme: Some("green".into()),
                    ..Default::default()
                },
            )
            .unwrap();
            let response = serde_json::to_value(&preview).unwrap();
            for key in ["lightTokens", "darkTokens"] {
                for (token, color) in samples[key].as_object().unwrap() {
                    assert_eq!(response[key][token], *color);
                }
            }
            let metrics = &response["metrics"];
            for (key, value) in [
                ("radiusControl", spec.radius_control),
                ("radiusCard", spec.radius_card),
                ("radiusBadge", spec.radius_badge),
                ("spacingControlX", spec.spacing_control_x),
                ("spacingControlY", spec.spacing_control_y),
                ("spacingCard", spec.spacing_card),
                ("spacingGap", spec.spacing_gap),
                ("sizeControlSm", spec.size_control_sm),
                ("sizeControlMd", spec.size_control_md),
                ("sizeControlLg", spec.size_control_lg),
            ] {
                assert_eq!(metrics[key].as_f64(), Some(value), "{name} {key}");
                assert_eq!(
                    samples["styles"][name.to_lowercase()][key].as_f64(),
                    Some(value)
                );
            }
            assert_eq!(metrics["fontSans"], spec.font_sans);
            assert_eq!(
                samples["styles"][name.to_lowercase()]["fontSans"],
                spec.font_sans
            );
        }
    }

    #[test]
    fn selected_style_preserves_independent_values_and_reviews_manual_radii() {
        let mut ws = WorkspaceState::empty();
        let bytes = crate::figma::shadcn_kit::generate_shadcn_design_system_fig().unwrap();
        let (mut library, _) = crate::figma::parser::parse_fig_bytes_with_archive(
            &bytes,
            None,
            "Biblioteca.ds.fig".into(),
            DocumentRole::DesignSystem,
        )
        .unwrap();
        let mode = shadcn_style_values("Maia").unwrap().mode_id;
        for var in &mut library.variables {
            match var.name.as_str() {
                "radius/card" => {
                    var.mode_values.insert(mode.into(), json!(22.));
                }
                "spacing/gap" => {
                    var.mode_values.insert(mode.into(), json!(18.));
                }
                "font/sans" => {
                    var.mode_values.insert(mode.into(), json!("Local Font"));
                }
                "size/control-md" => {
                    var.mode_values.remove(mode);
                }
                _ => {}
            }
        }
        ws.documents = vec![
            library,
            crate::editor::create_blank_document("Telas.fig".into(), DocumentRole::Screen, None),
        ];
        let read = |ws: &WorkspaceState| {
            theme_context(ws, Some(&ws.documents[1].id), Some("1:10")).unwrap()
        };
        let mut input = ShadcnThemeInput {
            doc_id: Some(ws.documents[1].id.clone()),
            frame_id: Some("1:10".into()),
            source_revision: Some(read(&ws).source_revision),
            edits: vec!["style".into()],
            style: Some("maia".into()),
            ..Default::default()
        };
        let preview = preview_theme(&ws, &input).unwrap();
        assert_eq!(preview.metrics.spacing_gap, 18.);
        assert_eq!(preview.metrics.size_control_md, 40.);
        assert_eq!(preview.metrics.radius_card, 22.);
        assert_eq!(preview.metrics.font_sans, "Local Font");
        assert!(!preview.style_tokens.contains_key("--font-sans"));
        assert_eq!(preview.changes.len(), 1);

        input.edits.push("radius".into());
        for (source, value, expected) in [
            (RadiusSource::Custom, Some("16px"), [16., 18., 14.]),
            (RadiusSource::Custom, Some("0rem"), [0., 0., 0.]),
            (RadiusSource::Style, None, [14., 20., 999.]),
        ] {
            input.source_revision = Some(read(&ws).source_revision);
            input.radius_source = Some(source);
            input.radius = value.map(String::from);
            let preview = preview_theme(&ws, &input).unwrap();
            assert_eq!(preview.metrics.radii().map(|(_, _, px)| px), expected);
            apply_theme_to_workspace(&mut ws, &input, false).unwrap();
            for (key, name, px) in preview.metrics.radii() {
                let token = ws.documents[0]
                    .variables
                    .iter()
                    .find(|v| v.name == name)
                    .unwrap();
                assert_eq!(token.mode_values[mode].as_f64(), Some(px));
                assert!(preview
                    .changes
                    .iter()
                    .any(|c| c.token == key && c.after == format!("{px}px")));
            }
            assert_eq!(read(&ws).font.as_deref(), Some("Local Font"));
        }
    }

    #[test]
    fn theme_literals_are_mapped_in_both_modes_and_styles_are_bounded() {
        let mut ws = WorkspaceState::empty();
        ws.documents.push(crate::editor::create_blank_document(
            "Theme.fig".into(),
            DocumentRole::DesignSystem,
            None,
        ));
        let input=ShadcnThemeInput{
            css:Some("@theme { --color-primary: hsl(0 100% 50%); --color-card: rgb(0 0 255); } :root { --foreground: #123; } .dark { --primary: oklch(1 0 0); } @theme inline { --color-primary: var(--primary); }".into()),
            font:Some("Georgia".into()),shadow:Some(3),..Default::default()
        };
        let resolved = prepare_theme(&ws, &input).unwrap().resolved;
        let preview = &resolved.preview;
        assert_eq!(preview.light_tokens["--primary"], "#FF0000");
        assert_eq!(preview.dark_tokens["--primary"], "#FFFFFF");
        assert_eq!(preview.dark_tokens["--card"], "#0000FF");
        assert_eq!(preview.light_tokens["--foreground"], "#112233");
        assert!(preview
            .changes
            .iter()
            .any(|c| c.token == "--font-sans" && c.before.is_none()));
        let css = format_exact_theme_css(&resolved, "#000000");
        assert!(css.contains("--shadow-md: 0 6px 18px"));
        assert!(css.contains("--primary: hsl(0 100% 50%);"));
        apply_theme_to_workspace(&mut ws, &input, false).unwrap();
        assert!(ws.documents[0]
            .variables
            .iter()
            .any(|v| v.name == "font/sans" && v.value == "Georgia"));
        assert!(preview_theme(&ws, &input).unwrap().changes.is_empty());
        assert!(preview_theme(
            &ws,
            &ShadcnThemeInput {
                font: Some("x;}".into()),
                ..Default::default()
            }
        )
        .is_err());
    }
}
