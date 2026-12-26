//! Read-only snapshot of the effective Canvas theme at dialog opening.
use super::*;
use crate::design_systems::registry::DetectedShadcnConfig;
use crate::editor::modes::{builtin_theme_modes, VariableEnv};
use crate::figma::parser::{FigNode, ParsedFigDocument};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeContext {
    pub doc_id: Option<String>,
    pub frame_id: Option<String>,
    pub target_doc_id: Option<String>,
    pub target_name: Option<String>,
    pub theme_collection_id: Option<String>,
    pub style_collection_id: Option<String>,
    pub theme_mode_id: Option<String>,
    pub style_mode_id: Option<String>,
    pub mixed_modes: bool,
    pub color_mode: String,
    pub style: String,
    pub radius: String,
    pub font: Option<String>,
    pub shadow: Option<u8>,
    pub light_tokens: BTreeMap<String, String>,
    pub dark_tokens: BTreeMap<String, String>,
    pub detected_shadcn: Option<DetectedShadcnConfig>,
    pub base: String,
    pub can_sync: bool,
    pub source_revision: String,
    #[serde(skip)]
    pub(super) modes: HashMap<String, String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeDialogContext {
    #[serde(flatten)]
    context: ThemeContext,
    metrics: ThemeMetrics,
    style_tokens: BTreeMap<String, String>,
    gallery: Vec<ThemeSuggestion>,
    official_presets: Vec<OfficialSample>,
    style_metrics: BTreeMap<String, ThemeMetrics>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct OfficialSample {
    #[serde(flatten)]
    preset: &'static presets::OfficialPreset,
    values: ThemeImportResult,
    metrics: ThemeMetrics,
    style_tokens: BTreeMap<String, String>,
    light_tokens: BTreeMap<String, String>,
    dark_tokens: BTreeMap<String, String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct ThemeSuggestion {
    style: String,
    base_color: String,
    accent_theme: String,
    metrics: ThemeMetrics,
    style_tokens: BTreeMap<String, String>,
    light_tokens: BTreeMap<String, String>,
    dark_tokens: BTreeMap<String, String>,
    light_overrides: BTreeMap<String, String>,
    dark_overrides: BTreeMap<String, String>,
}

// Only the opening IPC needs the gallery. Resolve all samples from one snapshot,
// without planning transactions or reading the document again for each card.
pub fn theme_dialog_context(
    ws: &WorkspaceState,
    doc_id: Option<&str>,
    frame_id: Option<&str>,
) -> AppResult<ThemeDialogContext> {
    let context = theme_context(ws, doc_id, frame_id)?;
    let resolve = |mut input: ShadcnThemeInput| {
        input.source_revision = Some(context.source_revision.clone());
        resolve_with_context(ws, &input, Some(context.clone()))
    };
    let initial = resolve(ShadcnThemeInput::default())?.preview;
    let doc = ws
        .documents
        .iter()
        .find(|d| Some(&d.id) == context.target_doc_id.as_ref());
    let calculated = doc.filter(|d| {
        d.variables.iter().any(|v| {
            Some(&v.collection_id) == context.theme_collection_id.as_ref()
                && !v.color_formulas.is_empty()
        })
    });
    let sample = |mut resolved: ResolvedTheme| {
        if let Some(doc) = calculated {
            plan::resolve_gallery_colors(doc, &mut resolved).ok()?;
        }
        let mut preview = resolved.preview;
        preview.evaluate_contrast(|_, _, _| false);
        preview.passes_contrast().then_some(preview)
    };
    let mut official_presets = Vec::new();
    for preset in presets::official() {
        let values = presets::decode_preset(&preset.code)?;
        let resolved = resolve(ShadcnThemeInput {
            style: values.style.clone(),
            base_color: values.base_color.clone(),
            accent_theme: values.accent_theme.clone(),
            font: values.font.clone(),
            radius_source: values.radius_source,
            radius: values.radius.clone(),
            icon_library: values.icon_library.clone(),
            edits: [
                "style",
                "baseColor",
                "accentTheme",
                "font",
                "radius",
                "iconLibrary",
            ]
            .map(String::from)
            .into(),
            ..Default::default()
        })?;
        if let Some(preview) = sample(resolved) {
            official_presets.push(OfficialSample {
                preset,
                values,
                metrics: preview.metrics,
                style_tokens: preview.style_tokens,
                light_tokens: preview.light_tokens,
                dark_tokens: preview.dark_tokens,
            });
        }
    }
    let mut gallery = Vec::new();
    for (style, accent, correct_light, correct_dark) in [
        ("Vega", "green", true, false),
        ("Nova", "blue", false, false),
        ("Maia", "violet", false, true),
        ("Lyra", "default", false, false),
    ] {
        let text = |correct: bool| {
            let mut values = BTreeMap::new();
            if correct {
                for key in ["--primary-foreground", "--sidebar-primary-foreground"] {
                    values.insert(key.to_string(), "#09090B".to_string());
                }
            }
            values
        };
        let light_overrides = text(correct_light);
        let dark_overrides = text(correct_dark);
        let mut resolved = resolve(ShadcnThemeInput {
            style: Some(style.into()),
            base_color: Some("gray".into()),
            accent_theme: Some(accent.into()),
            radius_source: Some(RadiusSource::Style),
            edits: ["style", "baseColor", "accentTheme", "font", "radius"]
                .map(String::from)
                .into(),
            ..Default::default()
        })?;
        resolved
            .preview
            .light_tokens
            .extend(light_overrides.clone());
        resolved.preview.dark_tokens.extend(dark_overrides.clone());
        let Some(sample) = sample(resolved) else {
            continue;
        };
        gallery.push(ThemeSuggestion {
            style: sample.style,
            base_color: "gray".into(),
            accent_theme: accent.into(),
            metrics: sample.metrics,
            style_tokens: sample.style_tokens,
            light_tokens: sample.light_tokens,
            dark_tokens: sample.dark_tokens,
            light_overrides,
            dark_overrides,
        });
    }
    // Invalid overrides cannot produce a preview, but the controls still need
    // the target mode’s own bounds, including custom values in the library.
    let styles = doc.and_then(|doc| {
        doc.variable_collections
            .iter()
            .find(|c| Some(&c.id) == context.style_collection_id.as_ref())
    });
    let style_metrics = SHADCN_STYLES
        .into_iter()
        .map(|name| {
            let values = style_values(doc, styles, context.modes.clone(), name);
            (name.to_ascii_lowercase(), values.metrics)
        })
        .collect();
    Ok(ThemeDialogContext {
        style_metrics,
        context,
        metrics: initial.metrics,
        style_tokens: initial.style_tokens,
        gallery,
        official_presets,
    })
}

fn path_to<'a>(node: &'a FigNode, id: &str, path: &mut Vec<&'a FigNode>) -> bool {
    path.push(node);
    if node.id == id || node.children.iter().any(|child| path_to(child, id, path)) {
        return true;
    }
    path.pop();
    false
}

pub(super) fn frame_path<'a>(doc: &'a ParsedFigDocument, id: &str) -> Option<Vec<&'a FigNode>> {
    let mut nodes = Vec::new();
    doc.pages
        .iter()
        .any(|p| path_to(p, id, &mut nodes))
        .then_some(nodes)
}

pub(super) fn collection_modes(
    doc: &ParsedFigDocument,
    path: &[&FigNode],
) -> HashMap<String, String> {
    doc.variable_collections
        .iter()
        .filter_map(|col| active_mode(col, path).map(|m| (col.id.clone(), m.mode_id.clone())))
        .collect()
}

pub(super) fn active_mode<'a>(
    col: &'a VariableCollection,
    path: &[&FigNode],
) -> Option<&'a VariableMode> {
    let lookup = |id: &str| {
        col.modes
            .iter()
            .find(|m| m.mode_id == id || m.name.eq_ignore_ascii_case(id))
    };
    path.iter()
        .rev()
        .find_map(|node| {
            node.active_modes
                .get(&col.id)
                .or_else(|| node.active_modes.get(&col.name))
                .and_then(|id| lookup(id))
        })
        .or_else(|| {
            path.iter()
                .rev()
                .find_map(|node| node.active_mode_id.as_deref().and_then(lookup))
        })
        .or_else(|| lookup(&col.default_mode_id))
        .or_else(|| col.modes.first())
}

fn collection<'a>(
    doc: &'a ParsedFigDocument,
    name: &str,
    path: &[&FigNode],
) -> Option<&'a VariableCollection> {
    doc.variable_collections
        .iter()
        .filter(|c| c.name.eq_ignore_ascii_case(name))
        .min_by_key(|c| {
            !path
                .iter()
                .any(|node| node.active_modes.contains_key(&c.id))
        })
}

pub(super) struct StyleValues {
    pub metrics: ThemeMetrics,
    pub shadow: Option<u8>,
}

pub(super) fn style_values(
    doc: Option<&ParsedFigDocument>,
    styles: Option<&VariableCollection>,
    mut modes: HashMap<String, String>,
    style: &str,
) -> StyleValues {
    let env = doc.map(|d| VariableEnv::from_documents(std::slice::from_ref(d)));
    let mode = styles.and_then(|c| c.modes.iter().find(|m| m.name.eq_ignore_ascii_case(style)));
    if let (Some(c), Some(m)) = (styles, mode) {
        modes.insert(c.id.clone(), m.mode_id.clone());
    }
    let metric = |name: &str| {
        let (collection, mode) = (styles?, mode?);
        let var = plan::variable(doc?, collection, name)?;
        // A partial Style collection must not inherit another style's default.
        if !var
            .mode_values
            .keys()
            .any(|k| k == &mode.mode_id || k.eq_ignore_ascii_case(&mode.name))
        {
            return None;
        }
        env.as_ref()?.resolve_value(&var.id, &modes, None)
    };
    let shadow = metric("shadow/sm")
        .as_ref()
        .and_then(Value::as_str)
        .and_then(|value| {
            (0..=8).find(|depth| {
                let input = ShadcnThemeInput {
                    shadow: Some(*depth),
                    ..Default::default()
                };
                studio::style_tokens(&input).is_ok_and(|t| t["--shadow-sm"] == value)
            })
        });
    StyleValues {
        metrics: ThemeMetrics::resolve(style, metric),
        shadow,
    }
}

pub fn theme_context(
    ws: &WorkspaceState,
    doc_id: Option<&str>,
    frame_id: Option<&str>,
) -> AppResult<ThemeContext> {
    let missing = || AppError::InvalidInput("O quadro mudou. Reabra o tema no Canvas.".into());
    let selected = doc_id
        .map(|id| {
            ws.documents
                .iter()
                .find(|doc| doc.id == id)
                .ok_or_else(missing)
        })
        .transpose()?;
    let mut path = Vec::new();
    if let Some(id) = frame_id {
        let mut matches = ws
            .documents
            .iter()
            .filter(|d| doc_id.is_none_or(|id| d.id == id))
            .filter_map(|doc| frame_path(doc, id));
        path = matches.next().ok_or_else(missing)?;
        if matches.next().is_some() {
            return Err(missing());
        }
    }
    let target = ws
        .documents
        .iter()
        .filter(|d| {
            collection(d, "Theme", &path).is_some() || collection(d, "Style", &path).is_some()
        })
        .min_by_key(|d| {
            let linked = d
                .variable_collections
                .iter()
                .filter(|c| {
                    c.name.eq_ignore_ascii_case("Theme") || c.name.eq_ignore_ascii_case("Style")
                })
                .any(|c| path.iter().any(|n| n.active_modes.contains_key(&c.id)));
            (
                !linked,
                collection(d, "Theme", &path).is_none(),
                d.role != DocumentRole::DesignSystem,
                Some(d.id.as_str()) != doc_id,
            )
        })
        .or(selected)
        .or_else(|| studio::target(ws).map(|idx| &ws.documents[idx]));
    let theme = target.and_then(|doc| collection(doc, "Theme", &path));
    let styles = target.and_then(|doc| collection(doc, "Style", &path));
    // Built-in appearance modes also work on documents without native collections.
    let builtin = VariableCollection {
        id: "Theme".into(),
        name: "Theme".into(),
        default_mode_id: "dark".into(),
        modes: builtin_theme_modes(),
    };
    let appearance = theme.unwrap_or(&builtin);
    let color_mode = active_mode(appearance, &path);
    let style_mode = styles.and_then(|c| active_mode(c, &path));
    let detected = ws.detected_shadcn.as_ref();
    let style = style_mode.map(|m| m.name.clone()).unwrap_or_else(|| {
        canonical_style(detected.and_then(|d| d.style.as_deref())).unwrap_or_else(|_| "Vega".into())
    });
    let ds = ws.active_ds();
    let profile = |key: &str| ds.reference_tokens.iter().find(|t| t.css_var == key);
    // Limit ID lookup to this document, but keep the independent modes on every alias hop.
    let env = target.map(|doc| VariableEnv::from_documents(std::slice::from_ref(doc)));
    let modes = target
        .map(|doc| collection_modes(doc, &path))
        .unwrap_or_default();
    let variable = |col: &VariableCollection, name: &str, active: &HashMap<String, String>| {
        let var = plan::variable(target?, col, name)?;
        env.as_ref()?.resolve_value(&var.id, active, None)
    };
    let colors = |mode: &str| {
        let mut active = modes.clone();
        if let Some(col) = theme {
            active.insert(col.id.clone(), mode.into());
        }
        SHADCN_SEMANTIC_DEFAULTS
            .iter()
            .map(|&(key, light, dark)| {
                let name = format!("color/{}", &key[2..]);
                let value = theme
                    .and_then(|c| variable(c, &name, &active))
                    .and_then(|v| Color::parse(v.as_str()?))
                    .or_else(|| {
                        profile(key)
                            .and_then(|t| Color::parse(t.mode_values.get(mode).unwrap_or(&t.value)))
                    })
                    .map(Color::to_hex)
                    .unwrap_or_else(|| if mode == "Light" { light } else { dark }.to_uppercase());
                (key.into(), value)
            })
            .collect()
    };
    let initial = style_values(target, styles, modes.clone(), &style);
    let mut frames = Vec::new();
    for doc in ws
        .documents
        .iter()
        .filter(|doc| doc.role == DocumentRole::Screen)
    {
        for page in doc.pages.iter() {
            for frame in page.children.iter().filter(|f| f.node_type == "FRAME") {
                let mode = |c: &VariableCollection| {
                    active_mode(c, &[page, frame]).map(|m| m.mode_id.clone())
                };
                frames.push((
                    &doc.id,
                    &frame.id,
                    mode(appearance),
                    styles.and_then(mode),
                    &doc.name,
                    &frame.name,
                ));
            }
        }
    }
    let mixed_modes = frames
        .windows(2)
        .any(|pair| pair[0].2 != pair[1].2 || pair[0].3 != pair[1].3);
    let mut context = ThemeContext {
        doc_id: doc_id
            .map(String::from)
            .or_else(|| path.first().map(|n| n.doc_id.clone())),
        frame_id: frame_id.map(String::from),
        target_doc_id: target.map(|doc| doc.id.clone()),
        target_name: target.map(|doc| doc.name.clone()),
        theme_collection_id: theme.map(|c| c.id.clone()),
        style_collection_id: styles.map(|c| c.id.clone()),
        theme_mode_id: color_mode.map(|m| m.mode_id.clone()),
        style_mode_id: style_mode.map(|m| m.mode_id.clone()),
        mixed_modes,
        color_mode: color_mode
            .map(|m| m.name.to_lowercase())
            .unwrap_or_else(|| "dark".into()),
        style,
        radius: format!("{}rem", initial.metrics.radius_control / 16.),
        font: Some(initial.metrics.font_sans),
        shadow: initial.shadow,
        modes: modes.clone(),
        light_tokens: colors("Light"),
        dark_tokens: colors("Dark"),
        detected_shadcn: detected.cloned(),
        base: local_component_base_from_workspace(ws),
        can_sync: ws.target_repo_path.is_some(),
        source_revision: String::new(),
    };
    // The window's update counter also changes on reads. Hash only source data instead.
    let values = serde_json::to_value((
        &context,
        modes,
        frames,
        theme,
        styles,
        ds,
        &ws.target_repo_path,
        target.map(|d| &d.variables),
    ))?;
    context.source_revision = Sha256::digest(serde_json::to_vec(&values)?)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(context)
}

fn local_component_base_from_workspace(ws: &WorkspaceState) -> String {
    let detected = ws.detected_shadcn.as_ref();
    ws.target_repo_path
        .as_deref()
        .and_then(local_component_base)
        .map(String::from)
        .or_else(|| {
            canonical_base(detected.and_then(|d| d.base.as_deref()))
                .ok()
                .flatten()
        })
        .unwrap_or_else(|| {
            if ws.active_ds().primitives == "base-ui" {
                "base"
            } else {
                "radix"
            }
            .into()
        })
}

// Displayed fallback values are not instructions to replace the underlying theme.
pub(super) fn edited_input(
    input: &ShadcnThemeInput,
    context: &ThemeContext,
) -> AppResult<ShadcnThemeInput> {
    if input.source_revision.as_ref() != Some(&context.source_revision) {
        return Err(AppError::InvalidInput(
            "O tema mudou. Atualize a revisão antes de aplicar.".into(),
        ));
    }
    let mut edited = input.clone();
    macro_rules! field {
        ($field:ident, $name:literal) => {
            if !input.edits.iter().any(|edit| edit == $name) {
                edited.$field = None;
            }
        };
    }
    field!(saved, "saved");
    field!(style, "style");
    field!(metric_overrides, "metricOverrides");
    field!(base_color, "baseColor");
    field!(accent_theme, "accentTheme");
    field!(icon_library, "iconLibrary");
    field!(radius, "radius");
    field!(radius_source, "radius");
    field!(css, "css");
    field!(font, "font");
    field!(shadow, "shadow");
    field!(preset_text, "presetText");
    field!(active_color_mode, "activeColorMode");
    edited.base = Some(context.base.clone());
    Ok(edited)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::create_blank_document;
    use crate::figma::parser::RawFigmaVariable;

    #[test]
    fn gallery_samples_match_the_kit_and_pass_all_contrast_pairs() {
        let ws = WorkspaceState::empty();
        let dialog = theme_dialog_context(&ws, None, None).unwrap();
        let json = serde_json::to_value(&dialog).unwrap();
        assert_eq!(json["sourceRevision"], dialog.context.source_revision);
        assert_eq!(
            json["gallery"][1]["metrics"]["sizeControlMd"].as_f64(),
            Some(32.)
        );
        assert_eq!(
            json["styleMetrics"]["nova"]["sizeControlSm"].as_f64(),
            Some(28.)
        );
        assert_eq!(
            json["styleMetrics"]["nova"]["sizeControlLg"].as_f64(),
            Some(36.)
        );
        assert_eq!(dialog.official_presets.len(), 1);
        let default = &json["officialPresets"][0];
        assert_eq!(default["code"], "b0");
        assert_eq!(default["source"], "shadcn/preset.DEFAULT_PRESET_CONFIG");
        assert_eq!(
            default["values"]["sourceVersion"],
            crate::design_systems::shadcn_cli::PACKAGE
        );
        assert_eq!(default["values"]["style"], "nova");
        assert_eq!(default["metrics"]["fontSans"], "Inter");
        assert_eq!(default["lightTokens"]["--primary"], "#171717");
        assert_eq!(dialog.gallery.len(), 4);
        for (item, height) in dialog.gallery.iter().zip([36., 32., 40., 34.]) {
            assert_eq!(item.metrics.size_control_md, height);
            let mut preview = preview_theme(&ws, &ShadcnThemeInput::default()).unwrap();
            preview.light_tokens = item.light_tokens.clone();
            preview.dark_tokens = item.dark_tokens.clone();
            preview.evaluate_contrast(|_, _, _| false);
            assert!(preview.passes_contrast(), "{:?}", preview.contrast_warnings);
        }
    }

    fn with_light_alias(dest: &str, source: &str) -> WorkspaceState {
        use crate::editor::color_formulas::ColorFormula;
        let mut ws = WorkspaceState::empty();
        let mut doc =
            create_blank_document("Biblioteca.ds.fig".into(), DocumentRole::DesignSystem, None);
        (doc.variable_collections, doc.variables) =
            crate::figma::shadcn_kit::variables::build_collections_and_variables(&doc.id);
        let original = doc.variables.iter().find(|v| v.name == source).unwrap();
        let value = original.mode_values[SHADCN_THEME_LIGHT_MODE_ID].clone();
        let formula = ColorFormula::Alias {
            base: original.id.clone(),
        };
        let var = doc.variables.iter_mut().find(|v| v.name == dest).unwrap();
        var.color_formulas
            .insert(SHADCN_THEME_LIGHT_MODE_ID.into(), formula);
        var.mode_values
            .insert(SHADCN_THEME_LIGHT_MODE_ID.into(), value);
        ws.documents.push(doc);
        ws
    }

    #[test]
    fn contrast_omits_a_fix_when_the_surface_follows_the_text() {
        let ws = with_light_alias("color/primary", "color/primary-foreground");
        let context = theme_context(&ws, None, None).unwrap();
        let mut input = ShadcnThemeInput {
            source_revision: Some(context.source_revision),
            ..Default::default()
        };
        let primary = |input: &ShadcnThemeInput| {
            preview_theme(&ws, input)
                .unwrap()
                .contrast_pairs
                .into_iter()
                .find(|p| p.mode == "light" && p.background == "--primary")
                .unwrap()
        };
        let pair = primary(&input);
        assert_eq!(pair.ratio, 1.);
        assert!(pair.suggestion.is_none(), "{pair:?}");
        input.edits.push("css".into());
        input.css = Some(":root { --primary: #16a34a; }".into());
        assert_eq!(primary(&input).suggestion.unwrap().color, "#09090B");
    }

    #[test]
    fn gallery_matches_preview_for_a_destructive_alias_of_the_accent() {
        let ws = with_light_alias("color/destructive", "color/primary");
        let before = ws.documents[0].variables.clone();
        let dialog = theme_dialog_context(&ws, None, None).unwrap();
        assert!(!dialog.gallery.iter().any(|item| item.style == "Vega"));
        assert!(dialog.gallery.iter().any(|item| item.style == "Nova"));
        for item in dialog.gallery {
            let input = ShadcnThemeInput {
                source_revision: Some(dialog.context.source_revision.clone()),
                style: Some(item.style.clone()),
                base_color: Some(item.base_color),
                accent_theme: Some(item.accent_theme),
                edits: ["style", "baseColor", "accentTheme", "css"].map(String::from).into(),
                css: (item.style == "Maia").then(|| ".dark { --primary-foreground: #09090B; --sidebar-primary-foreground: #09090B; }".into()),
                ..Default::default()
            };
            let preview = preview_theme(&ws, &input).unwrap();
            assert!(preview.passes_contrast());
            assert_eq!(item.light_tokens, preview.light_tokens);
            assert_eq!(item.dark_tokens, preview.dark_tokens);
        }
        assert_eq!(before, ws.documents[0].variables);
    }

    #[test]
    fn gallery_filters_failing_inherited_pairs_without_changing_the_library() {
        let mut ws = WorkspaceState::empty();
        let mut doc =
            create_blank_document("Biblioteca.ds.fig".into(), DocumentRole::DesignSystem, None);
        (doc.variable_collections, doc.variables) =
            crate::figma::shadcn_kit::variables::build_collections_and_variables(&doc.id);
        ws.documents.push(doc);
        assert_eq!(
            theme_dialog_context(&ws, None, None).unwrap().gallery.len(),
            4
        );
        let error = ws.documents[0]
            .variables
            .iter_mut()
            .find(|v| v.name == "color/destructive")
            .unwrap();
        error
            .mode_values
            .insert(SHADCN_THEME_LIGHT_MODE_ID.into(), json!("#777777"));
        let dialog = theme_dialog_context(&ws, None, None).unwrap();
        assert_eq!(dialog.context.light_tokens["--destructive"], "#777777");
        assert!(dialog.gallery.is_empty());
        assert!(dialog.official_presets.is_empty());
    }

    #[test]
    fn builtin_modes_are_inherited_and_revision_tracks_each_screen() {
        let mut ws = WorkspaceState::empty();
        let mut screen = create_blank_document("Telas.fig".into(), DocumentRole::Screen, None);
        let page = &mut screen.pages[0];
        page.active_mode_id = Some("light".into());
        page.children[0].active_mode_id = None;
        let mut other = page.children[0].clone();
        other.id = "other".into();
        other.active_mode_id = Some("dark".into());
        page.children.push(other);
        let read = |ws: &WorkspaceState| theme_context(ws, None, Some("1:10")).unwrap();
        ws.documents.push(screen);
        let first = read(&ws);
        assert_eq!(first.color_mode, "light");
        assert_eq!(first.theme_mode_id.as_deref(), Some("light"));
        assert!(first.mixed_modes);
        ws.documents[0].pages[0].children[1].active_mode_id = Some("light".into());
        let second = read(&ws);
        assert!(!second.mixed_modes);
        assert_ne!(first.source_revision, second.source_revision);
        ws.documents[0].pages[0].children[0].active_mode_id = Some("dark".into());
        assert_eq!(read(&ws).color_mode, "dark");
    }

    fn document_with_palette_alias() -> ParsedFigDocument {
        let mut doc = create_blank_document("Telas.fig".into(), DocumentRole::Screen, None);
        doc.variable_collections =
            crate::figma::shadcn_kit::variables::build_collections_and_variables(&doc.id).0;
        doc.variable_collections.push(VariableCollection {
            id: "palette".into(),
            name: "Primitives".into(),
            default_mode_id: "one".into(),
            modes: vec![
                VariableMode {
                    mode_id: "one".into(),
                    name: "Green".into(),
                },
                VariableMode {
                    mode_id: "two".into(),
                    name: "Blue".into(),
                },
            ],
        });
        let primitive = RawFigmaVariable {
            doc_id: doc.id.clone(),
            id: "brand".into(),
            name: "Brand".into(),
            collection_id: "palette".into(),
            collection_name: "Primitives".into(),
            value_type: "COLOR".into(),
            value: json!("#00FF00"),
            mode_values: HashMap::from([
                ("one".into(), json!("#00FF00")),
                ("two".into(), json!("#0000FF")),
            ]),
            alias_target: None,
            color_formulas: HashMap::new(),
        };
        let alias = RawFigmaVariable {
            id: "primary".into(),
            name: "color/primary".into(),
            collection_id: SHADCN_THEME_COLLECTION_ID.into(),
            collection_name: "Theme".into(),
            mode_values: HashMap::from([
                (SHADCN_THEME_LIGHT_MODE_ID.into(), json!({"alias": "brand"})),
                (SHADCN_THEME_DARK_MODE_ID.into(), json!({"alias": "brand"})),
            ]),
            ..primitive.clone()
        };
        doc.variables = vec![primitive, alias];
        doc.pages[0]
            .active_modes
            .insert("palette".into(), "two".into());
        doc
    }

    #[test]
    fn density_edits_preserve_a_theme_alias_into_an_independent_palette() {
        use crate::editor::color_formulas::ColorFormula;
        use crate::figma::{parser::parse_fig_bytes_with_archive, roundtrip::serialize_document_to_fig_bytes};
        use std::collections::HashSet;
        let mut doc = document_with_palette_alias();
        let mut ring = doc.variables[1].clone();
        ring.id = "ring".into();
        ring.name = "color/ring".into();
        for (mode, value) in &mut ring.mode_values {
            *value = json!("#00FF00");
            ring.color_formulas.insert(mode.clone(), ColorFormula::Alias { base: "primary".into() });
        }
        doc.variables.push(ring);
        let bytes = serialize_document_to_fig_bytes(&doc, None, &HashSet::new(), &HashSet::new()).unwrap();
        let (mut doc, _) = parse_fig_bytes_with_archive(&bytes, None, doc.name, DocumentRole::Screen).unwrap();
        let palette = doc.variable_collections.iter().find(|c| c.name == "Primitives").unwrap();
        let palette_id = palette.id.clone();
        let green = palette.modes[0].mode_id.clone();
        let blue = palette.modes[1].mode_id.clone();
        doc.pages[0].active_modes.insert(palette_id.clone(), blue);
        doc.pages[0].children[0].fills[0].bound_variable = Some("color/ring".into());
        let mut ws = WorkspaceState::empty();
        ws.documents.push(doc);
        let read = |ws: &WorkspaceState| theme_context(ws, None, Some("1:10")).unwrap();
        let ctx = read(&ws);
        let input = ShadcnThemeInput {
            doc_id: ctx.doc_id,
            frame_id: ctx.frame_id,
            source_revision: Some(ctx.source_revision),
            edits: vec!["metricOverrides".into()],
            metric_overrides: Some(BTreeMap::from([("sizeControlMd".into(), 37.)])),
            ..Default::default()
        };
        let preview = preview_theme(&ws, &input).unwrap();
        assert_eq!(preview.light_tokens["--ring"], "#0000FF");
        assert_eq!(preview.changes.len(), 1);
        apply_reviewed_theme(&mut ws, &input, &preview.review_id).unwrap();
        assert_eq!(read(&ws).dark_tokens["--ring"], "#0000FF");
        let frame = &ws.documents[0].pages[0].children[0];
        assert_eq!(frame.fills[0].color.as_ref().unwrap().to_hex(), "#0000FF");
        // Ring's cached green matches the edit, but the selected palette made it blue.
        let ctx = read(&ws);
        let edit = ShadcnThemeInput {
            doc_id: ctx.doc_id,
            frame_id: ctx.frame_id,
            source_revision: Some(ctx.source_revision),
            edits: vec!["css".into()],
            css: Some(":root { --primary: #00FF00; }".into()),
            ..Default::default()
        };
        let preview = preview_theme(&ws, &edit).unwrap();
        assert_eq!(preview.light_tokens["--ring"], "#00FF00");
        assert_eq!(preview.dark_tokens["--ring"], "#0000FF");
        assert!(preview.css_declarations.contains("--ring: #00FF00"));
        let ring = preview.changes.iter().find(|change| change.token == "--ring").unwrap();
        assert!(ring.derived);
        assert_eq!(ring.before.as_deref(), Some("#0000FF"));
        assert_eq!(ring.after, "#00FF00");
        let direct = ShadcnThemeInput {
            css: Some(":root { --ring: #00FF00; }".into()),
            ..edit.clone()
        };
        let converted = preview_theme(&ws, &direct).unwrap();
        assert!(converted.changes.iter().any(|c| c.token == "--ring"
            && c.conversion.as_deref() == Some("Alias")
            && c.before.as_deref() == Some("#0000FF") && c.after == "#00FF00"));
        apply_reviewed_theme(&mut ws, &edit, &preview.review_id).unwrap();
        assert_eq!(read(&ws).light_tokens["--ring"], preview.light_tokens["--ring"]);
        assert_eq!(read(&ws).dark_tokens["--ring"], preview.dark_tokens["--ring"]);
        ws.documents[0].pages[0].active_modes.insert(palette_id, green);
        assert_eq!(read(&ws).dark_tokens["--ring"], "#00FF00");
    }

    #[test]
    fn alias_uses_the_independent_mode_of_its_target_collection() {
        let mut ws = WorkspaceState::empty();
        ws.documents.push(document_with_palette_alias());
        let read = |ws: &WorkspaceState| theme_context(ws, None, Some("1:10")).unwrap();
        let blue = read(&ws);
        assert_eq!(blue.light_tokens["--primary"], "#0000FF");
        assert_eq!(blue.dark_tokens["--primary"], "#0000FF");
        ws.documents[0].pages[0].children[0]
            .active_modes
            .insert("palette".into(), "one".into());
        let green = read(&ws);
        assert_eq!(green.dark_tokens["--primary"], "#00FF00");
        assert_ne!(green.source_revision, blue.source_revision);
    }

    #[test]
    fn token_extraction_resolves_palette_aliases_without_a_selected_frame() {
        let mut doc = document_with_palette_alias();
        let primary = doc
            .variables
            .iter_mut()
            .find(|v| v.id == "primary")
            .unwrap();
        primary.value = primary.mode_values[SHADCN_THEME_DARK_MODE_ID].clone();
        let palette = doc
            .variable_collections
            .iter()
            .position(|c| c.id == "palette")
            .unwrap();
        for (mode, expected) in [("one", "#00FF00"), ("two", "#0000FF")] {
            doc.variable_collections[palette].default_mode_id = mode.into();
            let bundle = crate::figma::tokens::extract_design_tokens(std::slice::from_ref(&doc));
            let primary = bundle.tokens.iter().find(|t| t.id == "primary").unwrap();
            assert_eq!(primary.mode_values["Light"], expected);
            assert_eq!(primary.mode_values["Dark"], expected);
            assert_eq!(primary.value, expected);
        }
        let primary = doc.variables.iter().find(|v| v.id == "primary").unwrap();
        for mode in [SHADCN_THEME_LIGHT_MODE_ID, SHADCN_THEME_DARK_MODE_ID] {
            assert_eq!(primary.mode_values[mode], json!({"alias": "brand"}));
        }
    }

    #[test]
    fn alias_history_and_sync_follow_the_inherited_palette_mode() {
        use crate::design_systems::DesignSystemStore;
        use crate::editor::library::{redo_in_workspace, undo_in_workspace};
        use crate::workspace::project::{Preset, ProjectRequest, Source};
        use crate::workspace::web_app::THEME_FILE;

        let parent = tempfile::tempdir().unwrap();
        let mut ws = ProjectRequest::Create {
            parent: parent.path().into(),
            name: "Palette".into(),
            profile_id: "shadcn-ui".into(),
            source: Source::Blank {
                preset: Preset::Desktop,
            },
        }
        .load(&DesignSystemStore::with_builtin_presets())
        .unwrap();
        ws.documents = vec![document_with_palette_alias()];
        let id = ws.documents[0].id.clone();
        let read = |ws: &WorkspaceState| theme_context(ws, Some(&id), Some("1:10")).unwrap();
        let mut input = ShadcnThemeInput {
            doc_id: Some(id.clone()),
            frame_id: Some("1:10".into()),
            source_revision: Some(read(&ws).source_revision),
            edits: vec!["css".into()],
            css: Some(":root { --primary: #123456; } .dark { --primary: #ABCDEF; }".into()),
            ..Default::default()
        };
        let preview = preview_theme(&ws, &input).unwrap();
        let (_, files) = apply_reviewed_theme(&mut ws, &input, &preview.review_id).unwrap();
        assert!(files.is_empty());
        let check = |store: &DesignSystemStore, ctx: &ThemeContext| {
            let primary = store
                .active()
                .reference_tokens
                .iter()
                .find(|t| t.css_var == "--primary")
                .unwrap();
            assert_eq!(primary.mode_values["Light"], ctx.light_tokens["--primary"]);
            assert_eq!(primary.mode_values["Dark"], ctx.dark_tokens["--primary"]);
            let active = if ctx.color_mode == "light" {
                &ctx.light_tokens
            } else {
                &ctx.dark_tokens
            };
            assert_eq!(primary.value, active["--primary"]);
        };
        for redo in [false, true, false] {
            if redo {
                redo_in_workspace(&mut ws.documents, &mut ws.history, &id).unwrap();
            } else {
                undo_in_workspace(&mut ws.documents, &mut ws.history, &id).unwrap();
            }
            reconcile_theme_history(&mut ws, &id);
            let ctx = read(&ws);
            assert_eq!(
                ctx.light_tokens["--primary"],
                if redo { "#123456" } else { "#0000FF" }
            );
            assert_eq!(
                ctx.dark_tokens["--primary"],
                if redo { "#ABCDEF" } else { "#0000FF" }
            );
            check(&ws.design_systems, &ctx);
        }
        input.edits.clear();
        input.css = None;
        input.sync_to_code = true;
        // A reopened review uses the currently selected frame, even if its palette changed.
        ws.documents[0].pages[0].children[0]
            .active_modes
            .insert("palette".into(), "one".into());
        let green = read(&ws);
        input.source_revision = Some(green.source_revision.clone());
        check(&prepare_theme(&ws, &input).unwrap().design_systems, &green);
        ws.documents[0].pages[0].children[0]
            .active_modes
            .remove("palette");
        let ctx = read(&ws);
        input.source_revision = Some(ctx.source_revision.clone());
        let preview = preview_theme(&ws, &input).unwrap();
        apply_reviewed_theme(&mut ws, &input, &preview.review_id).unwrap();
        let root = ws.target_repo_path.as_ref().unwrap();
        let saved = DesignSystemStore::load_from_path(root).unwrap().unwrap();
        check(&saved, &ctx);
        let css = std::fs::read_to_string(root.join(THEME_FILE)).unwrap();
        assert_eq!(css.matches("--primary: #0000FF;").count(), 2);
    }
}
