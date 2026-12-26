//! Component Sets (Variants), Master Components (`SYMBOL`), and Live Instance Reconciliation (M6).
//!
//! Enables Figma-style component authoring & variant switching:
//! - Promote any Frame to a Master Component (`SYMBOL`)
//! - Group variants into a purple-dashed Component Set (`is_component_set: true`)
//! - Add new variants (`variant=Secondary`, `size=lg`, etc.)
//! - Switch an Instance's variant while preserving user text/content overrides
//! - Reconcile Master `SYMBOL` edits live across all linked `INSTANCE`s (including cross-file DS -> Screen!)

use crate::editor::ops::{
    allocate_next_guid, find_node_mut, next_local_counter_pub, parse_hex_color, ApplyOpsOutcome,
    reassign_guids_recursive_pub,
};
use crate::error::{AppError, AppResult};
use crate::figma::prototype;
use crate::figma::parser::{
    AutoLayout, ComponentCatalogEntry, ComponentPropDef, FigNode, InstanceRef, Paint,
    ParsedFigDocument, RgbaColor,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentSetInfo {
    pub set_id: String,
    pub set_name: String,
    pub doc_id: String,
    /// Name of its page, which tells sets of the same name apart. `None` in the hidden library of the file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,
    pub properties: HashMap<String, Vec<String>>,
    #[serde(default)]
    pub prop_defs: Vec<ComponentPropDef>,
    pub variants: Vec<VariantOptionSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VariantOptionSummary {
    pub symbol_id: String,
    pub name: String,
    pub component_key: Option<String>,
    pub properties: HashMap<String, String>,
}

/// Convert a node (typically a `FRAME`) into a Master Component (`SYMBOL`) and register it in `doc.components`.
pub fn convert_node_to_component(
    doc: &mut ParsedFigDocument,
    node_id: &str,
    custom_name: Option<&str>,
) -> AppResult<String> {
    let doc_id = doc.id.clone();
    let doc_name = doc.name.clone();
    let target = find_node_mut(doc, node_id)
        .ok_or_else(|| AppError::NotFound(format!("Node '{}' not found", node_id)))?;

    if let Some(n) = custom_name {
        if !n.trim().is_empty() {
            target.name = n.trim().to_string();
        }
    }
    target.node_type = "SYMBOL".into();
    target.instance_ref = None;
    let ckey = target.component_key.clone().unwrap_or_else(|| {
        let slug: String = target
            .name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect();
        format!("figmify:{}:{}", slug.trim_matches('-'), target.id)
    });
    target.component_key = Some(ckey.clone());

    let entry = ComponentCatalogEntry {
        doc_id,
        doc_name,
        node_id: target.id.clone(),
        name: target.name.clone(),
        component_key: Some(ckey),
        is_component_set: false,
        width: target.width,
        height: target.height,
        description: Some("Created in Figmify".into()),
        variant_properties: target.variant_properties.keys().cloned().collect(),
    };
    upsert_catalog_entry(doc, entry);
    Ok(node_id.to_string())
}

/// Wrap a node (or convert a Frame) into a Component Set with 2 starter variants (`variant=Primary` + `variant=Secondary`).
pub fn create_component_set_from_node(
    doc: &mut ParsedFigDocument,
    node_id: &str,
    set_name: Option<&str>,
) -> AppResult<String> {
    // Allocate fresh GUIDs BEFORE extracting `base_node` so `set_id` never collides with `base_node.id`!
    let set_id = allocate_next_guid(doc);
    let mut next_local = next_local_counter_pub(doc) + 2;

    let Some((parent_id, idx, mut base_node)) = extract_with_parent(doc, node_id) else {
        return Err(AppError::NotFound(format!("Node '{}' not found", node_id)));
    };

    let clean_name = set_name
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| base_node.name.clone());

    // Variant 1: Primary
    base_node.node_type = "SYMBOL".into();
    base_node.instance_ref = None;
    base_node.name = "variant=Primary, size=md".into();
    base_node.component_key = Some(format!("figmify:{}:primary", slugify(&clean_name)));
    base_node.variant_properties = HashMap::from([
        ("variant".into(), "Primary".into()),
        ("size".into(), "md".into()),
    ]);
    base_node.x = 20.0;
    base_node.y = 20.0;

    // Variant 2: Secondary (cloned from Variant 1 with secondary styling)
    let mut variant2 = base_node.clone();
    reassign_guids_recursive_pub(&mut variant2, &mut next_local);
    variant2.name = "variant=Secondary, size=md".into();
    variant2.component_key = Some(format!("figmify:{}:secondary", slugify(&clean_name)));
    variant2.variant_properties = HashMap::from([
        ("variant".into(), "Secondary".into()),
        ("size".into(), "md".into()),
    ]);
    let v2_props = variant2.variant_properties.clone();
    apply_variant_visual_hint(&mut variant2, &v2_props);

    let set_w = (base_node.width * 2.0 + 60.0).max(240.0);
    let set_h = (base_node.height + 40.0).max(88.0);
    let set_x = base_node.x;
    let set_y = base_node.y;

    let set_node = FigNode::new(crate::figma::parser::Layer {
        id: set_id.clone(),
        doc_id: doc.id.clone(),
        name: clean_name.clone(),
        node_type: "FRAME".into(),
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
        x: set_x,
        y: set_y,
        width: set_w,
        height: set_h,
        corner_radius: 12.0,
        corner_radii: None,
        fills: vec![Paint {
            paint_type: "SOLID".into(),
            visible: true,
            opacity: 1.0,
            color: Some(RgbaColor {
                r: 0.59,
                g: 0.28,
                b: 1.0,
                a: 0.06,
            }),
            image_hash: None,
            bound_variable: None,
            gradient_stops: vec![],
            gradient_transform: None,
            image_scale_mode: None,
        }],
        strokes: vec![],
        stroke_weight: 0.0,
        effects: vec![],
        auto_layout: Some(AutoLayout {
            mode: "HORIZONTAL".into(),
            spacing: 20.0,
            padding_top: 20.0,
            padding_right: 20.0,
            padding_bottom: 20.0,
            padding_left: 20.0,
            primary_align: "MIN".into(),
            counter_align: "CENTER".into(),
            primary_sizing: "AUTO".into(),
            counter_sizing: "AUTO".into(),
            wrap: true,
        }),
        text: None,
        component_key: Some(format!("figmify:set:{}", slugify(&clean_name))),
        is_component_set: true,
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
        children: vec![base_node.clone(), variant2.clone()],
    });

    insert_at_parent(doc, &parent_id, idx, set_node)?;
    refresh_document_component_catalog(doc);
    Ok(set_id)
}

/// Add a new variant `SYMBOL` inside an existing Component Set.
pub fn add_variant_to_component_set(
    doc: &mut ParsedFigDocument,
    set_id: &str,
    variant_props: HashMap<String, String>,
) -> AppResult<String> {
    let mut next_local = next_local_counter_pub(doc);
    let set_node = find_node_mut(doc, set_id)
        .ok_or_else(|| AppError::NotFound(format!("Component Set '{}' not found", set_id)))?;
    if !set_node.is_component_set {
        return Err(AppError::InvalidInput(
            "Target node is not a Component Set".into(),
        ));
    }

    let base = set_node
        .children
        .first()
        .cloned()
        .ok_or_else(|| AppError::InvalidInput("Component Set has no base variant".into()))?;

    let mut next_var = base;
    reassign_guids_recursive_pub(&mut next_var, &mut next_local);
    next_var.node_type = "SYMBOL".into();

    let mut merged = next_var.variant_properties.clone();
    for (k, v) in variant_props {
        if !k.trim().is_empty() && !v.trim().is_empty() {
            merged.insert(k.trim().to_string(), v.trim().to_string());
        }
    }
    if merged.is_empty() {
        merged.insert(
            "variant".into(),
            format!("Variant {}", set_node.children.len() + 1),
        );
    }

    let mut pairs: Vec<(String, String)> = merged.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    let formatted_name = pairs
        .iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect::<Vec<_>>()
        .join(", ");

    next_var.name = formatted_name.clone();
    next_var.component_key = Some(format!(
        "figmify:{}:{}",
        slugify(&set_node.name),
        slugify(&formatted_name)
    ));
    next_var.variant_properties = merged.clone();
    apply_variant_visual_hint(&mut next_var, &merged);

    let new_id = next_var.id.clone();
    set_node.children.push(next_var);
    refresh_document_component_catalog(doc);
    Ok(new_id)
}

fn set_of(doc: &ParsedFigDocument, variant: &str) -> Option<String> {
    fn find(node: &FigNode, variant: &str) -> Option<String> {
        if node.is_component_set && node.children.iter().any(|child| child.id == variant) {
            return Some(node.name.clone());
        }
        node.children.iter().find_map(|child| find(child, variant))
    }
    doc.pages.iter().chain(&doc.internal_sets).find_map(|root| find(root, variant))
}

/// Instantiate a Master `SYMBOL` (or first variant of a Component Set) as a live `INSTANCE`.
pub fn instantiate_symbol_in_doc(
    doc: &mut ParsedFigDocument,
    parent_id: &str,
    symbol: &FigNode,
    source_doc_id: &str,
    x: f64,
    y: f64,
) -> AppResult<String> {
    let mut next_local = next_local_counter_pub(doc);
    let actual_sym = if symbol.is_component_set {
        symbol.children.first().unwrap_or(symbol)
    } else {
        symbol
    };

    let mut inst = actual_sym.clone();
    prototype::set_inherited(&mut inst, true);
    reassign_guids_recursive_pub(&mut inst, &mut next_local);
    assign_document(&mut inst, &doc.id);
    retarget_nested_instances(&mut inst, &doc.id, source_doc_id);
    inst.node_type = "INSTANCE".into();
    inst.x = x;
    inst.y = y;
    inst.is_component_set = false;
    inst.instance_ref = Some(InstanceRef {
        symbol_id: Some(actual_sym.id.clone()),
        component_key: actual_sym.component_key.clone(),
        component_name: Some(actual_sym.name.clone()),
        set_name: symbol.is_component_set.then(|| symbol.name.clone()).or_else(|| set_of(doc, &actual_sym.id)),
        resolution: if source_doc_id == doc.id {
            "local".into()
        } else {
            "cross_file_ds".into()
        },
        source_doc_id: Some(source_doc_id.to_string()),
        overrides: extract_text_overrides(&inst),
        component_prop_values: HashMap::new(),
    });

    let inst_id = inst.id.clone();
    let parent = find_node_mut(doc, parent_id)
        .ok_or_else(|| AppError::NotFound(format!("Parent '{}' not found", parent_id)))?;
    parent.children.push(inst);
    Ok(inst_id)
}

/// Switch an `INSTANCE` to another variant `SYMBOL` from the same Component Set,
/// preserving user overrides (such as custom button label text) and native component
/// properties (`BOOLEAN`, `TEXT`, `INSTANCE_SWAP`) and canvas coordinates!
pub fn switch_instance_variant(
    documents: &mut [ParsedFigDocument],
    doc_idx: usize,
    node_id: &str,
    target_props: &HashMap<String, String>,
) -> AppResult<()> {
    // 1. Inspect current instance's overrides, component properties, geometry, and linked symbol
    let (saved_x, saved_y, saved_lp, saved_overrides, saved_comp_props, saved_set, current_sym_id, current_key) = {
        let doc = &documents[doc_idx];
        let inst = crate::figma::parser::find_node(doc, node_id)
            .ok_or_else(|| AppError::NotFound(format!("Instance '{}' not found", node_id)))?;
        let mut overrides = inst
            .instance_ref
            .as_ref()
            .map(|r| r.overrides.clone())
            .unwrap_or_default();
        // Capture any live inline text edits from the instance's children too
        for (k, v) in extract_text_overrides(inst) {
            overrides.insert(k, v);
        }
        let comp_props = inst
            .instance_ref
            .as_ref()
            .map(|r| r.component_prop_values.clone())
            .unwrap_or_default();
        (
            inst.x,
            inst.y,
            inst.layout_positioning.clone(),
            overrides,
            comp_props,
            inst.instance_ref.as_ref().and_then(|r| r.set_name.clone()),
            inst.instance_ref.as_ref().and_then(|r| r.symbol_id.clone()),
            inst.component_key
                .clone()
                .or_else(|| inst.instance_ref.as_ref().and_then(|r| r.component_key.clone())),
        )
    };

    // 2. Locate the Component Set containing this symbol across all loaded documents
    let matched_variant = find_matching_variant_across_docs(
        documents,
        doc_idx,
        current_sym_id.as_deref(),
        current_key.as_deref(),
        target_props,
    )
    .ok_or_else(|| {
        AppError::NotFound("No matching variant found in Component Set for this instance".into())
    })?;

    let (source_doc_id, variant_sym) = matched_variant;
    let previous_radius = documents.iter()
        .find(|doc| doc.id == source_doc_id)
        .and_then(|doc| crate::figma::parser::find_node(doc, current_sym_id.as_deref()?)
            .or_else(|| doc.internal_sets.iter().flat_map(|set| &set.children)
                .find(|n| Some(n.id.as_str()) == current_sym_id.as_deref())))
        .filter(|master| master.component_key == current_key)
        .map(|master| master.corner_radius);
    let doc = &mut documents[doc_idx];
    let mut next_local = next_local_counter_pub(doc);

    let mut swapped = variant_sym.clone();
    prototype::set_inherited(&mut swapped, true);
    reassign_guids_recursive_pub(&mut swapped, &mut next_local);
    swapped.id = node_id.to_string();
    assign_document(&mut swapped, &doc.id);
    retarget_nested_instances(&mut swapped, &doc.id, &source_doc_id);
    swapped.node_type = "INSTANCE".into();
    swapped.x = saved_x;
    swapped.y = saved_y;
    swapped.layout_positioning = saved_lp;
    swapped.is_component_set = false;

    // Re-apply preserved text overrides!
    apply_text_overrides(&mut swapped, &saved_overrides);

    swapped.instance_ref = Some(InstanceRef {
        symbol_id: Some(variant_sym.id.clone()),
        component_key: variant_sym.component_key.clone(),
        component_name: Some(variant_sym.name.clone()),
        set_name: saved_set,
        resolution: if source_doc_id == doc.id {
            "local".into()
        } else {
            "cross_file_ds".into()
        },
        source_doc_id: Some(source_doc_id),
        overrides: saved_overrides,
        component_prop_values: HashMap::new(),
    });

    if let Some(target) = find_node_mut(doc, node_id) {
        // The layer name belongs to the instance. Only a name inherited
        // from the old master should follow the new variant.
        let inherited_name = target.instance_ref.as_ref().and_then(|r| r.component_name.as_deref());
        if inherited_name != Some(target.name.as_str()) && !target.name.is_empty() {
            swapped.name.clone_from(&target.name);
        }
        // A style-only swap should not resize a customized fixed-size button
        // or squeeze its label into the library's example text box.
        if let Some(size) = target.variant_properties.get("size") {
            if swapped.variant_properties.get("size") == Some(size) {
                swapped.width = target.width;
                swapped.height = target.height;
                if let ([old], [new]) = (target.children.as_slice(), swapped.children.as_mut_slice()) {
                    if old.name == new.name && old.text.is_some() && new.text.is_some() {
                        new.width = old.width;
                    }
                }
            }
        }
        swapped.live_control = target.live_control;
        if let Some(cell) = target.grid.as_deref() {
            let grid = swapped.grid.get_or_insert_with(Default::default);
            grid.column_anchor.clone_from(&cell.column_anchor);
            grid.row_anchor.clone_from(&cell.row_anchor);
            grid.column_span = cell.column_span;
            grid.row_span = cell.row_span;
        }
        if target.interactions.iter().any(|link| !link.inherited) {
            swapped.interactions.clone_from(&target.interactions);
        }
        if previous_radius.is_some_and(|r| r != target.corner_radius) {
            swapped.corner_radius = target.corner_radius;
        }
        *target = swapped;
    }

    // Re-apply preserved BOOLEAN, TEXT and INSTANCE_SWAP properties on the new variant
    if !saved_comp_props.is_empty() {
        let mut ordered: Vec<(String, Value)> = saved_comp_props.into_iter().collect();
        ordered.sort_by(|a, b| a.0.cmp(&b.0));
        for (prop_name, prop_val) in ordered {
            let _ = set_instance_property(documents, doc_idx, node_id, &prop_name, prop_val);
        }
    }
    Ok(())
}

/// Apply a native Figma component property (`BOOLEAN`, `TEXT`, `INSTANCE_SWAP`, or `VARIANT`)
/// to an `INSTANCE`, updating bound descendants, recording `component_prop_values`, and
/// recomputing Auto Layout (`taffy`).
pub fn set_instance_property(
    documents: &mut [ParsedFigDocument],
    doc_idx: usize,
    node_id: &str,
    prop_name: &str,
    value: Value,
) -> AppResult<Vec<String>> {
    let (current_sym_id, current_key, current_variant_props) = {
        let doc = &documents[doc_idx];
        let inst = crate::figma::parser::find_node(doc, node_id)
            .ok_or_else(|| AppError::NotFound(format!("Instance '{}' not found", node_id)))?;
        if inst.node_type != "INSTANCE" && inst.instance_ref.is_none() {
            return Err(AppError::InvalidInput(format!(
                "Node '{}' is not a component instance",
                node_id
            )));
        }
        (
            inst.instance_ref.as_ref().and_then(|r| r.symbol_id.clone()),
            inst.component_key
                .clone()
                .or_else(|| inst.instance_ref.as_ref().and_then(|r| r.component_key.clone())),
            inst.variant_properties.clone(),
        )
    };

    let prop_defs = find_component_prop_defs_across_docs(
        documents,
        doc_idx,
        current_sym_id.as_deref(),
        current_key.as_deref(),
    );
    let matched_def = prop_defs
        .iter()
        .find(|d| d.name == prop_name || d.id == prop_name)
        .or_else(|| {
            prop_defs
                .iter()
                .find(|d| d.name.eq_ignore_ascii_case(prop_name))
        })
        .cloned();

    let canonical_name = matched_def
        .as_ref()
        .map(|d| d.name.clone())
        .unwrap_or_else(|| prop_name.to_string());
    let def_id = matched_def.as_ref().map(|d| d.id.clone());

    let prop_type = matched_def
        .as_ref()
        .map(|d| d.prop_type.as_str())
        .unwrap_or_else(|| {
            if value.is_boolean() {
                "BOOLEAN"
            } else if current_variant_props.contains_key(prop_name) {
                "VARIANT"
            } else {
                "TEXT"
            }
        });

    if prop_type == "VARIANT" {
        let mut next_variant = current_variant_props;
        let val_str = value
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| value.to_string());
        next_variant.insert(canonical_name, val_str);
        switch_instance_variant(documents, doc_idx, node_id, &next_variant)?;
        crate::editor::layout::recompute_document_layouts(&mut documents[doc_idx]);
        return Ok(vec![node_id.to_string()]);
    }

    // For INSTANCE_SWAP, resolve the target symbol before taking mutable borrows of documents[doc_idx]
    let swap_target: Option<(String, FigNode)> = if prop_type == "INSTANCE_SWAP" {
        let target_ref = value.as_str().ok_or_else(|| {
            AppError::InvalidInput(format!(
                "INSTANCE_SWAP property '{}' expects a symbol key or id string",
                canonical_name
            ))
        })?;
        Some(
            find_symbol_by_ref_across_docs(documents, doc_idx, target_ref).ok_or_else(|| {
                AppError::NotFound(format!(
                    "Target symbol '{}' not found for INSTANCE_SWAP '{}'",
                    target_ref, canonical_name
                ))
            })?,
        )
    } else {
        None
    };

    let doc = &mut documents[doc_idx];
    let mut next_local = next_local_counter_pub(doc);
    let doc_id = doc.id.clone();
    let mut mutated = vec![node_id.to_string()];

    let inst = find_node_mut(doc, node_id)
        .ok_or_else(|| AppError::NotFound(format!("Instance '{}' not found", node_id)))?;

    let mut text_overrides_to_sync: Vec<(String, String)> = Vec::new();
    match prop_type {
        "BOOLEAN" => {
            let visible = value.as_bool().ok_or_else(|| {
                AppError::InvalidInput(format!(
                    "BOOLEAN property '{}' expects a boolean value",
                    canonical_name
                ))
            })?;
            fn apply_bool(
                node: &mut FigNode,
                def_id: Option<&str>,
                prop_name: &str,
                visible: bool,
                mutated: &mut Vec<String>,
            ) {
                for child in &mut node.children {
                    if matches_prop_ref(child, "visible", def_id, prop_name) {
                        child.visible = visible;
                        mutated.push(child.id.clone());
                    }
                    apply_bool(child, def_id, prop_name, visible, mutated);
                }
            }
            apply_bool(inst, def_id.as_deref(), &canonical_name, visible, &mut mutated);
        }
        "TEXT" => {
            let text_str = value
                .as_str()
                .map(str::to_owned)
                .unwrap_or_else(|| value.to_string());
            fn apply_text(
                node: &mut FigNode,
                def_id: Option<&str>,
                prop_name: &str,
                text_str: &str,
                mutated: &mut Vec<String>,
                synced: &mut Vec<(String, String)>,
            ) -> bool {
                let mut hit = false;
                for child in &mut node.children {
                    if matches_prop_ref(child, "characters", def_id, prop_name) {
                        if let Some(ref mut ts) = child.text {
                            ts.characters = text_str.to_string();
                            synced.push((child.name.clone(), text_str.to_string()));
                            mutated.push(child.id.clone());
                            hit = true;
                        }
                    }
                    if apply_text(child, def_id, prop_name, text_str, mutated, synced) {
                        hit = true;
                    }
                }
                hit
            }
            let hit = apply_text(
                inst,
                def_id.as_deref(),
                &canonical_name,
                &text_str,
                &mut mutated,
                &mut text_overrides_to_sync,
            );
            if !hit {
                fn apply_text_by_name(
                    node: &mut FigNode,
                    prop_name: &str,
                    text_str: &str,
                    mutated: &mut Vec<String>,
                    synced: &mut Vec<(String, String)>,
                ) {
                    for child in &mut node.children {
                        if child.node_type == "TEXT" && child.name.eq_ignore_ascii_case(prop_name) {
                            if let Some(ref mut ts) = child.text {
                                ts.characters = text_str.to_string();
                                synced.push((child.name.clone(), text_str.to_string()));
                                mutated.push(child.id.clone());
                            }
                        }
                        apply_text_by_name(child, prop_name, text_str, mutated, synced);
                    }
                }
                apply_text_by_name(
                    inst,
                    &canonical_name,
                    &text_str,
                    &mut mutated,
                    &mut text_overrides_to_sync,
                );
            }
        }
        "INSTANCE_SWAP" => {
            if let Some((source_doc_id, target_sym)) = swap_target {
                #[allow(clippy::too_many_arguments)]
                fn apply_swap(
                    node: &mut FigNode,
                    doc_id: &str,
                    def_id: Option<&str>,
                    prop_name: &str,
                    source_doc_id: &str,
                    target_sym: &FigNode,
                    next_local: &mut u64,
                    mutated: &mut Vec<String>,
                ) {
                    for child in &mut node.children {
                        if matches_prop_ref(child, "mainComponent", def_id, prop_name) {
                            let saved_id = child.id.clone();
                            let saved_x = child.x;
                            let saved_y = child.y;
                            let saved_w = child.width;
                            let saved_h = child.height;
                            let saved_visible = child.visible;
                            let saved_lp = child.layout_positioning.clone();
                            let saved_refs = child.component_prop_refs.clone();
                            let saved_strokes = inherited_icon_strokes(child);
                            let saved_stroke_weight = child.stroke_weight;

                            let mut swapped = target_sym.clone();
                            prototype::set_inherited(&mut swapped, true);
                            reassign_guids_recursive_pub(&mut swapped, next_local);
                            swapped.id = saved_id.clone();
                            assign_document(&mut swapped, doc_id);
                            swapped.node_type = "INSTANCE".into();
                            swapped.is_component_set = false;
                            swapped.x = saved_x;
                            swapped.y = saved_y;
                            swapped.width = saved_w;
                            swapped.height = saved_h;
                            swapped.visible = saved_visible;
                            swapped.layout_positioning = saved_lp;
                            swapped.component_prop_refs = saved_refs;

                            if !saved_strokes.is_empty() {
                                apply_inherited_icon_strokes(&mut swapped, &saved_strokes, saved_stroke_weight);
                            }

                            swapped.instance_ref = Some(InstanceRef {
                                symbol_id: Some(target_sym.id.clone()),
                                component_key: target_sym.component_key.clone(),
                                component_name: Some(target_sym.name.clone()),
                                set_name: None,
                                resolution: if source_doc_id == doc_id {
                                    "local".into()
                                } else {
                                    "cross_file_ds".into()
                                },
                                source_doc_id: Some(source_doc_id.to_string()),
                                overrides: HashMap::new(),
                                component_prop_values: HashMap::new(),
                            });
                            *child = swapped;
                            mutated.push(saved_id);
                        } else {
                            apply_swap(
                                child,
                                doc_id,
                                def_id,
                                prop_name,
                                source_doc_id,
                                target_sym,
                                next_local,
                                mutated,
                            );
                        }
                    }
                }
                apply_swap(
                    inst,
                    &doc_id,
                    def_id.as_deref(),
                    &canonical_name,
                    &source_doc_id,
                    &target_sym,
                    &mut next_local,
                    &mut mutated,
                );
            }
        }
        _ => {}
    }

    if let Some(ref mut iref) = inst.instance_ref {
        iref.component_prop_values
            .insert(canonical_name, value);
        for (layer_name, text_val) in text_overrides_to_sync {
            iref.overrides.insert(layer_name, Value::String(text_val));
        }
    }

    crate::editor::layout::recompute_document_layouts(doc);
    Ok(mutated)
}

fn matches_prop_ref(node: &FigNode, field: &str, def_id: Option<&str>, prop_name: &str) -> bool {
    let Some(bound) = node.component_prop_refs.get(field) else {
        return false;
    };
    if let Some(id) = def_id {
        if bound == id {
            return true;
        }
    }
    let stripped = bound.split('#').next().unwrap_or(bound).trim();
    bound.eq_ignore_ascii_case(prop_name) || stripped.eq_ignore_ascii_case(prop_name)
}

fn inherited_icon_strokes(node: &FigNode) -> Vec<Paint> {
    if !node.strokes.is_empty() {
        return node.strokes.clone();
    }
    for child in &node.children {
        let s = inherited_icon_strokes(child);
        if !s.is_empty() {
            return s;
        }
    }
    Vec::new()
}

fn apply_inherited_icon_strokes(node: &mut FigNode, strokes: &[Paint], stroke_weight: f64) {
    if !node.strokes.is_empty() || !node.vector_paths.is_empty() {
        node.strokes = strokes.to_vec();
        if stroke_weight > 0.0 && node.stroke_weight <= 0.0 {
            node.stroke_weight = stroke_weight;
        }
    }
    for child in &mut node.children {
        apply_inherited_icon_strokes(child, strokes, stroke_weight);
    }
}

fn find_component_prop_defs_across_docs(
    documents: &[ParsedFigDocument],
    doc_idx: usize,
    current_sym_id: Option<&str>,
    current_key: Option<&str>,
) -> Vec<ComponentPropDef> {
    fn search_node(
        node: &FigNode,
        current_sym_id: Option<&str>,
        current_key: Option<&str>,
    ) -> Option<Vec<ComponentPropDef>> {
        if node.is_component_set {
            let contains = node.children.iter().any(|c| {
                current_key.map_or_else(
                    || current_sym_id == Some(c.id.as_str()),
                    |key| Some(key) == c.component_key.as_deref(),
                )
            });
            if contains {
                return Some(node.component_prop_defs.clone());
            }
        }
        if node.node_type == "SYMBOL" {
            let matches = current_key.map_or_else(
                || current_sym_id == Some(node.id.as_str()),
                |key| Some(key) == node.component_key.as_deref(),
            );
            if matches && !node.component_prop_defs.is_empty() {
                return Some(node.component_prop_defs.clone());
            }
        }
        for c in &node.children {
            if let Some(found) = search_node(c, current_sym_id, current_key) {
                return Some(found);
            }
        }
        None
    }

    for doc in std::iter::once(&documents[doc_idx])
        .chain(documents.iter().filter(|d| d.id != documents[doc_idx].id))
    {
        for p in doc.pages.iter().chain(&doc.internal_sets) {
            if let Some(defs) = search_node(p, current_sym_id, current_key) {
                return defs;
            }
        }
    }
    Vec::new()
}

fn find_symbol_by_ref_across_docs(
    documents: &[ParsedFigDocument],
    doc_idx: usize,
    target_ref: &str,
) -> Option<(String, FigNode)> {
    fn search_node(node: &FigNode, doc_id: &str, target_ref: &str) -> Option<(String, FigNode)> {
        if node.node_type == "SYMBOL" {
            if node.component_key.as_deref() == Some(target_ref) || node.id == target_ref {
                return Some((doc_id.to_string(), node.clone()));
            }
        }
        if node.is_component_set
            && (node.component_key.as_deref() == Some(target_ref) || node.id == target_ref)
        {
            if let Some(first) = node.children.iter().find(|c| c.node_type == "SYMBOL") {
                return Some((doc_id.to_string(), first.clone()));
            }
        }
        for c in &node.children {
            if let Some(found) = search_node(c, doc_id, target_ref) {
                return Some(found);
            }
        }
        None
    }

    // Pass 1: exact match by component_key or symbol id
    for doc in std::iter::once(&documents[doc_idx])
        .chain(documents.iter().filter(|d| d.id != documents[doc_idx].id))
    {
        for p in doc.pages.iter().chain(&doc.internal_sets) {
            if let Some(found) = search_node(p, &doc.id, target_ref) {
                return Some(found);
            }
        }
    }
    // Pass 2: case-insensitive match by symbol name (e.g. "plus" for icon slug)
    fn search_by_name(node: &FigNode, doc_id: &str, target_ref: &str) -> Option<(String, FigNode)> {
        if node.node_type == "SYMBOL" && node.name.eq_ignore_ascii_case(target_ref) {
            return Some((doc_id.to_string(), node.clone()));
        }
        for c in &node.children {
            if let Some(found) = search_by_name(c, doc_id, target_ref) {
                return Some(found);
            }
        }
        None
    }
    for doc in std::iter::once(&documents[doc_idx])
        .chain(documents.iter().filter(|d| d.id != documents[doc_idx].id))
    {
        for p in doc.pages.iter().chain(&doc.internal_sets) {
            if let Some(found) = search_by_name(p, &doc.id, target_ref) {
                return Some(found);
            }
        }
    }
    None
}

fn assign_document(node: &mut FigNode, doc_id: &str) {
    node.doc_id = doc_id.to_owned();
    for child in &mut node.children {
        assign_document(child, doc_id);
    }
}

/// Update nested sub-instances (e.g. Lucide icon slots inside a Button/Checkbox)
/// when a master from a library document is instantiated into another screen document.
fn retarget_nested_instances(node: &mut FigNode, target_doc_id: &str, source_doc_id: &str) {
    for child in &mut node.children {
        if child.node_type == "INSTANCE" {
            if let Some(ref mut iref) = child.instance_ref {
                if source_doc_id != target_doc_id {
                    iref.resolution = "cross_file_ds".into();
                    if iref.source_doc_id.is_none() || iref.source_doc_id.as_deref() == Some(source_doc_id) {
                        iref.source_doc_id = Some(source_doc_id.to_string());
                    }
                }
            }
        }
        retarget_nested_instances(child, target_doc_id, source_doc_id);
    }
}

/// Detach an `INSTANCE` into an independent editable `FRAME`.
pub fn detach_instance(doc: &mut ParsedFigDocument, node_id: &str) -> AppResult<()> {
    let target = find_node_mut(doc, node_id)
        .ok_or_else(|| AppError::NotFound(format!("Node '{}' not found", node_id)))?;
    target.node_type = "FRAME".into();
    prototype::set_inherited(target, false);
    target.instance_ref = None;
    target.component_key = None;
    Ok(())
}

/// Repeat the edits of a component in the instances of the same document. A value the instance had
/// changed stays. Its layers do not count as edited: Figma keeps only the component and the changes,
/// so a stale copy would be saved as a change nobody made.
/// Returns the instances whose own values changed, which the `.fig` stores in their own node.
pub(crate) fn follow_edited_components(before: &[FigNode], doc: &mut ParsedFigDocument, outcome: &ApplyOpsOutcome) -> Vec<String> {
    let edited: HashSet<&str> = [&outcome.mutated_node_ids, &outcome.created_node_ids, &outcome.deleted_node_ids]
        .into_iter().flatten().map(String::as_str).collect();
    fn has(node: &FigNode, edited: &HashSet<&str>) -> bool {
        edited.contains(node.id.as_str()) || node.children.iter().any(|c| has(c, edited))
    }
    fn symbols<'a>(node: &'a FigNode, out: &mut HashMap<&'a str, &'a FigNode>) {
        if node.node_type == "SYMBOL" {
            out.insert(&node.id, node);
        }
        node.children.iter().for_each(|c| symbols(c, out));
    }
    let (mut old, mut new) = (HashMap::new(), HashMap::new());
    before.iter().for_each(|page| symbols(page, &mut old));
    doc.pages.iter().for_each(|page| symbols(page, &mut new));
    let changed: HashMap<String, (FigNode, FigNode)> = old.into_iter()
        .filter_map(|(id, old)| Some((id, old, *new.get(id)?)))
        .filter(|(_, old, new)| has(old, &edited) || has(new, &edited))
        .map(|(id, old, new)| (id.to_owned(), (old.clone(), new.clone())))
        .collect();
    let mut followed = Vec::new();
    if changed.is_empty() {
        return followed;
    }
    let mut next = next_local_counter_pub(doc);
    fn visit(node: &mut FigNode, doc_id: &str, changed: &HashMap<String, (FigNode, FigNode)>, next: &mut u64, followed: &mut Vec<String>) {
        // A library instance can name a GUID that this file also uses.
        let foreign = node.instance_ref.as_ref().is_some_and(|link| {
            link.resolution == "cross_file_ds" && link.source_doc_id.as_deref() != Some(doc_id)
        });
        if let Some((old, new)) = symbol_of(node).filter(|_| !foreign).and_then(|id| changed.get(id)) {
            if follow_component(old, new, node, next) {
                followed.push(node.id.clone());
            }
        }
        node.children.iter_mut().for_each(|c| visit(c, doc_id, changed, next, followed));
    }
    let doc_id = doc.id.clone();
    doc.pages.iter_mut().for_each(|page| visit(page, &doc_id, &changed, &mut next, &mut followed));
    followed
}

/// The components of a document as they are now, to tell later what changed in them.
pub(crate) fn components_of(pages: &[FigNode]) -> HashMap<String, FigNode> {
    fn visit(node: &FigNode, out: &mut HashMap<String, FigNode>) {
        if node.node_type == "SYMBOL" {
            out.insert(node.id.clone(), node.clone());
        }
        node.children.iter().for_each(|c| visit(c, out));
    }
    let mut out = HashMap::new();
    pages.iter().for_each(|page| visit(page, &mut out));
    out
}

/// What a change to one document did to its components, to be repeated in other documents.
#[derive(Debug, Clone)]
pub(crate) struct ComponentChange {
    library: String,
    /// Documents open at the time: a link that names a closed one is stale.
    open: Vec<String>,
    /// By component node ID: how it was and how it became.
    components: HashMap<String, (FigNode, FigNode)>,
}

impl ComponentChange {
    pub(crate) fn between(mut before: HashMap<String, FigNode>, library: &ParsedFigDocument, open: Vec<String>) -> Option<Self> {
        let components: HashMap<_, _> = components_of(&library.pages)
            .into_iter()
            .filter_map(|(id, new)| {
                let old = before.remove(&id)?;
                (old != new).then_some((id, (old, new)))
            })
            .collect();
        (!components.is_empty()).then(|| Self { library: library.id.clone(), open, components })
    }

    /// Add a later change of the same library, as if both had happened at once.
    pub(crate) fn absorb(&mut self, later: &Self) {
        self.open.clone_from(&later.open);
        for (id, (old, new)) in &later.components {
            self.components
                .entry(id.clone())
                .and_modify(|pair| pair.1.clone_from(new))
                .or_insert_with(|| (old.clone(), new.clone()));
        }
    }

    pub(crate) fn same_library(&self, other: &Self) -> bool {
        self.library == other.library
    }

    /// The component of this change that an instance in another document follows. GUIDs repeat
    /// between files, so a bare node ID only counts when the link names this library.
    fn followed_by(&self, node: &FigNode, on_pages: &HashSet<String>) -> Option<&(FigNode, FigNode)> {
        let link = node.instance_ref.as_ref().filter(|_| node.node_type == "INSTANCE")?;
        let local = link.resolution == "local";
        // A component on the pages of its own file is not a library one. A real Figma file also
        // calls local the instances of a library component it only carries a copy of.
        if local && link.symbol_id.as_ref().is_some_and(|id| on_pages.contains(id)) {
            return None;
        }
        let source = link.source_doc_id.as_ref().filter(|id| !local && self.open.contains(id));
        if source.is_some_and(|id| *id != self.library) {
            return None;
        }
        let key = node.component_key.as_deref().or(link.component_key.as_deref());
        let by_id = source
            .and(link.symbol_id.as_deref())
            .and_then(|id| self.components.get(id))
            .filter(|(old, _)| key.is_none() || old.component_key.is_none() || old.component_key.as_deref() == key);
        by_id.or_else(|| {
            key.and_then(|key| self.components.values().find(|(old, _)| old.component_key.as_deref() == Some(key)))
        })
    }

    /// Repeat the change in the instances `doc` has of these components.
    /// Returns the layers that changed and those that are gone.
    pub(crate) fn apply(&self, doc: &mut ParsedFigDocument) -> (Vec<String>, Vec<String>) {
        fn visit(node: &mut FigNode, change: &ComponentChange, on_pages: &HashSet<String>, next: &mut u64, edits: &mut (Vec<String>, Vec<String>)) {
            if let Some((old, new)) = change.followed_by(node, on_pages) {
                let was = node.clone();
                follow_component(old, new, node, next);
                if *node != was {
                    note_edits(was, node, edits);
                }
            }
            node.children.iter_mut().for_each(|c| visit(c, change, on_pages, next, edits));
        }
        let mut next = next_local_counter_pub(doc);
        let mut edits = (Vec::new(), Vec::new());
        let on_pages: HashSet<String> = components_of(&doc.pages).into_keys().collect();
        doc.pages.iter_mut().for_each(|page| visit(page, self, &on_pages, &mut next, &mut edits));
        edits
    }
}

/// Collect the layers of an instance that differ from `was`, and those it no longer has.
fn note_edits(mut was: FigNode, now: &mut FigNode, edits: &mut (Vec<String>, Vec<String>)) {
    fn ids(node: &FigNode, out: &mut Vec<String>) {
        out.push(node.id.clone());
        node.children.iter().for_each(|c| ids(c, out));
    }
    // Layers copied from the component still name its document.
    now.doc_id.clone_from(&was.doc_id);
    let mut before = std::mem::take(&mut was.children);
    let mut after = std::mem::take(&mut now.children);
    if *now != was {
        edits.0.push(now.id.clone());
    }
    for child in &mut after {
        match before.iter().position(|c| c.id == child.id) {
            Some(at) => note_edits(before.remove(at), child, edits),
            None => {
                fn adopt(node: &mut FigNode, doc_id: &str) {
                    node.doc_id = doc_id.into();
                    node.children.iter_mut().for_each(|c| adopt(c, doc_id));
                }
                adopt(child, &now.doc_id);
                ids(child, &mut edits.0);
            }
        }
    }
    before.iter().for_each(|c| ids(c, &mut edits.1));
    now.children = after;
}

/// Bring an instance up to date with its component, keeping what the instance had changed.
/// Position, size and name of the instance itself are its own.
/// `true` when the instance's own values changed, apart from its layers.
fn follow_component(old: &FigNode, new: &FigNode, node: &mut FigNode, next: &mut u64) -> bool {
    let was = node.clone();
    follow_appearance(old, new, node);
    let changed = *node != was;
    follow_layers(old, new, node, next);
    changed
}

fn symbol_of(node: &FigNode) -> Option<&str> {
    node.instance_ref.as_ref().filter(|_| node.node_type == "INSTANCE")?.symbol_id.as_deref()
}

fn follow_layers(old: &FigNode, new: &FigNode, node: &mut FigNode, next: &mut u64) {
    if old.children.len() != node.children.len() {
        return;
    }
    let mut current: Vec<_> = std::mem::take(&mut node.children).into_iter().map(Some).collect();
    node.children = new.children.iter().map(|layer| {
        let place = old.children.iter().position(|c| c.id == layer.id);
        let swapped = |at: usize| symbol_of(&old.children[at]) != symbol_of(layer);
        match place.filter(|at| !swapped(*at)).and_then(|at| Some((at, current[at].take()?))) {
            Some((at, mut child)) => {
                follow_layer(&old.children[at], layer, &mut child);
                follow_layers(&old.children[at], layer, &mut child, next);
                child
            }
            None => {
                let mut child = layer.clone();
                prototype::set_inherited(&mut child, true);
                reassign_guids_recursive_pub(&mut child, next);
                child
            }
        }
    }).collect();
}

macro_rules! follow {
    ($old:ident, $new:ident, $node:ident: $($field:ident),*) => {
        $(if $node.$field == $old.$field { $node.$field.clone_from(&$new.$field); })*
    };
}

/// What an instance and each of its layers take from the component alike.
fn follow_appearance(old: &FigNode, new: &FigNode, node: &mut FigNode) {
    follow!(old, new, node: corner_radius, corner_radii, fills, strokes, color_styles, stroke_weight, effects, auto_layout,
        variant_properties);
    if node.interactions.iter().all(|link| link.inherited) && (!node.interactions.is_empty() || old.interactions.is_empty()) {
        node.interactions = prototype::inherit(&new.interactions);
    }
}

fn follow_layer(old: &FigNode, new: &FigNode, node: &mut FigNode) {
    follow_appearance(old, new, node);
    follow!(old, new, node: name, visible, clips_content, layout_positioning, opacity, rotation, blend_mode,
        is_mask, constraints, x, y, width, height, vector_paths, arc, mirror, live_control);
    // A local row span must not pin the column span or the tracks of the component.
    if old.grid != new.grid {
        if node.grid == old.grid {
            node.grid.clone_from(&new.grid);
        } else if let Some(grid) = node.grid.as_deref_mut() {
            let defaults = crate::figma::grid::Grid::default();
            let before = old.grid.as_deref().unwrap_or(&defaults);
            let after = new.grid.as_deref().unwrap_or(&defaults);
            follow!(before, after, grid: columns, rows, column_gap, row_gap, column_anchor, row_anchor, column_span, row_span);
        }
    }
    if let (Some(was), Some(is), Some(text)) = (&old.text, &new.text, &mut node.text) {
        // Own words keep following the style.
        let own = (text.characters != was.characters).then(|| text.characters.clone());
        if *text == *was {
            text.clone_from(is);
        } else if let Some(characters) = own {
            let plain = |t: &crate::figma::parser::TextStyle| crate::figma::parser::TextStyle {
                characters: String::new(), styled_segments: vec![], ..t.clone()
            };
            if plain(text) == plain(was) {
                *text = crate::figma::parser::TextStyle { characters, ..plain(is) };
            }
        }
    }
}

/// Inspect all Component Sets across all loaded documents (for the Design Inspector Variant Switcher!).
pub fn list_component_sets(documents: &[ParsedFigDocument]) -> Vec<ComponentSetInfo> {
    let mut out = Vec::new();
    fn walk(node: &FigNode, doc_id: &str, page: Option<&str>, out: &mut Vec<ComponentSetInfo>) {
        if node.is_component_set {
            let mut props: HashMap<String, Vec<String>> = HashMap::new();
            let mut variants = Vec::new();
            for ch in &node.children {
                if ch.node_type == "SYMBOL" {
                    for (k, v) in &ch.variant_properties {
                        let list = props.entry(k.clone()).or_default();
                        if !list.contains(v) {
                            list.push(v.clone());
                        }
                    }
                    variants.push(VariantOptionSummary {
                        symbol_id: ch.id.clone(),
                        name: ch.name.clone(),
                        component_key: ch.component_key.clone(),
                        properties: ch.variant_properties.clone(),
                    });
                }
            }
            out.push(ComponentSetInfo {
                set_id: node.id.clone(),
                set_name: node.name.clone(),
                doc_id: doc_id.to_string(),
                page: page.map(str::to_string),
                properties: props,
                prop_defs: node.component_prop_defs.clone(),
                variants,
            });
        }
        for c in &node.children {
            walk(c, doc_id, page, out);
        }
    }
    for doc in documents {
        for p in &doc.pages {
            walk(p, &doc.id, Some(&p.name), &mut out);
        }
        for set in &doc.internal_sets {
            walk(set, &doc.id, None, &mut out);
        }
    }
    out
}

fn find_matching_variant_across_docs(
    documents: &[ParsedFigDocument],
    doc_idx: usize,
    current_sym_id: Option<&str>,
    current_key: Option<&str>,
    target_props: &HashMap<String, String>,
) -> Option<(String, FigNode)> {
    fn search_node(
        node: &FigNode,
        doc_id: &str,
        current_sym_id: Option<&str>,
        current_key: Option<&str>,
        target_props: &HashMap<String, String>,
    ) -> Option<(String, FigNode)> {
        if node.is_component_set {
            let contains_current = node.children.iter().any(|c| {
                current_key.map_or_else(
                    || current_sym_id == Some(c.id.as_str()),
                    |key| Some(key) == c.component_key.as_deref(),
                )
            });
            if contains_current {
                // Score variants by matching properties
                let best = node
                    .children
                    .iter()
                    .filter(|c| c.node_type == "SYMBOL")
                    .max_by_key(|c| {
                        target_props
                            .iter()
                            .filter(|(k, v)| c.variant_properties.get(*k) == Some(*v))
                            .count()
                    })
                    .cloned();
                if let Some(v) = best {
                    return Some((doc_id.to_string(), v));
                }
            }
        }
        for c in &node.children {
            if let Some(found) = search_node(c, doc_id, current_sym_id, current_key, target_props) {
                return Some(found);
            }
        }
        None
    }

    // A native paste carries its own masters. Prefer those exact definitions
    // over a similarly named library already open in the workspace.
    for doc in std::iter::once(&documents[doc_idx]).chain(documents.iter().filter(|d| d.id != documents[doc_idx].id)) {
        for p in doc.pages.iter().chain(&doc.internal_sets) {
            if let Some(found) = search_node(p, &doc.id, current_sym_id, current_key, target_props) {
                return Some(found);
            }
        }
    }
    None
}

fn apply_variant_visual_hint(node: &mut FigNode, props: &HashMap<String, String>) {
    let variant_val = props
        .get("variant")
        .or_else(|| props.get("type"))
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let size_val = props.get("size").map(|s| s.to_lowercase()).unwrap_or_default();

    if variant_val.contains("secondary") || variant_val.contains("outline") {
        if let Some(fill) = node.fills.first_mut() {
            fill.color = parse_hex_color("#1E2230");
            fill.bound_variable = Some("color/surface/card".into());
        }
        node.strokes = vec![Paint {
            paint_type: "SOLID".into(),
            visible: true,
            opacity: 1.0,
            color: parse_hex_color("#475569"),
            image_hash: None,
            bound_variable: None,
            gradient_stops: vec![],
            gradient_transform: None,
            image_scale_mode: None,
        }];
        node.stroke_weight = 1.0;
    } else if variant_val.contains("danger") || variant_val.contains("destructive") {
        if let Some(fill) = node.fills.first_mut() {
            fill.color = parse_hex_color("#E11D48");
        }
    } else if variant_val.contains("ghost") {
        node.fills.clear();
    }

    if size_val == "sm" {
        node.height = 34.0;
        if let Some(ref mut al) = node.auto_layout {
            al.padding_top = 6.0;
            al.padding_bottom = 6.0;
            al.padding_left = 12.0;
            al.padding_right = 12.0;
        }
    } else if size_val == "lg" {
        node.height = 50.0;
        if let Some(ref mut al) = node.auto_layout {
            al.padding_top = 14.0;
            al.padding_bottom = 14.0;
            al.padding_left = 24.0;
            al.padding_right = 24.0;
        }
    }
}

fn extract_text_overrides(node: &FigNode) -> HashMap<String, Value> {
    let mut out = HashMap::new();
    fn walk(n: &FigNode, out: &mut HashMap<String, Value>) {
        if n.node_type == "TEXT" {
            if let Some(ref ts) = n.text {
                out.insert(n.name.clone(), Value::String(ts.characters.clone()));
            }
        }
        for c in &n.children {
            walk(c, out);
        }
    }
    walk(node, &mut out);
    out
}

fn apply_text_overrides(node: &mut FigNode, overrides: &HashMap<String, Value>) {
    fn walk(n: &mut FigNode, overrides: &HashMap<String, Value>) {
        if n.node_type == "TEXT" {
            if let Some(Value::String(s)) = overrides.get(&n.name) {
                if let Some(ref mut ts) = n.text {
                    ts.characters = s.clone();
                }
            }
        }
        for c in &mut n.children {
            walk(c, overrides);
        }
    }
    walk(node, overrides);
}

fn upsert_catalog_entry(doc: &mut ParsedFigDocument, entry: ComponentCatalogEntry) {
    if let Some(existing) = doc.components.iter_mut().find(|c| c.node_id == entry.node_id) {
        *existing = entry;
    } else {
        doc.components.push(entry);
    }
}

pub fn refresh_document_component_catalog(doc: &mut ParsedFigDocument) {
    let mut entries = Vec::new();
    fn walk(node: &FigNode, doc_id: &str, doc_name: &str, out: &mut Vec<ComponentCatalogEntry>) {
        if node.node_type == "SYMBOL" || node.is_component_set {
            out.push(ComponentCatalogEntry {
                doc_id: doc_id.to_string(),
                doc_name: doc_name.to_string(),
                node_id: node.id.clone(),
                name: node.name.clone(),
                component_key: node.component_key.clone(),
                is_component_set: node.is_component_set,
                width: node.width,
                height: node.height,
                description: None,
                variant_properties: node.variant_properties.keys().cloned().collect(),
            });
        }
        for c in &node.children {
            walk(c, doc_id, doc_name, out);
        }
    }
    for p in &doc.pages {
        walk(p, &doc.id, &doc.name, &mut entries);
    }
    doc.components = entries;
}

fn extract_with_parent(doc: &mut ParsedFigDocument, node_id: &str) -> Option<(String, usize, FigNode)> {
    fn walk(parent: &mut FigNode, target: &str) -> Option<(String, usize, FigNode)> {
        if let Some(pos) = parent.children.iter().position(|c| c.id == target) {
            let removed = parent.children.remove(pos);
            return Some((parent.id.clone(), pos, removed));
        }
        for ch in &mut parent.children {
            if let Some(found) = walk(ch, target) {
                return Some(found);
            }
        }
        None
    }
    for p in &mut doc.pages {
        if let Some(found) = walk(p, node_id) {
            return Some(found);
        }
    }
    None
}

fn insert_at_parent(
    doc: &mut ParsedFigDocument,
    parent_id: &str,
    idx: usize,
    node: FigNode,
) -> AppResult<()> {
    let parent = find_node_mut(doc, parent_id)
        .ok_or_else(|| AppError::NotFound(format!("Parent '{}' not found", parent_id)))?;
    let clamped = idx.min(parent.children.len());
    parent.children.insert(clamped, node);
    Ok(())
}

fn slugify(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

#[cfg(test)]
mod prop_tests {
    use super::*;
    use crate::editor::create_blank_document;
    use crate::figma::parser::{
        parse_fig_bytes_with_archive, ComponentPropDef, DocumentRole, TextStyle,
    };
    use crate::figma::roundtrip::serialize_document_to_fig_bytes;
    use serde_json::json;

    #[test]
    fn variant_switch_preserves_boolean_text_and_icon_instance_swap_through_roundtrip() {
        let mut doc = create_blank_document("Props.fig".into(), DocumentRole::DesignSystem, Some("desktop"));
        let page_id = doc.pages[0].id.clone();

        // Two icons as SYMBOLs
        let make_icon = |id: &str, name: &str, key: &str, path: &str| FigNode::new(crate::figma::parser::Layer {
            id: id.into(),
            doc_id: doc.id.clone(),
            name: name.into(),
            node_type: "SYMBOL".into(),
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
            width: 16.0,
            height: 16.0,
            corner_radius: 0.0,
            corner_radii: None,
            fills: vec![],
            strokes: vec![Paint {
                paint_type: "SOLID".into(),
                visible: true,
                opacity: 1.0,
                color: parse_hex_color("#FAFAFA"),
                image_hash: None,
                bound_variable: Some("color/foreground".into()),
                gradient_stops: vec![],
                gradient_transform: None,
                image_scale_mode: None,
            }],
            stroke_weight: 1.75,
            effects: vec![],
            auto_layout: None,
            text: None,
            component_key: Some(key.into()),
            is_component_set: false,
            instance_ref: None,
            bound_variables: HashMap::new(),
            vector_paths: vec![crate::figma::vectors::VectorPathData {
                data: path.into(),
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
        });

        let icon_search = make_icon("1:300", "search", "shadcn:icon/search", "M 2 2 L 10 10");
        let icon_plus = make_icon("1:301", "plus", "shadcn:icon/plus", "M 8 2 L 8 14 M 2 8 L 14 8");
        doc.pages[0].children.push(icon_search.clone());
        doc.pages[0].children.push(icon_plus.clone());

        let make_variant = |id: &str, variant: &str, fill_hex: &str, text_hex: &str| {
            let mut icon_slot = icon_search.clone();
            icon_slot.id = format!("{id}1");
            icon_slot.node_type = "INSTANCE".into();
            icon_slot.visible = false;
            icon_slot.strokes[0].color = parse_hex_color(text_hex);
            icon_slot.instance_ref = Some(InstanceRef {
                symbol_id: Some("1:300".into()),
                component_key: Some("shadcn:icon/search".into()),
                component_name: Some("search".into()),
                set_name: None,
                resolution: "local".into(),
                source_doc_id: Some(doc.id.clone()),
                overrides: HashMap::new(),
                component_prop_values: HashMap::new(),
            });
            icon_slot.component_prop_refs = HashMap::from([
                ("visible".into(), "p:showLeftIcon".into()),
                ("mainComponent".into(), "p:leftIcon".into()),
            ]);

            let label_node = FigNode::new(crate::figma::parser::Layer {
                id: format!("{id}2"),
                doc_id: doc.id.clone(),
                name: "Label".into(),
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
                width: 60.0,
                height: 20.0,
                corner_radius: 0.0,
                corner_radii: None,
                fills: vec![Paint {
                    paint_type: "SOLID".into(),
                    visible: true,
                    opacity: 1.0,
                    color: parse_hex_color(text_hex),
                    image_hash: None,
                    bound_variable: None,
                    gradient_stops: vec![],
                    gradient_transform: None,
                    image_scale_mode: None,
                }],
                strokes: vec![],
                stroke_weight: 0.0,
                effects: vec![],
                auto_layout: None,
                text: Some(TextStyle {
                    characters: "Button".into(),
                    font_family: "Inter".into(),
                    font_style: "Medium".into(),
                    font_weight: 500,
                    font_size: 14.0,
                    line_height: Some(20.0),
                    line_height_ratio: None,
                    letter_spacing: Some(0.0),
                    letter_spacing_ratio: None,
                    text_align: "CENTER".into(),
                    styled_segments: vec![],
                    shared_style: None, auto_width: false, max_lines: None,
                }),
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
                component_prop_refs: HashMap::from([("characters".into(), "p:label".into())]),
                interactions: vec![],
                flow_start: None,
                color_styles: vec![],
                mirror: None,
                arc: None,
                conversions: Default::default(),
                children: vec![],
            });

            FigNode::new(crate::figma::parser::Layer {
                id: id.into(),
                doc_id: doc.id.clone(),
                name: format!("variant={variant}, size=default"),
                node_type: "SYMBOL".into(),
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
                x: 0.0,
                y: 0.0,
                width: 120.0,
                height: 36.0,
                corner_radius: 8.0,
                corner_radii: None,
                fills: vec![Paint {
                    paint_type: "SOLID".into(),
                    visible: true,
                    opacity: 1.0,
                    color: parse_hex_color(fill_hex),
                    image_hash: None,
                    bound_variable: None,
                    gradient_stops: vec![],
                    gradient_transform: None,
                    image_scale_mode: None,
                }],
                strokes: vec![],
                stroke_weight: 0.0,
                effects: vec![],
                auto_layout: Some(AutoLayout {
                    mode: "HORIZONTAL".into(),
                    spacing: 8.0,
                    padding_top: 8.0,
                    padding_right: 16.0,
                    padding_bottom: 8.0,
                    padding_left: 16.0,
                    primary_align: "CENTER".into(),
                    counter_align: "CENTER".into(),
                    primary_sizing: "AUTO".into(),
                    counter_sizing: "FIXED".into(),
                    wrap: false,
                }),
                text: None,
                component_key: Some(format!("shadcn:button/{variant}/default")),
                is_component_set: false,
                instance_ref: None,
                bound_variables: HashMap::new(),
                vector_paths: vec![],
                vector_network: None,
                active_mode_id: None,
                active_modes: HashMap::new(),
                variant_properties: HashMap::from([
                    ("variant".into(), variant.into()),
                    ("size".into(), "default".into()),
                ]),
                component_prop_defs: vec![],
                component_prop_refs: HashMap::new(),
                interactions: vec![],
                flow_start: None,
                color_styles: vec![],
                mirror: None,
                arc: None,
                conversions: Default::default(),
                children: vec![icon_slot, label_node],
            })
        };

        let set = FigNode::new(crate::figma::parser::Layer {
            id: "1:400".into(),
            doc_id: doc.id.clone(),
            name: "Button".into(),
            node_type: "FRAME".into(),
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
            width: 400.0,
            height: 80.0,
            corner_radius: 12.0,
            corner_radii: None,
            fills: vec![],
            strokes: vec![],
            stroke_weight: 0.0,
            effects: vec![],
            auto_layout: None,
            text: None,
            component_key: Some("shadcn:button".into()),
            is_component_set: true,
            instance_ref: None,
            bound_variables: HashMap::new(),
            vector_paths: vec![],
            vector_network: None,
            active_mode_id: None,
            active_modes: HashMap::new(),
            variant_properties: HashMap::new(),
            component_prop_defs: vec![
                ComponentPropDef {
                    id: "p:showLeftIcon".into(),
                    name: "showLeftIcon".into(),
                    prop_type: "BOOLEAN".into(),
                    default_value: json!(false),
                    preferred_values: vec![],
                },
                ComponentPropDef {
                    id: "p:leftIcon".into(),
                    name: "leftIcon".into(),
                    prop_type: "INSTANCE_SWAP".into(),
                    default_value: json!("shadcn:icon/search"),
                    preferred_values: vec!["shadcn:icon/search".into(), "shadcn:icon/plus".into()],
                },
                ComponentPropDef {
                    id: "p:label".into(),
                    name: "label".into(),
                    prop_type: "TEXT".into(),
                    default_value: json!("Button"),
                    preferred_values: vec![],
                },
            ],
            component_prop_refs: HashMap::new(),
            interactions: vec![],
            flow_start: None,
            color_styles: vec![],
            mirror: None,
            arc: None,
            conversions: Default::default(),
            children: vec![
                make_variant("1:41", "default", "#FAFAFA", "#18181B"),
                make_variant("1:42", "outline", "#09090B", "#FAFAFA"),
                make_variant("1:43", "destructive", "#B91C1C", "#FAFAFA"),
            ],
        });
        doc.pages[0].children.push(set.clone());

        let doc_id = doc.id.clone();
        let inst_id = instantiate_symbol_in_doc(&mut doc, &page_id, &set, &doc_id, 40.0, 200.0).unwrap();
        let mut docs = vec![doc];

        set_instance_property(&mut docs, 0, &inst_id, "showLeftIcon", json!(true)).unwrap();
        set_instance_property(&mut docs, 0, &inst_id, "leftIcon", json!("shadcn:icon/plus")).unwrap();
        set_instance_property(&mut docs, 0, &inst_id, "label", json!("Save")).unwrap();

        // Switch variant twice: default -> outline -> destructive
        switch_instance_variant(
            &mut docs,
            0,
            &inst_id,
            &HashMap::from([("variant".into(), "outline".into()), ("size".into(), "default".into())]),
        )
        .unwrap();
        switch_instance_variant(
            &mut docs,
            0,
            &inst_id,
            &HashMap::from([("variant".into(), "destructive".into()), ("size".into(), "default".into())]),
        )
        .unwrap();

        let inst = crate::figma::parser::find_node(&docs[0], &inst_id).unwrap();
        assert_eq!(inst.children[0].visible, true);
        assert_eq!(inst.children[0].width, 16.0);
        assert_eq!(inst.children[0].height, 16.0);
        assert_eq!(
            inst.children[0].instance_ref.as_ref().and_then(|r| r.component_key.as_deref()),
            Some("shadcn:icon/plus")
        );
        // Inherited stroke color of destructive variant (#FAFAFA) preserved on swapped icon!
        assert_eq!(inst.children[0].strokes[0].color.as_ref().unwrap().to_hex(), "#FAFAFA");
        assert_eq!(inst.children[1].text.as_ref().unwrap().characters, "Save");

        // Round-trip save & reparse preserves all 3 overrides
        let bytes = serialize_document_to_fig_bytes(&docs[0], None, &HashSet::new(), &HashSet::new()).unwrap();
        let (reparsed, _) =
            parse_fig_bytes_with_archive(&bytes, None, "Props.fig".into(), DocumentRole::DesignSystem).unwrap();
        let reloaded = crate::figma::parser::find_node(&reparsed, &inst_id).unwrap();
        assert_eq!(
            reloaded.instance_ref.as_ref().unwrap().component_prop_values.get("showLeftIcon"),
            Some(&json!(true))
        );
        assert_eq!(
            reloaded.instance_ref.as_ref().unwrap().component_prop_values.get("leftIcon"),
            Some(&json!("shadcn:icon/plus"))
        );
        assert_eq!(
            reloaded.instance_ref.as_ref().unwrap().component_prop_values.get("label"),
            Some(&json!("Save"))
        );
    }
}
