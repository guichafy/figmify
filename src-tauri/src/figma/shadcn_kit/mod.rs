//! Offline generator for the built-in `ShadcnUI.ds.fig` Design System library
//! (3 pages, 2 multi-collection variable sets, 32 Lucide vector icons, 20 ComponentSets)
//! and real-instance shadcn/ui starter screen templates.

mod components;
mod icons;
mod templates;
pub(crate) mod variables;

use crate::editor::components::refresh_document_component_catalog;
use crate::editor::layout::recompute_document_layouts;
use crate::editor::ops::parse_hex_color;
use crate::editor::templates::Layout;
use crate::error::AppResult;
use crate::figma::parser::{DocumentRole, FigNode, Paint, ParsedFigDocument, TextStyle};
use crate::figma::roundtrip::serialize_document_to_fig_bytes;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

pub const SHADCN_THEME_COLLECTION_ID: &str = "10:1";
pub const SHADCN_THEME_LIGHT_MODE_ID: &str = "10:11";
pub const SHADCN_THEME_DARK_MODE_ID: &str = "10:12";

pub const SHADCN_STYLE_COLLECTION_ID: &str = "10:2";
pub const SHADCN_STYLES: [&str; 8] = [
    "Vega", "Nova", "Maia", "Lyra", "Mira", "Luma", "Sera", "Rhea",
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadcnStyleSpec {
    pub name: &'static str,
    pub mode_id: &'static str,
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
    pub font_sans: &'static str,
}

pub fn shadcn_style_values(style_name: &str) -> Option<ShadcnStyleSpec> {
    variables::style_spec_by_name(style_name)
}

pub fn shadcn_icon_slugs() -> &'static [&'static str] {
    &icons::SHADCN_ICON_SLUGS
}

pub(crate) struct IdGen {
    session: u64,
    local: u64,
}

impl IdGen {
    pub(crate) fn new(session: u64, start_local: u64) -> Self {
        Self {
            session,
            local: start_local,
        }
    }

    pub(crate) fn next(&mut self) -> String {
        let id = format!("{}:{}", self.session, self.local);
        self.local += 1;
        id
    }
}

pub(crate) fn solid_paint(hex: &str, bound_variable: Option<&str>) -> Paint {
    Paint {
        paint_type: "SOLID".into(),
        visible: true,
        opacity: 1.0,
        color: parse_hex_color(hex),
        image_hash: None,
        bound_variable: bound_variable.map(str::to_owned),
        gradient_stops: vec![],
        gradient_transform: None,
        image_scale_mode: None,
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn make_frame(
    id: String,
    doc_id: &str,
    name: &str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    fill_hex: Option<&str>,
    fill_token: Option<&str>,
) -> FigNode {
    let mut bound_variables = HashMap::new();
    let fills = match fill_hex {
        Some(hex) => {
            if let Some(tok) = fill_token {
                bound_variables.insert("fill".into(), tok.into());
            }
            vec![solid_paint(hex, fill_token)]
        }
        None => vec![],
    };
    FigNode::new(crate::figma::parser::Layer {
        id,
        doc_id: doc_id.into(),
        name: name.into(),
        node_type: "FRAME".into(),
        visible: true,
        locked: false,
        clips_content: true,
        grid: None,
        live_control: None,
        layout_positioning: "AUTO".into(),
        opacity: 1.0,
        rotation: 0.0,
        blend_mode: "NORMAL".into(),
        is_mask: false,
        constraints: None,
        x,
        y,
        width,
        height,
        corner_radius: 0.0,
        corner_radii: None,
        fills,
        strokes: vec![],
        stroke_weight: 0.0,
        effects: vec![],
        auto_layout: None,
        text: None,
        component_key: None,
        is_component_set: false,
        instance_ref: None,
        bound_variables,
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
        children: vec![],
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn make_text(
    id: String,
    doc_id: &str,
    name: &str,
    characters: &str,
    font_size: f64,
    font_weight: u32,
    color_hex: &str,
    color_token: Option<&str>,
    width: f64,
    height: f64,
) -> FigNode {
    let font_style = match font_weight {
        700.. => "Bold",
        600..=699 => "SemiBold",
        500..=599 => "Medium",
        _ => "Regular",
    };
    let mut bound_variables = HashMap::new();
    if let Some(tok) = color_token {
        bound_variables.insert("fill".into(), tok.into());
    }
    FigNode::new(crate::figma::parser::Layer {
        id,
        doc_id: doc_id.into(),
        name: name.into(),
        node_type: "TEXT".into(),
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
        width,
        height,
        corner_radius: 0.0,
        corner_radii: None,
        fills: vec![solid_paint(color_hex, color_token)],
        strokes: vec![],
        stroke_weight: 0.0,
        effects: vec![],
        auto_layout: None,
        text: Some(TextStyle {
            characters: characters.into(),
            font_family: "Inter".into(),
            font_style: font_style.into(),
            font_weight,
            font_size,
            line_height: Some((font_size * 1.4).round()),
            line_height_ratio: None,
            letter_spacing: Some(0.0),
            letter_spacing_ratio: None,
            text_align: "LEFT".into(),
            styled_segments: vec![],
            shared_style: None, auto_width: false, max_lines: None,
        }),
        component_key: None,
        is_component_set: false,
        instance_ref: None,
        bound_variables,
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
        children: vec![],
    })
}

/// Generate the complete offline binary `.fig` archive for `Biblioteca.ds.fig` (`ShadcnUI.ds.fig`).
pub fn generate_shadcn_design_system_fig() -> AppResult<Vec<u8>> {
    let doc_id = Uuid::new_v4().to_string();
    let mut id_gen = IdGen::new(1, 50);

    let (variable_collections, variables) = variables::build_collections_and_variables(&doc_id);
    let page_tokens = variables::build_tokens_page(&doc_id, &mut id_gen);
    let (page_icons, icon_map) = icons::build_icons_page(&doc_id, &mut id_gen);
    let page_components = components::build_components_page(&doc_id, &icon_map, &mut id_gen);

    let mut doc = ParsedFigDocument {
        id: doc_id,
        name: "Biblioteca.ds.fig".into(),
        file_path: None,
        role: DocumentRole::DesignSystem,
        figma_version: 101,
        magic: "fig-kiwi".into(),
        node_count: 0,
        pages: vec![page_tokens, page_icons, page_components].into(),
        internal_sets: vec![],
        components: vec![],
        variables,
        styles: vec![],
        variable_collections,
        closed_instances: 0,
        images: HashMap::new(),
        thumbnail_data_uri: None,
    };

    recompute_document_layouts(&mut doc);
    refresh_document_component_catalog(&mut doc);

    serialize_document_to_fig_bytes(&doc, None, &HashSet::new(), &HashSet::new())
}

pub(crate) fn generate_shadcn_template_screen(
    kind: Layout,
    library_doc: &ParsedFigDocument,
    brand_name: &str,
) -> AppResult<ParsedFigDocument> {
    templates::generate_shadcn_template_screen(kind, library_doc, brand_name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::components::list_component_sets;
    use crate::editor::modes::apply_collection_mode_to_node;
    use crate::figma::parser::{
        find_node, parse_fig_bytes_with_archive, resolve_cross_file_references, DocumentRole,
    };
    use crate::figma::roundtrip::serialize_document_to_fig_bytes;
    use std::collections::HashSet;

    #[test]
    fn shadcn_kit_generates_3_pages_2_collections_32_icons_and_20_component_sets() {
        let bytes = generate_shadcn_design_system_fig().unwrap();
        let (doc, _archive) = parse_fig_bytes_with_archive(
            &bytes,
            None,
            "Biblioteca.ds.fig".into(),
            DocumentRole::DesignSystem,
        )
        .unwrap();
        assert_eq!(
            doc.pages.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
            vec!["Tokens & Styles", "Icons (Lucide)", "Components"]
        );
        assert_eq!(doc.variable_collections.len(), 2);
        assert_eq!(doc.variable_collections[0].name, "Theme");
        assert_eq!(doc.variable_collections[0].modes.len(), 2);
        assert_eq!(doc.variable_collections[1].name, "Style");
        assert_eq!(doc.variable_collections[1].modes.len(), 8);
        assert!(
            doc.variables
                .iter()
                .filter(|v| v.collection_name == "Theme")
                .count()
                >= 32
        );
        let icons = &doc.pages[1].children;
        assert_eq!(icons.len(), 32);
        assert!(icons
            .iter()
            .all(|n| n.node_type == "SYMBOL" && !n.vector_paths.is_empty()));
        assert_eq!(shadcn_icon_slugs().len(), 32);
        let sets = list_component_sets(&[doc.clone()]);
        assert_eq!(sets.len(), 20);
        let button = sets.iter().find(|s| s.set_name == "Button").unwrap();
        assert_eq!(button.variants.len(), 24);
        assert!(button
            .prop_defs
            .iter()
            .any(|p| p.name == "showLeftIcon" && p.prop_type == "BOOLEAN"));
        assert!(button
            .prop_defs
            .iter()
            .any(|p| p.name == "leftIcon" && p.prop_type == "INSTANCE_SWAP"));
        assert!(button
            .prop_defs
            .iter()
            .any(|p| p.name == "label" && p.prop_type == "TEXT"));
    }

    #[test]
    fn shadcn_template_screens_resolve_100_percent_against_library_and_switch_modes() {
        let lib_bytes = generate_shadcn_design_system_fig().unwrap();
        let (lib_doc, _) = parse_fig_bytes_with_archive(
            &lib_bytes,
            None,
            "Biblioteca.ds.fig".into(),
            DocumentRole::DesignSystem,
        )
        .unwrap();

        for layout in [Layout::Login, Layout::Dashboard, Layout::Checkout] {
            let screen = generate_shadcn_template_screen(layout, &lib_doc, "Acme").unwrap();
            let mut docs = vec![lib_doc.clone(), screen];
            resolve_cross_file_references(&mut docs);

            let mut instance_count = 0usize;
            fn check_instances(node: &crate::figma::parser::FigNode, count: &mut usize) {
                if node.node_type == "INSTANCE" {
                    *count += 1;
                    assert_eq!(
                        node.instance_ref.as_ref().map(|r| r.resolution.as_str()),
                        Some("cross_file_ds"),
                        "Instance '{}' did not resolve against library",
                        node.name
                    );
                }
                for c in &node.children {
                    check_instances(c, count);
                }
            }
            for p in &docs[1].pages {
                check_instances(p, &mut instance_count);
            }
            assert!(instance_count >= 4, "Expected real instances in template");

            // Switch Theme -> Light and Style -> Lyra on root screen frame
            let root_id = docs[1].pages[0].children[0].id.clone();
            let docs_ro = docs.clone();
            apply_collection_mode_to_node(
                &docs_ro,
                &mut docs[1],
                &root_id,
                SHADCN_THEME_COLLECTION_ID,
                SHADCN_THEME_LIGHT_MODE_ID,
                None,
            )
            .unwrap();
            let docs_ro = docs.clone();
            let lyra_mode = shadcn_style_values("Lyra").unwrap().mode_id;
            apply_collection_mode_to_node(
                &docs_ro,
                &mut docs[1],
                &root_id,
                SHADCN_STYLE_COLLECTION_ID,
                lyra_mode,
                None,
            )
            .unwrap();

            let root = find_node(&docs[1], &root_id).unwrap();
            assert_eq!(
                root.fills[0].color.as_ref().unwrap().to_hex(),
                "#FFFFFF"
            );
            assert_eq!(root.corner_radius, 0.0);

            // Find any text node with font/sans bound and verify JetBrains Mono
            fn has_jetbrains(node: &crate::figma::parser::FigNode) -> bool {
                if node
                    .text
                    .as_ref()
                    .is_some_and(|t| t.font_family == "JetBrains Mono")
                {
                    return true;
                }
                node.children.iter().any(has_jetbrains)
            }
            assert!(has_jetbrains(root), "Expected Lyra mode to apply JetBrains Mono");

            // Round-trip save & reparse both files
            let saved_screen = serialize_document_to_fig_bytes(
                &docs[1],
                None,
                &HashSet::new(),
                &HashSet::new(),
            )
            .unwrap();
            let (reparsed_screen, _) = parse_fig_bytes_with_archive(
                &saved_screen,
                None,
                "Telas.fig".into(),
                DocumentRole::Screen,
            )
            .unwrap();
            assert!(!reparsed_screen.pages[0].children.is_empty());
        }
    }
}
