//! Build every layer as an editor operation (or staged library instantiation) before touching the document.
//! This keeps the same geometry, token bindings, and DS conventions for standalone and batch creation.
use crate::code_connect::shadcn_match::normalize_shadcn_figma_name;
use crate::design_systems::DesignSystemProfile;
use crate::editor::components::{
    instantiate_symbol_in_doc, set_instance_property, switch_instance_variant,
};
use crate::editor::modes::apply_collection_mode_to_node;
use crate::editor::ops::{
    allocate_next_guid, apply_ops_to_document, find_node_mut, parse_hex_color, CreateNodeSpec,
    EditorOp,
};
use crate::figma::parser::{
    extract_variable_alias_guid, find_node, AutoLayout, DocumentRole, FigNode, Paint,
    ParsedFigDocument, RgbaColor, TextStyle,
};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub(crate) const MAX_ELEMENTS: usize = 128;
pub(crate) const MAX_DEPTH: usize = 6;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AutoLayoutInput {
    pub(crate) direction: Option<String>,
    pub(crate) mode: Option<String>,
    pub(crate) spacing: Option<f64>,
    pub(crate) padding: Option<f64>,
    pub(crate) padding_x: Option<f64>,
    pub(crate) padding_y: Option<f64>,
    pub(crate) padding_top: Option<f64>,
    pub(crate) padding_right: Option<f64>,
    pub(crate) padding_bottom: Option<f64>,
    pub(crate) padding_left: Option<f64>,
    pub(crate) primary_align: Option<String>,
    pub(crate) counter_align: Option<String>,
    pub(crate) primary_sizing: Option<String>,
    pub(crate) counter_sizing: Option<String>,
    pub(crate) wrap: Option<bool>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Layer {
    pub(crate) name: Option<String>,
    pub(crate) node_type: Option<String>,
    pub(crate) component_name: Option<String>,
    pub(crate) component_key: Option<String>,
    pub(crate) component_set_id: Option<String>,
    pub(crate) symbol_id: Option<String>,
    pub(crate) figma_name: Option<String>,
    pub(crate) label_text: Option<String>,
    #[serde(default)]
    pub(crate) variant_props: Option<HashMap<String, String>>,
    #[serde(default)]
    pub(crate) component_props: Option<HashMap<String, Value>>,
    pub(crate) x: Option<f64>,
    pub(crate) y: Option<f64>,
    pub(crate) width: Option<f64>,
    pub(crate) height: Option<f64>,
    pub(crate) corner_radius: Option<f64>,
    pub(crate) radius_token: Option<String>,
    pub(crate) fill_hex: Option<String>,
    pub(crate) fill_token: Option<String>,
    pub(crate) stroke_hex: Option<String>,
    pub(crate) stroke_token: Option<String>,
    pub(crate) stroke_weight: Option<f64>,
    pub(crate) text: Option<String>,
    pub(crate) text_token: Option<String>,
    pub(crate) font_size: Option<f64>,
    pub(crate) font_weight: Option<u32>,
    pub(crate) auto_layout_direction: Option<String>,
    pub(crate) spacing: Option<f64>,
    pub(crate) padding: Option<f64>,
    pub(crate) auto_layout: Option<AutoLayoutInput>,
    pub(crate) grid: Option<Box<crate::figma::grid::Grid>>,
    #[serde(default)]
    pub(crate) modes: Option<HashMap<String, String>>,
    #[serde(default)]
    pub(crate) elements: Option<Vec<Value>>,
    #[serde(default)]
    pub(crate) children: Option<Vec<Value>>,
}

impl Layer {
    pub(crate) fn parse(args: &Value) -> Result<Self, String> {
        let layer: Self = serde_json::from_value(args.clone()).map_err(|e| e.to_string())?;
        if layer.width.is_some_and(|n| !n.is_finite() || n < 1.)
            || layer.height.is_some_and(|n| !n.is_finite() || n < 1.)
            || layer
                .corner_radius
                .is_some_and(|n| !n.is_finite() || n < 0.)
            || layer.font_size.is_some_and(|n| !n.is_finite() || n <= 0.)
            || layer
                .stroke_weight
                .is_some_and(|n| !n.is_finite() || n < 0.)
        {
            return Err("Invalid dimensions, radius, strokeWeight or font size".into());
        }
        Ok(layer)
    }

    pub(crate) fn has_component_selector(&self) -> bool {
        self.component_name
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
            || self
                .component_key
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
            || self
                .component_set_id
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
            || self
                .symbol_id
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty())
    }

    fn nested_elements(&self) -> Option<&[Value]> {
        self.elements
            .as_deref()
            .or(self.children.as_deref())
    }

    pub(crate) fn component(
        self,
        parent: &str,
        ds: &DesignSystemProfile,
    ) -> Result<EditorOp, String> {
        let name = self
            .component_name
            .filter(|s| !s.trim().is_empty())
            .ok_or("componentName is required")?;
        let entry = self
            .figma_name
            .as_deref()
            .and_then(|figma| ds.code_connect.find_match(None, figma))
            .filter(|e| e.component_name.eq_ignore_ascii_case(&name))
            .or_else(|| {
                ds.code_connect
                    .entries
                    .iter()
                    .find(|e| e.component_name.eq_ignore_ascii_case(&name))
            });
        let figma_name = self
            .figma_name
            .or_else(|| entry.map(|e| e.figma_name_pattern.trim_end_matches('*').to_string()))
            .unwrap_or_else(|| name.clone());
        let primary = ds
            .reference_tokens
            .iter()
            .find(|t| t.token_type == "color" && t.value.eq_ignore_ascii_case(&ds.brand_color));
        Ok(EditorOp::InsertDsComponent {
            parent_id: parent.to_owned(),
            component_name: name,
            figma_name,
            component_key: self
                .component_key
                .or_else(|| entry.and_then(|e| e.figma_component_key.clone())),
            x: self.x.unwrap_or(24.),
            y: self.y.unwrap_or(24.),
            width: self.width,
            height: self.height,
            primary_hex: Some(ds.brand_color.clone()),
            label_text: self.label_text,
            token_name: primary.map(|t| t.name.clone()),
        })
    }

    pub(crate) fn shape(self, parent: &str, frame: bool) -> Result<EditorOp, String> {
        self.shape_with_context(parent, frame, &[], None, None)
    }

    pub(crate) fn shape_with_context(
        self,
        parent: &str,
        frame: bool,
        documents: &[ParsedFigDocument],
        ds: Option<&DesignSystemProfile>,
        modes: Option<&HashMap<String, String>>,
    ) -> Result<EditorOp, String> {
        let node_type = if frame {
            "FRAME".to_owned()
        } else {
            let kind = self
                .node_type
                .clone()
                .ok_or("nodeType is required")?
                .to_ascii_uppercase();
            if !matches!(
                kind.as_str(),
                "FRAME" | "RECTANGLE" | "ELLIPSE" | "LINE" | "TEXT"
            ) {
                return Err(format!("Unsupported nodeType '{kind}'"));
            }
            kind
        };
        let is_frame = node_type == "FRAME";

        let mut bound_variables: HashMap<String, String> = HashMap::new();

        let text = (node_type == "TEXT").then(|| {
            let font_size = self.font_size.unwrap_or(16.);
            let font_weight = self.font_weight.unwrap_or(500);
            TextStyle {
                characters: self.text.clone().unwrap_or_else(|| "Texto".into()),
                font_family: "Inter".into(),
                font_style: if font_weight >= 600 {
                    "SemiBold"
                } else {
                    "Regular"
                }
                .into(),
                font_weight,
                font_size,
                line_height: Some((font_size * 1.4).ceil()),
                line_height_ratio: None,
                letter_spacing: Some(0.),
                letter_spacing_ratio: None,
                text_align: "LEFT".into(),
                styled_segments: vec![],
                shared_style: None, auto_width: false, max_lines: None,
            }
        });

        let fill_token_ref = if node_type == "TEXT" {
            self.text_token.as_deref().or(self.fill_token.as_deref())
        } else {
            self.fill_token.as_deref()
        };

        let fills = if let Some(tok) = fill_token_ref.filter(|s| !s.trim().is_empty()) {
            let (canonical, resolved) = resolve_token_value(documents, ds, tok, modes);
            let color = resolved
                .as_ref()
                .and_then(|v| v.as_str())
                .and_then(parse_hex_color)
                .or_else(|| {
                    self.fill_hex
                        .as_deref()
                        .filter(|h| h.is_ascii())
                        .and_then(parse_hex_color)
                })
                .unwrap_or(RgbaColor {
                    r: 0.1,
                    g: 0.1,
                    b: 0.12,
                    a: 1.0,
                });
            bound_variables.insert("fill".into(), canonical.clone());
            Some(vec![Paint {
                paint_type: "SOLID".into(),
                visible: true,
                opacity: 1.,
                color: Some(color),
                image_hash: None,
                bound_variable: Some(canonical),
                gradient_stops: vec![],
                gradient_transform: None,
                image_scale_mode: None,
            }])
        } else if let Some(ref hex) = self.fill_hex {
            let color = hex
                .is_ascii()
                .then(|| parse_hex_color(hex))
                .flatten()
                .ok_or("Invalid fillHex")?;
            Some(vec![Paint {
                paint_type: "SOLID".into(),
                visible: true,
                opacity: 1.,
                color: Some(color),
                image_hash: None,
                bound_variable: None,
                gradient_stops: vec![],
                gradient_transform: None,
                image_scale_mode: None,
            }])
        } else {
            None
        };

        let (strokes, stroke_weight) = if let Some(tok) =
            self.stroke_token.as_deref().filter(|s| !s.trim().is_empty())
        {
            let (canonical, resolved) = resolve_token_value(documents, ds, tok, modes);
            let color = resolved
                .as_ref()
                .and_then(|v| v.as_str())
                .and_then(parse_hex_color)
                .or_else(|| {
                    self.stroke_hex
                        .as_deref()
                        .filter(|h| h.is_ascii())
                        .and_then(parse_hex_color)
                })
                .unwrap_or(RgbaColor {
                    r: 0.25,
                    g: 0.25,
                    b: 0.28,
                    a: 1.0,
                });
            bound_variables.insert("stroke".into(), canonical.clone());
            (
                Some(vec![Paint {
                    paint_type: "SOLID".into(),
                    visible: true,
                    opacity: 1.,
                    color: Some(color),
                    image_hash: None,
                    bound_variable: Some(canonical),
                    gradient_stops: vec![],
                    gradient_transform: None,
                    image_scale_mode: None,
                }]),
                Some(self.stroke_weight.unwrap_or(1.0)),
            )
        } else if let Some(ref hex) = self.stroke_hex {
            let color = hex
                .is_ascii()
                .then(|| parse_hex_color(hex))
                .flatten()
                .ok_or("Invalid strokeHex")?;
            (
                Some(vec![Paint {
                    paint_type: "SOLID".into(),
                    visible: true,
                    opacity: 1.,
                    color: Some(color),
                    image_hash: None,
                    bound_variable: None,
                    gradient_stops: vec![],
                    gradient_transform: None,
                    image_scale_mode: None,
                }]),
                Some(self.stroke_weight.unwrap_or(1.0)),
            )
        } else {
            (None, self.stroke_weight)
        };

        let mut corner_radius = self.corner_radius.unwrap_or(if is_frame { 12. } else { 8. });
        if let Some(tok) = self.radius_token.as_deref().filter(|s| !s.trim().is_empty()) {
            let (canonical, resolved) = resolve_token_value(documents, ds, tok, modes);
            if let Some(num) = resolved.as_ref().and_then(Value::as_f64) {
                corner_radius = num.max(0.0);
            }
            bound_variables.insert("cornerRadius".into(), canonical);
        }

        let auto_layout = if is_frame {
            build_auto_layout(&self)?
        } else {
            None
        };

        Ok(EditorOp::CreateNode {
            parent_id: parent.to_owned(),
            index: None,
            spec: CreateNodeSpec {
                name: self.name,
                node_type,
                x: self.x.unwrap_or(if is_frame { 0. } else { 24. }),
                y: self.y.unwrap_or(if is_frame { 0. } else { 24. }),
                width: self.width.unwrap_or(if is_frame { 360. } else { 200. }),
                height: self.height.unwrap_or(if is_frame {
                    200.
                } else if text.is_some() {
                    28.
                } else {
                    80.
                }),
                corner_radius,
                fills,
                strokes,
                stroke_weight,
                effects: None,
                auto_layout,
                text,
                clips_content: is_frame.then_some(true),
                grid: self.grid,
                live_control: None,
                layout_positioning: None,
                component_key: None,
                instance_ref: None,
                bound_variables: (!bound_variables.is_empty()).then_some(bound_variables),
            },
        })
    }
}

fn build_auto_layout(layer: &Layer) -> Result<Option<AutoLayout>, String> {
    if let Some(al) = &layer.auto_layout {
        let mode = al
            .direction
            .as_deref()
            .or(al.mode.as_deref())
            .or(layer.auto_layout_direction.as_deref())
            .unwrap_or("VERTICAL")
            .to_ascii_uppercase();
        if !matches!(mode.as_str(), "HORIZONTAL" | "VERTICAL" | "GRID") {
            return Err(format!("Unsupported autoLayout direction '{mode}'"));
        }
        let base = al.padding.or(layer.padding).unwrap_or(16.);
        let px = al.padding_x.unwrap_or(base);
        let py = al.padding_y.unwrap_or(base);
        let has_main_dim = if mode == "VERTICAL" {
            layer.height.is_some()
        } else {
            layer.width.is_some()
        };
        let primary_align = al
            .primary_align
            .as_deref()
            .unwrap_or("MIN")
            .to_ascii_uppercase();
        let counter_align = al
            .counter_align
            .as_deref()
            .unwrap_or("MIN")
            .to_ascii_uppercase();
        let primary_sizing = al
            .primary_sizing
            .as_deref()
            .unwrap_or(if has_main_dim { "FIXED" } else { "AUTO" })
            .to_ascii_uppercase();
        let counter_sizing = al
            .counter_sizing
            .as_deref()
            .unwrap_or("FIXED")
            .to_ascii_uppercase();
        return Ok(Some(AutoLayout {
            mode,
            spacing: al.spacing.or(layer.spacing).unwrap_or(12.).max(0.),
            padding_top: al.padding_top.unwrap_or(py).max(0.),
            padding_right: al.padding_right.unwrap_or(px).max(0.),
            padding_bottom: al.padding_bottom.unwrap_or(py).max(0.),
            padding_left: al.padding_left.unwrap_or(px).max(0.),
            primary_align,
            counter_align,
            primary_sizing,
            counter_sizing,
            wrap: al.wrap.unwrap_or(false),
        }));
    }
    if let Some(dir) = &layer.auto_layout_direction {
        let mode = dir.to_ascii_uppercase();
        if !matches!(mode.as_str(), "HORIZONTAL" | "VERTICAL" | "GRID") {
            return Err(format!("Unsupported autoLayoutDirection '{mode}'"));
        }
        let pad = layer.padding.unwrap_or(16.).max(0.);
        return Ok(Some(AutoLayout {
            mode,
            spacing: layer.spacing.unwrap_or(12.).max(0.),
            padding_top: pad,
            padding_right: pad,
            padding_bottom: pad,
            padding_left: pad,
            primary_align: "MIN".into(),
            counter_align: "MIN".into(),
            primary_sizing: "AUTO".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        }));
    }
    Ok(None)
}

fn resolve_token_value(
    documents: &[ParsedFigDocument],
    ds: Option<&DesignSystemProfile>,
    raw: &str,
    preferred_modes: Option<&HashMap<String, String>>,
) -> (String, Option<Value>) {
    let trimmed = raw.trim();
    let candidates: Vec<String> = if let Some(slug) = trimmed.strip_prefix("--") {
        if slug == "radius" {
            vec![
                trimmed.to_string(),
                "radius/control".into(),
                "radius/card".into(),
            ]
        } else {
            vec![trimmed.to_string(), format!("color/{slug}"), slug.to_string()]
        }
    } else {
        vec![trimmed.to_string()]
    };

    let ordered_docs = documents
        .iter()
        .filter(|d| d.role == DocumentRole::DesignSystem)
        .chain(
            documents
                .iter()
                .filter(|d| d.role != DocumentRole::DesignSystem),
        );

    for doc in ordered_docs {
        for cand in &candidates {
            if let Some(var) = doc
                .variables
                .iter()
                .find(|v| v.name.eq_ignore_ascii_case(cand) || v.id == *cand)
            {
                let resolved = resolve_variable_in_docs(documents, var, preferred_modes, 0);
                return (var.name.clone(), resolved);
            }
        }
    }

    if let Some(profile) = ds {
        for cand in &candidates {
            if let Some(tok) = profile.reference_tokens.iter().find(|t| {
                t.name.eq_ignore_ascii_case(cand) || t.css_var.eq_ignore_ascii_case(cand)
            }) {
                return (tok.name.clone(), Some(Value::String(tok.value.clone())));
            }
        }
    }

    (trimmed.to_string(), None)
}

fn resolve_variable_in_docs(
    documents: &[ParsedFigDocument],
    var: &crate::figma::parser::RawFigmaVariable,
    preferred_modes: Option<&HashMap<String, String>>,
    depth: usize,
) -> Option<Value> {
    if depth >= 8 {
        return None;
    }
    let col = documents
        .iter()
        .flat_map(|d| &d.variable_collections)
        .find(|c| {
            var.collection_id == c.id
                || var.collection_id.eq_ignore_ascii_case(&c.name)
                || var.collection_name.eq_ignore_ascii_case(&c.name)
        });

    let preferred_mode_id = col.and_then(|c| {
        preferred_modes.and_then(|pm| {
            pm.iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(&c.name) || *k == &c.id)
                .and_then(|(_, mv)| {
                    c.modes
                        .iter()
                        .find(|m| m.mode_id == *mv || m.name.eq_ignore_ascii_case(mv))
                        .map(|m| m.mode_id.clone())
                })
        })
    });

    let chosen = preferred_mode_id
        .as_deref()
        .and_then(|mid| var.mode_values.get(mid))
        .or_else(|| col.and_then(|c| var.mode_values.get(&c.default_mode_id)))
        .or_else(|| var.mode_values.values().next())
        .or(Some(&var.value))?;

    if let Some(alias_id) = extract_variable_alias_guid(chosen) {
        if let Some(target_var) = documents
            .iter()
            .flat_map(|d| &d.variables)
            .find(|v| v.id == alias_id || v.name.eq_ignore_ascii_case(&alias_id))
        {
            return resolve_variable_in_docs(documents, target_var, preferred_modes, depth + 1);
        }
    }
    Some(chosen.clone())
}

fn pick_variant_symbol(
    set: &FigNode,
    variant_props: Option<&HashMap<String, String>>,
) -> Option<FigNode> {
    let symbols: Vec<&FigNode> = set
        .children
        .iter()
        .filter(|c| c.node_type == "SYMBOL")
        .collect();
    if symbols.is_empty() {
        return None;
    }
    let Some(props) = variant_props.filter(|p| !p.is_empty()) else {
        return Some(symbols[0].clone());
    };
    symbols
        .into_iter()
        .max_by_key(|sym| {
            props
                .iter()
                .filter(|(k, v)| {
                    sym.variant_properties.iter().any(|(sk, sv)| {
                        sk.eq_ignore_ascii_case(k) && sv.eq_ignore_ascii_case(v)
                    })
                })
                .count()
        })
        .cloned()
}

/// Locate a real `SYMBOL` (standalone or inside a `ComponentSet`) across open documents,
/// preferring `DocumentRole::DesignSystem` libraries.
pub(crate) fn find_library_symbol(
    documents: &[ParsedFigDocument],
    ds: &DesignSystemProfile,
    component_set_id: Option<&str>,
    symbol_id: Option<&str>,
    component_key: Option<&str>,
    component_name: Option<&str>,
    variant_props: Option<&HashMap<String, String>>,
) -> Option<(String, FigNode)> {
    let ordered_docs: Vec<&ParsedFigDocument> = documents
        .iter()
        .filter(|d| d.role == DocumentRole::DesignSystem)
        .chain(
            documents
                .iter()
                .filter(|d| d.role != DocumentRole::DesignSystem),
        )
        .collect();

    fn walk_find<F>(node: &FigNode, pred: &F) -> Option<FigNode>
    where
        F: Fn(&FigNode) -> Option<FigNode>,
    {
        if let Some(hit) = pred(node) {
            return Some(hit);
        }
        for c in &node.children {
            if let Some(hit) = walk_find(c, pred) {
                return Some(hit);
            }
        }
        None
    }

    // 1. Direct symbolId
    if let Some(sid) = symbol_id.filter(|s| !s.trim().is_empty()) {
        for doc in &ordered_docs {
            for root in doc.pages.iter().chain(&doc.internal_sets) {
                if let Some(sym) = walk_find(root, &|n| {
                    (n.node_type == "SYMBOL" && n.id == sid).then(|| n.clone())
                }) {
                    return Some((doc.id.clone(), sym));
                }
            }
        }
    }

    // 2. Direct componentSetId
    if let Some(set_id) = component_set_id.filter(|s| !s.trim().is_empty()) {
        for doc in &ordered_docs {
            for root in doc.pages.iter().chain(&doc.internal_sets) {
                if let Some(sym) = walk_find(root, &|n| {
                    if n.is_component_set && n.id == set_id {
                        pick_variant_symbol(n, variant_props)
                    } else {
                        None
                    }
                }) {
                    return Some((doc.id.clone(), sym));
                }
            }
        }
    }

    // 3. Direct componentKey (exact SYMBOL, exact ComponentSet, or base-key prefix)
    if let Some(key) = component_key.filter(|s| !s.trim().is_empty()) {
        let prefix = format!("{key}/");
        for doc in &ordered_docs {
            for root in doc.pages.iter().chain(&doc.internal_sets) {
                if let Some(sym) = walk_find(root, &|n| {
                    if n.is_component_set
                        && (n.component_key.as_deref() == Some(key)
                            || n.children.iter().any(|c| {
                                c.component_key.as_deref() == Some(key)
                                    || c.component_key
                                        .as_deref()
                                        .is_some_and(|ck| ck.starts_with(&prefix))
                            }))
                    {
                        pick_variant_symbol(n, variant_props)
                    } else if n.node_type == "SYMBOL" && n.component_key.as_deref() == Some(key) {
                        Some(n.clone())
                    } else {
                        None
                    }
                }) {
                    return Some((doc.id.clone(), sym));
                }
            }
        }
    }

    // 4. componentName (exact ComponentSet name, Code Connect key bridge, normalized shadcn name, or standalone SYMBOL)
    if let Some(name) = component_name.filter(|s| !s.trim().is_empty()) {
        let cc_key = ds
            .code_connect
            .entries
            .iter()
            .find(|e| e.component_name.eq_ignore_ascii_case(name))
            .and_then(|e| e.figma_component_key.as_deref());
        let cc_prefix = cc_key.map(|k| format!("{k}/"));
        let norm_query = normalize_shadcn_figma_name(name);

        // Prefer ComponentSet matches first
        for doc in &ordered_docs {
            for root in doc.pages.iter().chain(&doc.internal_sets) {
                if let Some(sym) = walk_find(root, &|n| {
                    if !n.is_component_set {
                        return None;
                    }
                    let matched = n.name.eq_ignore_ascii_case(name)
                        || cc_key.is_some_and(|k| n.component_key.as_deref() == Some(k))
                        || cc_prefix.as_deref().is_some_and(|p| {
                            n.children.iter().any(|c| {
                                c.component_key
                                    .as_deref()
                                    .is_some_and(|ck| ck.starts_with(p))
                            })
                        })
                        || norm_query.as_deref().is_some_and(|nq| {
                            normalize_shadcn_figma_name(&n.name).as_deref() == Some(nq)
                        });
                    if matched {
                        pick_variant_symbol(n, variant_props)
                    } else {
                        None
                    }
                }) {
                    return Some((doc.id.clone(), sym));
                }
            }
        }
        // Fallback: standalone SYMBOL by name
        for doc in &ordered_docs {
            for root in doc.pages.iter().chain(&doc.internal_sets) {
                if let Some(sym) = walk_find(root, &|n| {
                    if n.node_type == "SYMBOL" && n.name.eq_ignore_ascii_case(name) {
                        Some(n.clone())
                    } else {
                        None
                    }
                }) {
                    return Some((doc.id.clone(), sym));
                }
            }
        }
    }

    None
}

struct ParsedElementTree {
    layer: Layer,
    children: Vec<ParsedElementTree>,
}

fn validate_and_parse_elements(
    raw_elements: &[Value],
    depth: usize,
    total: &mut usize,
) -> Result<Vec<ParsedElementTree>, String> {
    if depth > MAX_DEPTH {
        return Err(format!("Maximum nesting depth of {MAX_DEPTH} exceeded"));
    }
    let mut parsed = Vec::with_capacity(raw_elements.len());
    for (index, item) in raw_elements.iter().enumerate() {
        *total += 1;
        if *total > MAX_ELEMENTS {
            return Err(format!("Expected at most {MAX_ELEMENTS} total elements"));
        }
        let layer = Layer::parse(item).map_err(|e| format!("elements[{index}]: {e}"))?;
        let has_comp = layer.has_component_selector();
        let has_type = layer.node_type.is_some();
        match (has_comp, has_type) {
            (true, false) => {
                if layer.nested_elements().is_some_and(|c| !c.is_empty()) {
                    return Err(format!(
                        "elements[{index}]: component instances cannot contain nested elements"
                    ));
                }
                parsed.push(ParsedElementTree {
                    layer,
                    children: vec![],
                });
            }
            (false, true) => {
                let kind = layer
                    .node_type
                    .as_deref()
                    .unwrap_or("")
                    .to_ascii_uppercase();
                if !matches!(
                    kind.as_str(),
                    "FRAME" | "RECTANGLE" | "ELLIPSE" | "LINE" | "TEXT"
                ) {
                    return Err(format!("elements[{index}]: Unsupported nodeType '{kind}'"));
                }
                if let Some(ref hex) = layer.fill_hex {
                    if !hex.is_ascii() || parse_hex_color(hex).is_none() {
                        return Err(format!("elements[{index}]: Invalid fillHex"));
                    }
                }
                if let Some(ref hex) = layer.stroke_hex {
                    if !hex.is_ascii() || parse_hex_color(hex).is_none() {
                        return Err(format!("elements[{index}]: Invalid strokeHex"));
                    }
                }
                let _ = build_auto_layout(&layer)
                    .map_err(|e| format!("elements[{index}]: {e}"))?;
                let nested = layer.nested_elements().unwrap_or(&[]);
                if !nested.is_empty() && kind != "FRAME" {
                    return Err(format!(
                        "elements[{index}]: Only FRAME nodes may contain nested elements"
                    ));
                }
                let children = if !nested.is_empty() {
                    validate_and_parse_elements(nested, depth + 1, total)
                        .map_err(|e| format!("elements[{index}].{e}"))?
                } else {
                    vec![]
                };
                parsed.push(ParsedElementTree { layer, children });
            }
            _ => {
                return Err(format!(
                    "elements[{index}]: Provide either nodeType or a component selector (componentName/componentKey/componentSetId/symbolId)"
                ));
            }
        }
    }
    Ok(parsed)
}

fn collect_subtree_ids(node: &FigNode, out: &mut Vec<String>) {
    out.push(node.id.clone());
    for c in &node.children {
        collect_subtree_ids(c, out);
    }
}

fn apply_instance_props_and_overrides(
    staged_docs: &mut [ParsedFigDocument],
    doc_idx: usize,
    inst_id: &str,
    layer: &Layer,
) -> Result<(), String> {
    if let Some(node) = find_node_mut(&mut staged_docs[doc_idx], inst_id) {
        if let Some(ref custom_name) = layer.name.as_deref().filter(|s| !s.trim().is_empty()) {
            node.name = (*custom_name).to_string();
        }
        if let Some(w) = layer.width {
            node.width = w;
        }
        if let Some(h) = layer.height {
            node.height = h;
        }
    }

    if let Some(ref vp) = layer.variant_props {
        if !vp.is_empty() {
            // Check if the chosen symbol already matches every requested variant property;
            // if not, switch_instance_variant handles partial or exact variant updates.
            let needs_switch = find_node(&staged_docs[doc_idx], inst_id).is_some_and(|n| {
                vp.iter().any(|(k, v)| {
                    !n.variant_properties
                        .get(k)
                        .is_some_and(|cur| cur.eq_ignore_ascii_case(v))
                })
            });
            if needs_switch {
                let _ = switch_instance_variant(staged_docs, doc_idx, inst_id, vp);
            }
        }
    }

    if let Some(ref props) = layer.component_props {
        let mut ordered: Vec<(&String, &Value)> = props.iter().collect();
        ordered.sort_by(|a, b| a.0.cmp(b.0));
        for (k, v) in ordered {
            set_instance_property(staged_docs, doc_idx, inst_id, k, v.clone())
                .map_err(|e| format!("componentProps['{k}']: {e}"))?;
        }
    }

    if let Some(ref label) = layer.label_text {
        let already_set = layer
            .component_props
            .as_ref()
            .is_some_and(|m| m.keys().any(|k| k.eq_ignore_ascii_case("label")));
        if !already_set {
            let _ = set_instance_property(
                staged_docs,
                doc_idx,
                inst_id,
                "label",
                Value::String(label.clone()),
            );
            // Also ensure first TEXT child updates if component had no `label` prop def
            if let Some(inst) = find_node_mut(&mut staged_docs[doc_idx], inst_id) {
                fn has_text(node: &FigNode, target: &str) -> bool {
                    node.text.as_ref().is_some_and(|t| t.characters == target)
                        || node.children.iter().any(|c| has_text(c, target))
                }
                if !has_text(inst, label) {
                    fn set_first_text(node: &mut FigNode, target: &str) -> bool {
                        if let Some(ref mut ts) = node.text {
                            ts.characters = target.to_string();
                            return true;
                        }
                        for c in &mut node.children {
                            if set_first_text(c, target) {
                                return true;
                            }
                        }
                        false
                    }
                    set_first_text(inst, label);
                }
            }
        }
    }
    Ok(())
}

fn materialize_elements(
    staged_docs: &mut [ParsedFigDocument],
    doc_idx: usize,
    parent_id: &str,
    ds: &DesignSystemProfile,
    modes: Option<&HashMap<String, String>>,
    trees: Vec<ParsedElementTree>,
    created_ids: &mut Vec<String>,
) -> Result<(), String> {
    for tree in trees {
        let ParsedElementTree { layer, children } = tree;
        if layer.has_component_selector() {
            let found = find_library_symbol(
                staged_docs,
                ds,
                layer.component_set_id.as_deref(),
                layer.symbol_id.as_deref(),
                layer.component_key.as_deref(),
                layer.component_name.as_deref(),
                layer.variant_props.as_ref(),
            );
            if let Some((source_doc_id, symbol)) = found {
                let inst_id = instantiate_symbol_in_doc(
                    &mut staged_docs[doc_idx],
                    parent_id,
                    &symbol,
                    &source_doc_id,
                    layer.x.unwrap_or(0.0),
                    layer.y.unwrap_or(0.0),
                )
                .map_err(|e| e.to_string())?;
                apply_instance_props_and_overrides(staged_docs, doc_idx, &inst_id, &layer)?;
                if let Some(inst) = find_node(&staged_docs[doc_idx], &inst_id) {
                    collect_subtree_ids(inst, created_ids);
                }
            } else {
                let op = layer.component(parent_id, ds)?;
                let outcome = apply_ops_to_document(&mut staged_docs[doc_idx], &[op])
                    .map_err(|e| e.to_string())?;
                created_ids.extend(outcome.created_node_ids);
            }
        } else {
            let is_frame = layer
                .node_type
                .as_deref()
                .is_some_and(|t| t.eq_ignore_ascii_case("FRAME"));
            let op = layer.shape_with_context(parent_id, is_frame, staged_docs, Some(ds), modes)?;
            let outcome = apply_ops_to_document(&mut staged_docs[doc_idx], &[op])
                .map_err(|e| e.to_string())?;
            let node_id = outcome
                .created_node_ids
                .first()
                .cloned()
                .ok_or("Failed to create element node")?;
            created_ids.extend(outcome.created_node_ids);
            if !children.is_empty() {
                materialize_elements(
                    staged_docs,
                    doc_idx,
                    &node_id,
                    ds,
                    modes,
                    children,
                    created_ids,
                )?;
            }
        }
    }
    Ok(())
}

/// Stage a complete `compose_frame` (recursive Auto Layout frames, semantic tokens, real library
/// instances with variant/component props, and multi-collection modes) against a cloned document
/// so errors never leave partial mutations behind.
pub(crate) fn compose_frame_staged(
    documents: &[ParsedFigDocument],
    doc_idx: usize,
    parent_id: &str,
    ds: &DesignSystemProfile,
    args: &Value,
) -> Result<(String, Vec<String>, ParsedFigDocument), String> {
    let mut root = Layer::parse(args)?;
    let _name = root
        .name
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or("name is required")?;
    if root.width.is_none() || root.height.is_none() {
        return Err("width and height are required".into());
    }
    let raw_elements = args["elements"].as_array().ok_or("elements is required")?;
    if raw_elements.is_empty() {
        return Err(format!("Expected 1 to {MAX_ELEMENTS} elements"));
    }
    let mut total_count = 0usize;
    let parsed_children = validate_and_parse_elements(raw_elements, 1, &mut total_count)?;
    let _ = build_auto_layout(&root)?;

    let parent = find_node(&documents[doc_idx], parent_id).ok_or("Parent not found")?;
    let right = parent
        .children
        .iter()
        .map(|n| n.x + n.width)
        .reduce(f64::max);
    root.x.get_or_insert(right.map_or(0., |value| value + 64.));
    root.y.get_or_insert(0.);
    root.corner_radius.get_or_insert(0.);

    let modes = root.modes.clone();
    let mut staged_docs = documents.to_vec();
    let root_op = root.shape_with_context(
        parent_id,
        true,
        &staged_docs,
        Some(ds),
        modes.as_ref(),
    )?;
    let root_outcome = apply_ops_to_document(&mut staged_docs[doc_idx], &[root_op])
        .map_err(|e| e.to_string())?;
    let frame_id = root_outcome
        .created_node_ids
        .first()
        .cloned()
        .ok_or("Failed to create root frame")?;

    let mut created_ids = root_outcome.created_node_ids;
    materialize_elements(
        &mut staged_docs,
        doc_idx,
        &frame_id,
        ds,
        modes.as_ref(),
        parsed_children,
        &mut created_ids,
    )?;

    if let Some(ref mode_map) = modes {
        let mut ordered_modes: Vec<(&String, &String)> = mode_map.iter().collect();
        ordered_modes.sort_by(|a, b| a.0.cmp(b.0));
        for (col, mode) in ordered_modes {
            let docs_ro = staged_docs.clone();
            let touched = apply_collection_mode_to_node(
                &docs_ro,
                &mut staged_docs[doc_idx],
                &frame_id,
                col,
                mode,
                Some(ds),
            )
            .map_err(|e| e.to_string())?;
            created_ids.extend(touched);
        }
    }

    crate::editor::layout::recompute_document_layouts(&mut staged_docs[doc_idx]);
    // Deduplicate mutated/created node ids preserving order
    let mut seen = HashSet::new();
    created_ids.retain(|id| seen.insert(id.clone()));

    Ok((frame_id, created_ids, staged_docs.remove(doc_idx)))
}

/// Stage a real library `INSTANCE` creation (`instantiate_component` MCP tool).
pub(crate) fn instantiate_component_staged(
    documents: &[ParsedFigDocument],
    doc_idx: usize,
    parent_id: &str,
    ds: &DesignSystemProfile,
    args: &Value,
) -> Result<(String, Vec<String>, ParsedFigDocument), String> {
    let layer = Layer::parse(args)?;
    if !layer.has_component_selector() {
        return Err(
            "Provide at least one of componentSetId, symbolId, componentKey, or componentName"
                .into(),
        );
    }
    let (source_doc_id, symbol) = find_library_symbol(
        documents,
        ds,
        layer.component_set_id.as_deref(),
        layer.symbol_id.as_deref(),
        layer.component_key.as_deref(),
        layer.component_name.as_deref(),
        layer.variant_props.as_ref(),
    )
    .ok_or("No matching Component Set or SYMBOL found in open documents")?;

    let mut staged_docs = documents.to_vec();
    let inst_id = instantiate_symbol_in_doc(
        &mut staged_docs[doc_idx],
        parent_id,
        &symbol,
        &source_doc_id,
        layer.x.unwrap_or(0.0),
        layer.y.unwrap_or(0.0),
    )
    .map_err(|e| e.to_string())?;
    apply_instance_props_and_overrides(&mut staged_docs, doc_idx, &inst_id, &layer)?;
    crate::editor::layout::recompute_document_layouts(&mut staged_docs[doc_idx]);

    let mut created_ids = Vec::new();
    if let Some(inst) = find_node(&staged_docs[doc_idx], &inst_id) {
        collect_subtree_ids(inst, &mut created_ids);
    }
    Ok((inst_id, created_ids, staged_docs.remove(doc_idx)))
}

pub(crate) fn frame_ops(
    doc: &ParsedFigDocument,
    parent: &FigNode,
    ds: &DesignSystemProfile,
    mut layer: Layer,
    args: &Value,
) -> Result<(String, Vec<EditorOp>), String> {
    let mut ops = Vec::new();
    let parent_id = parent.id.as_str();
    if layer.width.is_none() || layer.height.is_none() {
        return Err("width and height are required".into());
    }
    let elements = args["elements"].as_array().ok_or("elements is required")?;
    if !(1..=MAX_ELEMENTS).contains(&elements.len()) {
        return Err(format!("Expected 1 to {MAX_ELEMENTS} elements"));
    }
    let right = parent
        .children
        .iter()
        .map(|n| n.x + n.width)
        .reduce(f64::max);
    layer.x.get_or_insert(right.map_or(0., |value| value + 64.));
    layer.y.get_or_insert(0.);
    layer.corner_radius.get_or_insert(0.);
    // CreateNode reserves this ID first when applying the batch.
    let id = allocate_next_guid(doc);
    ops.push(layer.shape(parent_id, true)?);
    for (index, elem) in elements.iter().enumerate() {
        let child = Layer::parse(elem)?;
        let op = match (child.component_name.is_some(), child.node_type.is_some()) {
            (true, false) => child.component(&id, ds),
            (false, true) => child.shape(&id, false),
            _ => Err("Provide either nodeType or componentName".into()),
        }
        .map_err(|e| format!("elements[{index}]: {e}"))?;
        ops.push(op);
    }
    Ok((id, ops))
}
