//! All strings reaching CSS are either validated colors or generated here.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeChange {
    pub mode: String,
    pub token: String,
    pub before: Option<String>,
    pub after: String,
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

pub(super) fn style_tokens(input: &ShadcnThemeInput) -> AppResult<BTreeMap<String, String>> {
    let mut tokens = BTreeMap::new();
    if let Some(font) = input.font.as_deref() {
        if !matches!(
            font,
            "Inter" | "JetBrains Mono" | "Arial" | "Georgia" | "system-ui"
        ) {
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

pub(super) fn changes(ws: &WorkspaceState, preview: &ShadcnThemePreview) -> Vec<ThemeChange> {
    let doc = target(ws).map(|idx| &ws.documents[idx]);
    let mut changes = Vec::new();
    let mut compare = |collection: &str, mode: &str, key: &str, var_name: &str, after: &str| {
        let before = doc.and_then(|d| {
            let col = d
                .variable_collections
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(collection))?;
            let mid = &col
                .modes
                .iter()
                .find(|m| m.name.eq_ignore_ascii_case(mode))?
                .mode_id;
            let var = d.variables.iter().find(|v| {
                v.collection_id == col.id
                    && (v.name.eq_ignore_ascii_case(var_name)
                        || v.name.eq_ignore_ascii_case(key.trim_start_matches("--")))
            })?;
            let raw = var.mode_values.get(mid)?;
            Some(if let Some(f) = var.color_formulas.get(mid) {
                let kind = match f {
                    crate::editor::color_formulas::ColorFormula::Alpha { .. } => "Alpha",
                    crate::editor::color_formulas::ColorFormula::Mix { .. } => "Mix",
                    crate::editor::color_formulas::ColorFormula::Alias { .. } => "Alias",
                };
                format!("{kind} ({})", raw.as_str().unwrap_or_default())
            } else if let Some(px) = raw.as_f64() {
                format!("{px}px")
            } else {
                raw.as_str()?.to_owned()
            })
        });
        if before.as_deref() != Some(after) {
            changes.push(ThemeChange {
                mode: mode.into(),
                token: key.into(),
                before,
                after: after.into(),
            });
        }
    };
    for (mode, values) in [
        ("Light", &preview.light_tokens),
        ("Dark", &preview.dark_tokens),
    ] {
        for (key, value) in values {
            compare("Theme", mode, key, &format!("color/{}", &key[2..]), value);
        }
    }
    for (key, value) in &preview.style_tokens {
        compare(
            "Style",
            &preview.style,
            key,
            &key[2..].replace('-', "/"),
            value,
        );
    }
    if let Some((_, px)) = preview.radius.as_deref().and_then(parse_radius_px) {
        compare(
            "Style",
            &preview.style,
            "--radius",
            "radius/control",
            &format!("{px}px"),
        );
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let resolved = resolve_theme(&ws, &input).unwrap();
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
