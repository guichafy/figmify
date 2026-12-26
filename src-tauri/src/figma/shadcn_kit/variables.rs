//! Multi-collection Figma variables (`Theme` Light/Dark + `Style` 8 presets)
//! and Page 1 (`Tokens & Styles`) swatch documentation for `ShadcnUI.ds.fig`.

use super::{
    make_frame, make_text, solid_paint, IdGen, ShadcnStyleSpec, SHADCN_STYLE_COLLECTION_ID,
    SHADCN_THEME_COLLECTION_ID, SHADCN_THEME_DARK_MODE_ID, SHADCN_THEME_LIGHT_MODE_ID,
};
use crate::figma::parser::{
    AutoLayout, FigNode, RawFigmaVariable, VariableCollection, VariableMode,
};
use crate::workspace::web_app::scheme::SHADCN_SEMANTIC_DEFAULTS;
use serde_json::{json, Value};
use std::collections::HashMap;

pub(crate) const SHADCN_STYLE_SPECS: [ShadcnStyleSpec; 8] = [
    ShadcnStyleSpec {
        name: "Vega",
        mode_id: "10:21",
        radius_control: 8.0,
        radius_card: 12.0,
        radius_badge: 999.0,
        spacing_control_x: 16.0,
        spacing_control_y: 8.0,
        spacing_card: 24.0,
        spacing_gap: 12.0,
        size_control_sm: 32.0,
        size_control_md: 36.0,
        size_control_lg: 40.0,
        font_sans: "Inter",
    },
    ShadcnStyleSpec {
        name: "Nova",
        mode_id: "10:22",
        radius_control: 8.0,
        radius_card: 10.0,
        radius_badge: 999.0,
        spacing_control_x: 12.0,
        spacing_control_y: 6.0,
        spacing_card: 16.0,
        spacing_gap: 8.0,
        size_control_sm: 28.0,
        size_control_md: 32.0,
        size_control_lg: 36.0,
        font_sans: "Inter",
    },
    ShadcnStyleSpec {
        name: "Maia",
        mode_id: "10:23",
        radius_control: 14.0,
        radius_card: 20.0,
        radius_badge: 999.0,
        spacing_control_x: 20.0,
        spacing_control_y: 10.0,
        spacing_card: 28.0,
        spacing_gap: 16.0,
        size_control_sm: 36.0,
        size_control_md: 40.0,
        size_control_lg: 44.0,
        font_sans: "Inter",
    },
    ShadcnStyleSpec {
        name: "Lyra",
        mode_id: "10:24",
        radius_control: 0.0,
        radius_card: 0.0,
        radius_badge: 0.0,
        spacing_control_x: 14.0,
        spacing_control_y: 7.0,
        spacing_card: 20.0,
        spacing_gap: 10.0,
        size_control_sm: 30.0,
        size_control_md: 34.0,
        size_control_lg: 38.0,
        font_sans: "JetBrains Mono",
    },
    ShadcnStyleSpec {
        name: "Mira",
        mode_id: "10:25",
        radius_control: 6.0,
        radius_card: 8.0,
        radius_badge: 6.0,
        spacing_control_x: 10.0,
        spacing_control_y: 4.0,
        spacing_card: 14.0,
        spacing_gap: 6.0,
        size_control_sm: 24.0,
        size_control_md: 28.0,
        size_control_lg: 32.0,
        font_sans: "Inter",
    },
    ShadcnStyleSpec {
        name: "Luma",
        mode_id: "10:26",
        radius_control: 12.0,
        radius_card: 18.0,
        radius_badge: 999.0,
        spacing_control_x: 18.0,
        spacing_control_y: 9.0,
        spacing_card: 24.0,
        spacing_gap: 14.0,
        size_control_sm: 34.0,
        size_control_md: 38.0,
        size_control_lg: 42.0,
        font_sans: "Inter",
    },
    ShadcnStyleSpec {
        name: "Sera",
        mode_id: "10:27",
        radius_control: 6.0,
        radius_card: 10.0,
        radius_badge: 999.0,
        spacing_control_x: 16.0,
        spacing_control_y: 8.0,
        spacing_card: 22.0,
        spacing_gap: 12.0,
        size_control_sm: 32.0,
        size_control_md: 36.0,
        size_control_lg: 40.0,
        font_sans: "Inter",
    },
    ShadcnStyleSpec {
        name: "Rhea",
        mode_id: "10:28",
        radius_control: 10.0,
        radius_card: 14.0,
        radius_badge: 999.0,
        spacing_control_x: 16.0,
        spacing_control_y: 8.0,
        spacing_card: 24.0,
        spacing_gap: 12.0,
        size_control_sm: 32.0,
        size_control_md: 36.0,
        size_control_lg: 40.0,
        font_sans: "Inter",
    },
];

pub(crate) fn style_spec_by_name(name: &str) -> Option<ShadcnStyleSpec> {
    let needle = name.trim();
    SHADCN_STYLE_SPECS
        .iter()
        .copied()
        .find(|s| s.name.eq_ignore_ascii_case(needle) || s.mode_id == needle)
}

pub(crate) fn dark_color_hex(token_name: &str) -> &'static str {
    let css = token_name.strip_prefix("color/").unwrap_or(token_name);
    let css_var = if css.starts_with("--") {
        css.to_string()
    } else {
        format!("--{css}")
    };
    SHADCN_SEMANTIC_DEFAULTS
        .iter()
        .find(|(k, _, _)| *k == css_var)
        .map(|(_, _, dark)| *dark)
        .unwrap_or("#fafafa")
}

const FLOAT_VARS: [(&str, fn(&ShadcnStyleSpec) -> f64); 10] = [
    ("radius/control", |s| s.radius_control),
    ("radius/card", |s| s.radius_card),
    ("radius/badge", |s| s.radius_badge),
    ("spacing/control-x", |s| s.spacing_control_x),
    ("spacing/control-y", |s| s.spacing_control_y),
    ("spacing/card", |s| s.spacing_card),
    ("spacing/gap", |s| s.spacing_gap),
    ("size/control-sm", |s| s.size_control_sm),
    ("size/control-md", |s| s.size_control_md),
    ("size/control-lg", |s| s.size_control_lg),
];

pub(crate) fn style_variable_default(var: &RawFigmaVariable, mode: &str) -> Option<Value> {
    let style = style_spec_by_name(mode)?;
    let name = var.name.trim().trim_start_matches("--");
    match var.value_type.as_str() {
        "STRING" if name.eq_ignore_ascii_case("font/sans") => Some(json!(style.font_sans)),
        "FLOAT" => FLOAT_VARS.iter().find(|(key, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, getter)| json!(getter(&style))),
        _ => None,
    }
}

pub(crate) fn build_collections_and_variables(
    doc_id: &str,
) -> (Vec<VariableCollection>, Vec<RawFigmaVariable>) {
    let theme_collection = VariableCollection {
        id: SHADCN_THEME_COLLECTION_ID.into(),
        name: "Theme".into(),
        default_mode_id: SHADCN_THEME_DARK_MODE_ID.into(),
        modes: vec![
            VariableMode {
                mode_id: SHADCN_THEME_LIGHT_MODE_ID.into(),
                name: "Light".into(),
            },
            VariableMode {
                mode_id: SHADCN_THEME_DARK_MODE_ID.into(),
                name: "Dark".into(),
            },
        ],
    };

    let style_collection = VariableCollection {
        id: SHADCN_STYLE_COLLECTION_ID.into(),
        name: "Style".into(),
        default_mode_id: SHADCN_STYLE_SPECS[0].mode_id.into(),
        modes: SHADCN_STYLE_SPECS
            .iter()
            .map(|s| VariableMode {
                mode_id: s.mode_id.into(),
                name: s.name.into(),
            })
            .collect(),
    };

    let mut variables = Vec::new();
    for (idx, (css_var, light_hex, dark_hex)) in SHADCN_SEMANTIC_DEFAULTS.iter().enumerate() {
        let slug = css_var.trim_start_matches("--");
        let name = format!("color/{slug}");
        let mut mode_values = HashMap::new();
        mode_values.insert(
            SHADCN_THEME_LIGHT_MODE_ID.into(),
            Value::String(light_hex.to_uppercase()),
        );
        mode_values.insert(
            SHADCN_THEME_DARK_MODE_ID.into(),
            Value::String(dark_hex.to_uppercase()),
        );
        variables.push(RawFigmaVariable {
            id: format!("10:{}", 101 + idx),
            doc_id: doc_id.into(),
            name,
            collection_id: SHADCN_THEME_COLLECTION_ID.into(),
            collection_name: "Theme".into(),
            value_type: "COLOR".into(),
            value: Value::String(dark_hex.to_uppercase()),
            mode_values,
            color_formulas: Default::default(),
            alias_target: None,
        });
    }

    for (idx, (name, getter)) in FLOAT_VARS.iter().enumerate() {
        let mut mode_values = HashMap::new();
        for spec in &SHADCN_STYLE_SPECS {
            mode_values.insert(spec.mode_id.into(), json!(getter(spec)));
        }
        variables.push(RawFigmaVariable {
            id: format!("10:{}", 201 + idx),
            doc_id: doc_id.into(),
            name: (*name).into(),
            collection_id: SHADCN_STYLE_COLLECTION_ID.into(),
            collection_name: "Style".into(),
            value_type: "FLOAT".into(),
            value: json!(getter(&SHADCN_STYLE_SPECS[0])),
            mode_values,
            color_formulas: Default::default(),
            alias_target: None,
        });
    }

    let mut font_modes = HashMap::new();
    for spec in &SHADCN_STYLE_SPECS {
        font_modes.insert(spec.mode_id.into(), Value::String(spec.font_sans.into()));
    }
    variables.push(RawFigmaVariable {
        id: "10:211".into(),
        doc_id: doc_id.into(),
        name: "font/sans".into(),
        collection_id: SHADCN_STYLE_COLLECTION_ID.into(),
        collection_name: "Style".into(),
        value_type: "STRING".into(),
        value: Value::String(SHADCN_STYLE_SPECS[0].font_sans.into()),
        mode_values: font_modes,
        color_formulas: Default::default(),
        alias_target: None,
    });

    (vec![theme_collection, style_collection], variables)
}

pub(crate) fn build_tokens_page(doc_id: &str, id_gen: &mut IdGen) -> FigNode {
    let mut board = make_frame(
        id_gen.next(),
        doc_id,
        "Shadcn Tokens & Styles",
        40.0,
        40.0,
        1280.0,
        1040.0,
        Some("#09090B"),
        Some("color/background"),
    );
    board.corner_radius = 12.0;
    board.bound_variables.insert("cornerRadius".into(), "radius/card".into());
    board.active_modes.insert(
        SHADCN_THEME_COLLECTION_ID.into(),
        SHADCN_THEME_DARK_MODE_ID.into(),
    );
    board.active_modes.insert(
        SHADCN_STYLE_COLLECTION_ID.into(),
        SHADCN_STYLE_SPECS[0].mode_id.into(),
    );
    board.auto_layout = Some(AutoLayout {
        mode: "VERTICAL".into(),
        spacing: 24.0,
        padding_top: 32.0,
        padding_right: 32.0,
        padding_bottom: 32.0,
        padding_left: 32.0,
        primary_align: "MIN".into(),
        counter_align: "MIN".into(),
        primary_sizing: "AUTO".into(),
        counter_sizing: "FIXED".into(),
        wrap: false,
    });

    let mut heading = make_text(
        id_gen.next(),
        doc_id,
        "Title",
        "shadcn/ui — Tokens Semânticos & Estilos",
        24.0,
        700,
        "#FAFAFA",
        Some("color/foreground"),
        640.0,
        32.0,
    );
    heading.bound_variables.insert("fontFamily".into(), "font/sans".into());
    board.children.push(heading);

    // 4-column swatch grid bound to all 32 semantic variables
    let mut grid = make_frame(
        id_gen.next(),
        doc_id,
        "Semantic Color Tokens (32)",
        0.0,
        0.0,
        1216.0,
        640.0,
        None,
        None,
    );
    grid.auto_layout = Some(AutoLayout {
        mode: "HORIZONTAL".into(),
        spacing: 12.0,
        padding_top: 0.0,
        padding_right: 0.0,
        padding_bottom: 0.0,
        padding_left: 0.0,
        primary_align: "MIN".into(),
        counter_align: "MIN".into(),
        primary_sizing: "FIXED".into(),
        counter_sizing: "AUTO".into(),
        wrap: true,
    });

    for (css_var, _, dark_hex) in SHADCN_SEMANTIC_DEFAULTS {
        let slug = css_var.trim_start_matches("--");
        let token_name = format!("color/{slug}");
        let mut card = make_frame(
            id_gen.next(),
            doc_id,
            &token_name,
            0.0,
            0.0,
            286.0,
            64.0,
            Some("#18181B"),
            Some("color/card"),
        );
        card.corner_radius = 8.0;
        card.bound_variables
            .insert("cornerRadius".into(), "radius/control".into());
        card.strokes = vec![solid_paint("#27272A", Some("color/border"))];
        card.stroke_weight = 1.0;
        card.auto_layout = Some(AutoLayout {
            mode: "HORIZONTAL".into(),
            spacing: 12.0,
            padding_top: 10.0,
            padding_right: 12.0,
            padding_bottom: 10.0,
            padding_left: 12.0,
            primary_align: "MIN".into(),
            counter_align: "CENTER".into(),
            primary_sizing: "FIXED".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });

        let mut swatch = make_frame(
            id_gen.next(),
            doc_id,
            "Swatch",
            0.0,
            0.0,
            36.0,
            36.0,
            Some(dark_hex),
            Some(&token_name),
        );
        swatch.corner_radius = 6.0;
        swatch.strokes = vec![solid_paint("#27272A", Some("color/border"))];
        swatch.stroke_weight = 1.0;
        card.children.push(swatch);

        let mut label = make_text(
            id_gen.next(),
            doc_id,
            "Token Name",
            css_var,
            13.0,
            500,
            "#FAFAFA",
            Some("color/card-foreground"),
            200.0,
            20.0,
        );
        label.bound_variables.insert("fontFamily".into(), "font/sans".into());
        card.children.push(label);
        grid.children.push(card);
    }
    board.children.push(grid);

    // Style presets summary row
    let mut style_row = make_frame(
        id_gen.next(),
        doc_id,
        "Style Presets (8)",
        0.0,
        0.0,
        1216.0,
        88.0,
        None,
        None,
    );
    style_row.auto_layout = Some(AutoLayout {
        mode: "HORIZONTAL".into(),
        spacing: 12.0,
        padding_top: 0.0,
        padding_right: 0.0,
        padding_bottom: 0.0,
        padding_left: 0.0,
        primary_align: "MIN".into(),
        counter_align: "MIN".into(),
        primary_sizing: "FIXED".into(),
        counter_sizing: "AUTO".into(),
        wrap: true,
    });
    for spec in &SHADCN_STYLE_SPECS {
        let mut pill = make_frame(
            id_gen.next(),
            doc_id,
            spec.name,
            0.0,
            0.0,
            140.0,
            64.0,
            Some("#18181B"),
            Some("color/card"),
        );
        pill.corner_radius = spec.radius_control;
        pill.strokes = vec![solid_paint("#27272A", Some("color/border"))];
        pill.stroke_weight = 1.0;
        pill.auto_layout = Some(AutoLayout {
            mode: "VERTICAL".into(),
            spacing: 4.0,
            padding_top: 10.0,
            padding_right: 12.0,
            padding_bottom: 10.0,
            padding_left: 12.0,
            primary_align: "CENTER".into(),
            counter_align: "MIN".into(),
            primary_sizing: "FIXED".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        pill.children.push(make_text(
            id_gen.next(),
            doc_id,
            "Style Name",
            spec.name,
            13.0,
            600,
            "#FAFAFA",
            Some("color/foreground"),
            116.0,
            18.0,
        ));
        pill.children.push(make_text(
            id_gen.next(),
            doc_id,
            "Style Meta",
            &format!("r={} · h={}", spec.radius_control as i32, spec.size_control_md as i32),
            11.0,
            400,
            "#A1A1AA",
            Some("color/muted-foreground"),
            116.0,
            16.0,
        ));
        style_row.children.push(pill);
    }
    board.children.push(style_row);

    FigNode::new(crate::figma::parser::Layer {
        id: "0:1".into(),
        doc_id: doc_id.into(),
        name: "Tokens & Styles".into(),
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
        children: vec![board],
    })
}
