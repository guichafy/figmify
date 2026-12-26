//! 32 vector Lucide icons (16×16 `SYMBOL`s, stroke 1.75px, round caps/joins)
//! for Page 2 (`Icons (Lucide)`) of `ShadcnUI.ds.fig` and `INSTANCE_SWAP` pickers.

use super::{solid_paint, IdGen};
use crate::figma::parser::FigNode;
use crate::figma::vectors::VectorPathData;
use std::collections::HashMap;

pub(crate) const SHADCN_ICON_SLUGS: [&str; 32] = [
    "plus",
    "search",
    "check",
    "x",
    "chevron-down",
    "chevron-right",
    "chevron-left",
    "arrow-right",
    "settings",
    "user",
    "mail",
    "lock",
    "bell",
    "calendar",
    "home",
    "layout-dashboard",
    "credit-card",
    "trash-2",
    "pencil",
    "copy",
    "download",
    "upload",
    "filter",
    "sliders-horizontal",
    "alert-circle",
    "info",
    "check-circle-2",
    "sun",
    "moon",
    "more-horizontal",
    "external-link",
    "sparkles",
];

/// Open stroked vector paths in 16×16 coordinate space (scaled from 24×24 Lucide geometry),
/// using only `M`, `L`, `C`, `Q`, `Z` commands compatible with Kiwi `commandsBlob`, DOM SVG and Skia.
fn icon_svg_path(slug: &str) -> &'static str {
    match slug {
        "plus" => "M 8 3 L 8 13 M 3 8 L 13 8",
        "search" => "M 7 2.5 C 9.48 2.5 11.5 4.52 11.5 7 C 11.5 9.48 9.48 11.5 7 11.5 C 4.52 11.5 2.5 9.48 2.5 7 C 2.5 4.52 4.52 2.5 7 2.5 Z M 10.4 10.4 L 13.8 13.8",
        "check" => "M 3 8.5 L 6.3 11.8 L 13.2 4.5",
        "x" => "M 4 4 L 12 12 M 12 4 L 4 12",
        "chevron-down" => "M 4 6 L 8 10 L 12 6",
        "chevron-right" => "M 6 4 L 10 8 L 6 12",
        "chevron-left" => "M 10 4 L 6 8 L 10 12",
        "arrow-right" => "M 3 8 L 13 8 M 9 4 L 13 8 L 9 12",
        "settings" => "M 8 5.5 C 9.38 5.5 10.5 6.62 10.5 8 C 10.5 9.38 9.38 10.5 8 10.5 C 6.62 10.5 5.5 9.38 5.5 8 C 5.5 6.62 6.62 5.5 8 5.5 Z M 8 2 L 8 3.6 M 8 12.4 L 8 14 M 2 8 L 3.6 8 M 12.4 8 L 14 8 M 3.8 3.8 L 4.9 4.9 M 11.1 11.1 L 12.2 12.2 M 12.2 3.8 L 11.1 4.9 M 4.9 11.1 L 3.8 12.2",
        "user" => "M 8 2.5 C 9.66 2.5 11 3.84 11 5.5 C 11 7.16 9.66 8.5 8 8.5 C 6.34 8.5 5 7.16 5 5.5 C 5 3.84 6.34 2.5 8 2.5 Z M 3 13.5 C 3 11.2 5.2 10 8 10 C 10.8 10 13 11.2 13 13.5",
        "mail" => "M 2.5 4 L 13.5 4 L 13.5 12 L 2.5 12 Z M 2.5 4.5 L 8 8.8 L 13.5 4.5",
        "lock" => "M 3.5 7.5 L 12.5 7.5 L 12.5 13.5 L 3.5 13.5 Z M 5.5 7.5 L 5.5 5.2 C 5.5 3.6 6.6 2.5 8 2.5 C 9.4 2.5 10.5 3.6 10.5 5.2 L 10.5 7.5",
        "bell" => "M 4 11 L 12 11 L 11.2 9.4 L 11.2 6.5 C 11.2 4.6 9.8 3.2 8 3.2 C 6.2 3.2 4.8 4.6 4.8 6.5 L 4.8 9.4 Z M 6.8 13 C 7.2 13.5 8.8 13.5 9.2 13",
        "calendar" => "M 2.5 4.2 L 13.5 4.2 L 13.5 13.5 L 2.5 13.5 Z M 2.5 7.2 L 13.5 7.2 M 5.5 2.5 L 5.5 4.8 M 10.5 2.5 L 10.5 4.8",
        "home" => "M 2.5 7.5 L 8 2.8 L 13.5 7.5 M 4 6.5 L 4 13.2 L 12 13.2 L 12 6.5 M 6.5 13.2 L 6.5 9.5 L 9.5 9.5 L 9.5 13.2",
        "layout-dashboard" => "M 2.5 2.5 L 7 2.5 L 7 8.5 L 2.5 8.5 Z M 9 2.5 L 13.5 2.5 L 13.5 6 L 9 6 Z M 9 7.8 L 13.5 7.8 L 13.5 13.5 L 9 13.5 Z M 2.5 10.2 L 7 10.2 L 7 13.5 L 2.5 13.5 Z",
        "credit-card" => "M 2 4 L 14 4 L 14 12 L 2 12 Z M 2 6.8 L 14 6.8 M 4.5 9.6 L 7.5 9.6",
        "trash-2" => "M 3 4.5 L 13 4.5 M 5.5 4.5 L 5.5 2.8 L 10.5 2.8 L 10.5 4.5 M 4.2 4.5 L 4.8 13.2 L 11.2 13.2 L 11.8 4.5 M 6.8 7 L 6.8 11 M 9.2 7 L 9.2 11",
        "pencil" => "M 3 13 L 4 9.5 L 10.8 2.7 L 13.3 5.2 L 6.5 12 Z M 9.5 4 L 12 6.5",
        "copy" => "M 6 6 L 13 6 L 13 13 L 6 13 Z M 3 10 L 3 3 L 10 3",
        "download" => "M 8 2.5 L 8 10 M 5 7.5 L 8 10.5 L 11 7.5 M 3 12.8 L 13 12.8",
        "upload" => "M 8 10.5 L 8 3 M 5 5.5 L 8 2.5 L 11 5.5 M 3 12.8 L 13 12.8",
        "filter" => "M 2.5 3.5 L 13.5 3.5 L 9.5 8.2 L 9.5 12.8 L 6.5 11.5 L 6.5 8.2 Z",
        "sliders-horizontal" => "M 2.5 4.5 L 13.5 4.5 M 2.5 8 L 13.5 8 M 2.5 11.5 L 13.5 11.5 M 6 3 L 6 6 M 10 6.5 L 10 9.5 M 5 10 L 5 13",
        "alert-circle" => "M 8 2 C 11.31 2 14 4.69 14 8 C 14 11.31 11.31 14 8 14 C 4.69 14 2 11.31 2 8 C 2 4.69 4.69 2 8 2 Z M 8 5.2 L 8 8.4 M 8 10.8 L 8 11.2",
        "info" => "M 8 2 C 11.31 2 14 4.69 14 8 C 14 11.31 11.31 14 8 14 C 4.69 14 2 11.31 2 8 C 2 4.69 4.69 2 8 2 Z M 8 7.4 L 8 11.2 M 8 5 L 8 5.4",
        "check-circle-2" => "M 8 2 C 11.31 2 14 4.69 14 8 C 14 11.31 11.31 14 8 14 C 4.69 14 2 11.31 2 8 C 2 4.69 4.69 2 8 2 Z M 5.2 8.2 L 7.2 10.2 L 10.8 6.2",
        "sun" => "M 8 5.2 C 9.55 5.2 10.8 6.45 10.8 8 C 10.8 9.55 9.55 10.8 8 10.8 C 6.45 10.8 5.2 9.55 5.2 8 C 5.2 6.45 6.45 5.2 8 5.2 Z M 8 2 L 8 3.2 M 8 12.8 L 8 14 M 2 8 L 3.2 8 M 12.8 8 L 14 8 M 3.8 3.8 L 4.7 4.7 M 11.3 11.3 L 12.2 12.2 M 12.2 3.8 L 11.3 4.7 M 4.7 11.3 L 3.8 12.2",
        "moon" => "M 11.8 9.8 C 10.8 11.7 8.8 13 6.5 13 C 3.5 13 1.5 10.6 2.2 7.5 C 2.7 5.2 4.5 3.4 6.8 2.8 C 5.8 5 6.4 7.7 8.4 9.1 C 9.4 9.8 10.6 10 11.8 9.8 Z",
        "more-horizontal" => "M 4 8 L 4.5 8 M 8 8 L 8.5 8 M 12 8 L 12.5 8",
        "external-link" => "M 9.5 2.5 L 13.5 2.5 L 13.5 6.5 M 7 9 L 13.5 2.5 M 11.5 8.5 L 11.5 13 L 3 13 L 3 4.5 L 7.5 4.5",
        "sparkles" => "M 8 2 L 9.2 6.8 L 14 8 L 9.2 9.2 L 8 14 L 6.8 9.2 L 2 8 L 6.8 6.8 Z M 12.5 2.5 L 12.5 4.5 M 11.5 3.5 L 13.5 3.5",
        _ => "M 3 8 L 13 8 M 8 3 L 8 13",
    }
}

pub(crate) fn build_icons_page(
    doc_id: &str,
    id_gen: &mut IdGen,
) -> (FigNode, HashMap<String, FigNode>) {
    let mut children = Vec::with_capacity(SHADCN_ICON_SLUGS.len());
    let mut by_slug = HashMap::with_capacity(SHADCN_ICON_SLUGS.len());

    for (idx, slug) in SHADCN_ICON_SLUGS.iter().enumerate() {
        let col = (idx % 8) as f64;
        let row = (idx / 8) as f64;
        let x = 40.0 + col * 64.0;
        let y = 40.0 + row * 64.0;
        let key = format!("shadcn:icon/{slug}");
        let icon = FigNode {
            id: id_gen.next(),
            doc_id: doc_id.into(),
            name: (*slug).into(),
            node_type: "SYMBOL".into(),
            visible: true,
            locked: false,
            clips_content: false,
            layout_positioning: "AUTO".into(),
            opacity: 1.0,
            rotation: 0.0,
            blend_mode: "NORMAL".into(),
            is_mask: false,
            constraints: None,
            x,
            y,
            width: 16.0,
            height: 16.0,
            corner_radius: 0.0,
            corner_radii: None,
            fills: vec![],
            strokes: vec![solid_paint("#FAFAFA", Some("color/foreground"))],
            stroke_weight: 1.75,
            effects: vec![],
            auto_layout: None,
            text: None,
            component_key: Some(key),
            is_component_set: false,
            instance_ref: None,
            bound_variables: HashMap::new(),
            vector_paths: vec![VectorPathData {
                data: icon_svg_path(slug).into(),
                winding_rule: "nonzero".into(),
                is_stroke: true,
                stroke_cap: Some("ROUND".into()),
                stroke_join: Some("ROUND".into()),
            }],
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
            children: vec![],
        };
        by_slug.insert((*slug).to_string(), icon.clone());
        children.push(icon);
    }

    let page = FigNode {
        id: "0:2".into(),
        doc_id: doc_id.into(),
        name: "Icons (Lucide)".into(),
        node_type: "CANVAS".into(),
        visible: true,
        locked: false,
        clips_content: false,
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
        children,
    };
    (page, by_slug)
}
