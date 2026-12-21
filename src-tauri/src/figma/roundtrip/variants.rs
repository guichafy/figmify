//! Figma instances have no child changes on the wire. Their descendants live
//! under a master on a separate canvas and edits are keyed by override paths.
use super::*;
use crate::figma::compat::{bytes_to_hex, sha1_bytes};
use std::collections::BTreeMap;

fn sets<'a>(node: &'a FigNode, out: &mut Vec<&'a FigNode>) {
    if node.is_component_set {
        out.push(node);
        return;
    }
    for child in &node.children {
        sets(child, out);
    }
}

fn find_variant<'a>(node: &FigNode, groups: &[&'a FigNode]) -> Option<(&'a FigNode, &'a FigNode)> {
    let link = node.instance_ref.as_ref()?;
    let key = link.component_key.as_ref().or(node.component_key.as_ref());
    for &group in groups {
        for master in &group.children {
            if master.node_type != "SYMBOL" {
                continue;
            }
            let matches = match key {
                Some(key) => master.component_key.as_ref() == Some(key),
                None => {
                    link.source_doc_id.as_ref() == Some(&group.doc_id)
                        && link.symbol_id.as_ref() == Some(&master.id)
                }
            };
            if matches {
                return Some((group, master));
            }
        }
    }
    None
}

fn walk<'a>(n: &'a FigNode, out: &mut Vec<&'a FigNode>) {
    for c in &n.children {
        out.push(c);
        walk(c, out);
    }
}

fn stable_key(node: &FigNode, set: &FigNode) -> String {
    if let Some(k) = &node.component_key {
        if k.len() == 40 && k.bytes().all(|b| b.is_ascii_hexdigit()) {
            return k.clone();
        }
    }
    // Keep the original namespace so re-exported variants retain their Figma keys.
    let key = format!(
        "camadigo:{}:{}",
        set.component_key.as_ref().unwrap_or(&set.name),
        node.component_key.as_ref().unwrap_or(&node.name)
    );
    bytes_to_hex(&sha1_bytes(key.as_bytes()))
}

type Ids = HashMap<String, Value>;

// A single centered label should follow the instance's inner width. Figma
// computes this from its master, ignoring a text child's fixed size override.
fn centered_label(node: &FigNode) -> Option<&FigNode> {
    let [child] = node.children.as_slice() else {
        return None;
    };
    let layout = node.auto_layout.as_ref()?;
    (layout.mode == "HORIZONTAL"
        && layout.primary_align == "CENTER"
        && layout.primary_sizing == "FIXED"
        && child.text.as_ref()?.text_align == "CENTER"
        && child.layout_positioning != "ABSOLUTE")
        .then_some(child)
}

fn definitions(
    set: &FigNode,
    schema: &KiwiSchema,
    parent: &str,
    pos: usize,
    next: &mut impl FnMut() -> Value,
) -> (Vec<Value>, Ids, Ids) {
    let mut flat = Vec::new();
    flatten_node_tree(
        set,
        Some(parent.to_owned()),
        fractional_position(pos),
        &mut flat,
    );
    let ids: Ids = flat
        .iter()
        .map(|(n, _, _)| (n.id.clone(), next()))
        .collect();
    let mut props: BTreeMap<&str, (Value, Vec<&str>)> = BTreeMap::new();
    for symbol in &set.children {
        for (name, value) in &symbol.variant_properties {
            let (_, values) = props.entry(name).or_insert_with(|| (next(), Vec::new()));
            if !values.contains(&value.as_str()) {
                values.push(value);
            }
        }
    }
    let mut items = Vec::new();
    let mut paths = Ids::new();
    for (n, p, pos) in flat {
        let mut change =
            fig_node_to_new_node_change(n, p.as_deref(), &pos, schema, &HashSet::new());
        change["guid"] = ids[&n.id].clone();
        if n.id != set.id {
            change["parentIndex"]["guid"] = ids[p.as_ref().unwrap()].clone();
            // Desktop remaps GUIDs when it imports a component. If a path
            // reuses the symbol GUID, the path is remapped but overrideKey
            // is not, silently dropping instance size and radius overrides.
            let key = next();
            change["overrideKey"] = key.clone();
            paths.insert(n.id.clone(), key);
        }
        if set
            .children
            .iter()
            .filter_map(centered_label)
            .any(|label| label.id == n.id)
        {
            change["stackChildPrimaryGrow"] = json!(1.);
        }
        if n.id == set.id || n.node_type == "SYMBOL" {
            if let Some(key) = &n.component_key {
                set_figforge_plugin_data(change.as_object_mut().unwrap(), "variantKey", key);
            }
            change["componentKey"] = json!(stable_key(n, set));
            change["publishID"] = change["guid"].clone();
        }
        if n.id == set.id {
            change["isPublishable"] = json!(false);
            change["componentPropDefs"]=json!(props.iter().enumerate().map(|(i,(name,(id,_)))| json!({
                "id":id, "type":"VARIANT", "name":name, "sortPosition":fractional_position(i),
                "initialValue":{}, "varValue":{"dataType":"STRING","resolvedDataType":"STRING","value":{"textValue":""}}
            })).collect::<Vec<_>>());
            change["stateGroupPropertyValueOrders"] = json!(props
                .iter()
                .map(|(name, (_, values))| json!({"property":name,"values":values}))
                .collect::<Vec<_>>());
        } else if n.node_type == "SYMBOL" {
            change["isSymbolPublishable"] = json!(false);
            change["variantPropSpecs"] = json!(props
                .iter()
                .filter_map(|(name, (id, _))| n
                    .variant_properties
                    .get(*name)
                    .map(|v| json!({"propDefId":id,"value":v})))
                .collect::<Vec<_>>());
        }
        items.push(change);
    }
    (items, ids, paths)
}

fn bind(
    change: &mut Value,
    instance: &FigNode,
    master: &FigNode,
    symbol: Value,
    ids: &Ids,
    children: &HashMap<String, Value>,
) {
    let mapped = |n: &FigNode| {
        ids.get(&n.id)
            .cloned()
            .unwrap_or_else(|| parse_guid_to_value(&n.id))
    };
    let mut edits = Vec::new();
    // Figma resolves the main component again on paste. Its own dimensions
    // win unless the root override (not just INSTANCE.size) is present.
    let mut root = json!({"guidPath":{"guids":[mapped(master)]}});
    if instance.stroke_weight != master.stroke_weight {
        root["strokeWeight"] = json!(instance.stroke_weight);
    }
    if let (Some(label), Some(_)) = (centered_label(instance), centered_label(master)) {
        let margin = ((instance.width - label.width) / 2.).max(0.);
        if margin > 0. {
            root["stackHorizontalPadding"] = json!(margin);
            root["stackPaddingRight"] = json!(margin);
        }
    }
    if instance.width != master.width || instance.height != master.height {
        root["size"] = json!({"x":instance.width,"y":instance.height});
    }
    if instance.corner_radius != master.corner_radius {
        for key in [
            "cornerRadius",
            "rectangleTopLeftCornerRadius",
            "rectangleTopRightCornerRadius",
            "rectangleBottomLeftCornerRadius",
            "rectangleBottomRightCornerRadius",
        ] {
            root[key] = json!(instance.corner_radius);
        }
    }
    if root.as_object().unwrap().len() > 1 {
        edits.push(root);
    }
    let mut derived = Vec::new();
    let mut original = Vec::new();
    walk(master, &mut original);
    let mut actual = Vec::new();
    walk(instance, &mut actual);
    for (src, child) in original.iter().zip(actual) {
        let path = json!({"guids":[mapped(src)]});
        let mut edit = json!({"guidPath":path});
        let mut layout = json!({"guidPath":path,"size":{"x":child.width,"y":child.height},
            "transform":{"m00":1.,"m01":0.,"m02":child.x,"m10":0.,"m11":1.,"m12":child.y}});
        if let Some(text) = &child.text {
            edit["textData"] = json!({"characters":text.characters});
            if let Some(data) = children
                .get(&child.id)
                .and_then(|v| v.get("derivedTextData"))
            {
                layout["derivedTextData"] = data.clone();
            }
        }
        if (child.width != src.width || child.height != src.height)
            && centered_label(master).is_none()
        {
            edit["size"] = layout["size"].clone();
        }
        if edit.as_object().unwrap().len() > 1 {
            edits.push(edit);
        }
        derived.push(layout);
    }
    if let Some(entries) = change.get_mut("pluginData").and_then(Value::as_array_mut) {
        entries.retain(|e| {
            e["pluginID"] != "figforge"
                || !matches!(
                    e["key"].as_str(),
                    Some(
                        "role"
                            | "componentKey"
                            | "symbolId"
                            | "textOverrides"
                            | "fillToken"
                            | "strokeToken"
                    )
                )
        });
    }
    change["type"] = json!("INSTANCE");
    change["symbolData"] =
        json!({"symbolID":symbol,"symbolOverrides":edits,"uniformScaleFactor":1.0});
    change["derivedSymbolData"] = json!(derived);
    change["derivedSymbolDataLayoutVersion"] = json!(3);
}

pub(super) fn attach_sets(
    doc: &ParsedFigDocument,
    documents: &[ParsedFigDocument],
    flat: &[(&FigNode, Option<String>, String)],
    schema: &KiwiSchema,
    changes: &mut Vec<Value>,
    blobs: &mut Vec<Value>,
) {
    if !schema_message_has_field(schema, "NodeChange", "variantPropSpecs") {
        return;
    }
    let Some(canvas) = changes
        .iter()
        .find(|c| c["internalOnly"] == true)
        .and_then(|c| guid_value_to_string(&c["guid"]))
    else {
        return;
    };
    let mut groups = Vec::new();
    for source in std::iter::once(doc).chain(documents.iter().filter(|d| d.id != doc.id)) {
        for p in source.pages.iter().chain(&source.internal_sets) {
            sets(p, &mut groups);
        }
    }
    if groups.is_empty() {
        return;
    }
    let session = (1..)
        .find(|s| !changes.iter().any(|c| c["guid"]["sessionID"] == *s))
        .unwrap();
    let mut counter = 0;
    let mut next = || {
        counter += 1;
        json!({"sessionID":session,"localID":counter})
    };
    let mut emitted = HashMap::new();
    let mut remove = HashSet::new();
    let mut extra = Vec::new();
    let index: HashMap<_, _> = changes
        .iter()
        .enumerate()
        .filter_map(|(i, c)| Some((guid_value_to_string(&c["guid"])?, i)))
        .collect();
    for (n, _, _) in flat {
        if n.node_type != "INSTANCE" || remove.contains(&n.id) {
            continue;
        }
        let Some((group, master)) = find_variant(n, &groups) else {
            continue;
        };
        let mut template = Vec::new();
        walk(master, &mut template);
        let mut visible = Vec::new();
        walk(n, &mut visible);
        if template.len() != visible.len()
            || template
                .iter()
                .zip(&visible)
                .any(|(a, b)| a.node_type != b.node_type)
        {
            continue;
        }
        let pos = emitted.len();
        let (ids, paths) = emitted
            .entry((&group.doc_id, &group.id))
            .or_insert_with(|| {
                let (items, ids, paths) = definitions(group, schema, &canvas, pos, &mut next);
                extra.extend(items);
                (ids, paths)
            });
        let mut children = HashMap::new();
        for c in visible {
            remove.insert(c.id.clone());
            children.insert(c.id.clone(), changes[index[&c.id]].clone());
        }
        let out = &mut changes[index[&n.id]];
        bind(out, n, master, ids[&master.id].clone(), paths, &children);
        if n.name.is_empty() || n.name == master.name {
            out["name"] = json!(group.name);
        } else {
            out["name"] = json!(n.name);
        }
    }
    if extra.is_empty() {
        return;
    }
    changes.retain(|c| !guid_value_to_string(&c["guid"]).is_some_and(|id| remove.contains(&id)));
    let mut normalized = normalize_node_changes_for_real_figma(&extra);
    normalized.retain(|c| c["type"] != "CANVAS" && c["type"] != "DOCUMENT");
    super::super::text_layout::add_text_layout(&mut normalized, blobs);
    changes.extend(normalized);
    sort_node_changes_by_guid(changes);
}

// Materialize the editable view only. Saving maps descendants back to their
// override paths rather than making them independent children of INSTANCE.
pub(in crate::figma) fn expand_instances(
    pages: &mut [FigNode],
    internal: &[FigNode],
    raw: &HashMap<String, &Value>,
) {
    let mut groups = Vec::new();
    for p in pages.iter().chain(internal) {
        sets(p, &mut groups);
    }
    if groups.is_empty() {
        return;
    }
    let masters: HashMap<_, _> = groups
        .iter()
        .flat_map(|g| &g.children)
        .filter(|n| n.node_type == "SYMBOL")
        .map(|n| (n.id.clone(), n.clone()))
        .collect();
    let mut serial = 0;
    let mut pending: Vec<_> = pages.iter_mut().collect();
    while let Some(n) = pending.pop() {
        if !n.children.is_empty() {
            pending.extend(&mut n.children);
            continue;
        }
        let Some(change) = raw.get(&n.id).filter(|c| c["type"] == "INSTANCE") else {
            continue;
        };
        let Some(link) = &mut n.instance_ref else {
            continue;
        };
        let Some(master) = link.symbol_id.as_ref().and_then(|id| masters.get(id)) else {
            continue;
        };
        link.component_key = master.component_key.clone();
        link.component_name = Some(master.name.clone());
        n.component_key = master.component_key.clone();
        n.variant_properties = master.variant_properties.clone();
        if change.get("cornerRadius").is_none() {
            n.corner_radius = master.corner_radius;
        }
        if change.get("fillPaints").is_none() {
            n.fills = master.fills.clone();
        }
        if change.get("strokePaints").is_none() {
            n.strokes = master.strokes.clone();
        }
        if change.get("stackMode").is_none() {
            n.auto_layout = master.auto_layout.clone();
        }
        let overrides = &change["symbolData"]["symbolOverrides"];
        link.overrides.clear();
        n.children = master.children.clone();
        let mut layers: Vec<_> = n.children.iter_mut().collect();
        while let Some(c) = layers.pop() {
            let id = parse_guid_to_value(&c.id);
            let key = raw
                .get(&c.id)
                .and_then(|r| r.get("overrideKey"))
                .unwrap_or(&id);
            for edits in [overrides, &change["derivedSymbolData"]] {
                for edit in edits.as_array().into_iter().flatten() {
                    if edit["guidPath"]["guids"][0] != *key {
                        continue;
                    }
                    if let (Some(t), Some(chars)) =
                        (&mut c.text, edit["textData"]["characters"].as_str())
                    {
                        t.characters = chars.to_string();
                        link.overrides.insert(c.name.clone(), json!(chars));
                    }
                    c.width = edit["size"]["x"].as_f64().unwrap_or(c.width);
                    c.height = edit["size"]["y"].as_f64().unwrap_or(c.height);
                    c.x = edit["transform"]["m02"].as_f64().unwrap_or(c.x);
                    c.y = edit["transform"]["m12"].as_f64().unwrap_or(c.y);
                }
            }
            loop {
                serial += 1;
                c.id = format!("20000000:{serial}");
                if !raw.contains_key(&c.id) {
                    break;
                }
            }
            layers.extend(&mut c.children);
        }
        if let Some(label) = centered_label(master) {
            if raw
                .get(&label.id)
                .and_then(|c| c["stackChildPrimaryGrow"].as_f64())
                == Some(1.)
            {
                if let Some(layout) = &n.auto_layout {
                    let c = &mut n.children[0];
                    c.x = layout.padding_left;
                    c.width = (n.width - layout.padding_left - layout.padding_right).max(0.);
                }
            }
        }
    }
}

pub(super) fn update_saved_instances(
    doc: &ParsedFigDocument,
    changes: &mut Vec<Value>,
    mutated: &HashSet<String>,
) {
    let mut groups = Vec::new();
    for p in doc.pages.iter().chain(&doc.internal_sets) {
        sets(p, &mut groups);
    }
    if groups.is_empty() {
        return;
    }
    let mut virtual_ids = HashSet::new();
    let paths: Ids = changes
        .iter()
        .filter_map(|c| {
            Some((
                guid_value_to_string(&c["guid"])?,
                c.get("overrideKey")?.clone(),
            ))
        })
        .collect();
    for c in changes.iter_mut().filter(|c| c["type"] == "INSTANCE") {
        let Some(n) = guid_value_to_string(&c["guid"]).and_then(|id| find_node(doc, &id)) else {
            continue;
        };
        let Some((_, master)) = find_variant(n, &groups) else {
            continue;
        };
        let mut children = Vec::new();
        walk(n, &mut children);
        if mutated.contains(&n.id) || children.iter().any(|node| mutated.contains(&node.id)) {
            bind(
                c,
                n,
                master,
                parse_guid_to_value(&master.id),
                &paths,
                &HashMap::new(),
            );
        }
        virtual_ids.extend(children.iter().map(|n| n.id.clone()));
    }
    changes
        .retain(|c| !guid_value_to_string(&c["guid"]).is_some_and(|id| virtual_ids.contains(&id)));
}
