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
    AutoLayout, ComponentCatalogEntry, FigNode, InstanceRef, Paint, ParsedFigDocument, RgbaColor,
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
    pub properties: HashMap<String, Vec<String>>,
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

    let set_node = FigNode {
        id: set_id.clone(),
        doc_id: doc.id.clone(),
        name: clean_name.clone(),
        node_type: "FRAME".into(),
        visible: true,
        locked: false,
        clips_content: false,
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
        variant_properties: HashMap::new(),
        interactions: vec![],
        flow_start: None,
        children: vec![base_node.clone(), variant2.clone()],
    };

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
    inst.doc_id = doc.id.clone();
    inst.node_type = "INSTANCE".into();
    inst.x = x;
    inst.y = y;
    inst.is_component_set = false;
    inst.instance_ref = Some(InstanceRef {
        symbol_id: Some(actual_sym.id.clone()),
        component_key: actual_sym.component_key.clone(),
        component_name: Some(actual_sym.name.clone()),
        resolution: if source_doc_id == doc.id {
            "local".into()
        } else {
            "cross_file_ds".into()
        },
        source_doc_id: Some(source_doc_id.to_string()),
        overrides: extract_text_overrides(&inst),
    });

    let inst_id = inst.id.clone();
    let parent = find_node_mut(doc, parent_id)
        .ok_or_else(|| AppError::NotFound(format!("Parent '{}' not found", parent_id)))?;
    parent.children.push(inst);
    Ok(inst_id)
}

/// Switch an `INSTANCE` to another variant `SYMBOL` from the same Component Set,
/// preserving user overrides (such as custom button label text) and canvas coordinates!
pub fn switch_instance_variant(
    documents: &mut [ParsedFigDocument],
    doc_idx: usize,
    node_id: &str,
    target_props: &HashMap<String, String>,
) -> AppResult<()> {
    // 1. Inspect current instance's overrides, geometry, and linked symbol
    let (saved_x, saved_y, saved_lp, saved_overrides, current_sym_id, current_key) = {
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
        (
            inst.x,
            inst.y,
            inst.layout_positioning.clone(),
            overrides,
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
        resolution: if source_doc_id == doc.id {
            "local".into()
        } else {
            "cross_file_ds".into()
        },
        source_doc_id: Some(source_doc_id),
        overrides: saved_overrides,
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
        if target.interactions.iter().any(|link| !link.inherited) {
            swapped.interactions.clone_from(&target.interactions);
        }
        if previous_radius.is_some_and(|r| r != target.corner_radius) {
            swapped.corner_radius = target.corner_radius;
        }
        *target = swapped;
    }
    Ok(())
}

fn assign_document(node: &mut FigNode, doc_id: &str) {
    node.doc_id = doc_id.to_owned();
    for child in &mut node.children {
        assign_document(child, doc_id);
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
    follow!(old, new, node: corner_radius, corner_radii, fills, strokes, stroke_weight, effects, auto_layout,
        variant_properties);
    if node.interactions.iter().all(|link| link.inherited) && (!node.interactions.is_empty() || old.interactions.is_empty()) {
        node.interactions = prototype::inherit(&new.interactions);
    }
}

fn follow_layer(old: &FigNode, new: &FigNode, node: &mut FigNode) {
    follow_appearance(old, new, node);
    follow!(old, new, node: name, visible, clips_content, layout_positioning, opacity, rotation, blend_mode,
        is_mask, constraints, x, y, width, height, vector_paths);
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
    fn walk(node: &FigNode, doc_id: &str, out: &mut Vec<ComponentSetInfo>) {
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
                properties: props,
                variants,
            });
        }
        for c in &node.children {
            walk(c, doc_id, out);
        }
    }
    for doc in documents {
        for p in doc.pages.iter().chain(&doc.internal_sets) {
            walk(p, &doc.id, &mut out);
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
