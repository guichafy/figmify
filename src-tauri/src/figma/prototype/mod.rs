//! Prototype links between screens (`prototypeInteractions`) and flow starting points.
//!
//! - Every link keeps its original Kiwi interaction in `source`. Only the fields of a link the
//!   editor understands (`EDITABLE`) are patched, so overlays, conditionals and custom
//!   springs created in Figma survive edits, duplication and copies.
//! - An `INSTANCE` always repeats its resolved links, `inherited` or not. Only an override of the
//!   component root makes them its own, so inherited links must never become an override. Links of
//!   the layers of an instance only exist as overrides. An override entry may hold just the fields
//!   that differ from the component, and `isDeleted` turns a link off.

use crate::editor::ops::find_node_mut;
use crate::error::{AppError, AppResult};
use crate::figma::kiwi::KiwiSchema;
use crate::figma::parser::{find_node, FigNode, ParsedFigDocument};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrototypeLink {
    /// Empty until the editor stores a new link.
    #[serde(default)]
    pub id: String,
    /// Kiwi `InteractionType`, such as `ON_CLICK`.
    pub trigger: String,
    /// One of `EDITABLE`. Any other value names a preserved Figma action.
    pub action: String,
    #[serde(default)]
    pub destination_id: Option<String>,
    /// Kiwi `TransitionType`.
    pub transition: String,
    pub duration_ms: f64,
    /// Kiwi `EasingType`.
    pub easing: String,
    /// Wait of an `AFTER_TIMEOUT` link. `None` is the default of Figma.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub inherited: bool,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub source: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowStart {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Fractional order among the flows of a page.
    #[serde(default)]
    pub position: String,
}

/// Changes the variant of an instance, instead of the screen.
pub(crate) const SWAP: &str = "SWAP_STATE";
const EDITABLE: [&str; 3] = ["NAVIGATE", "BACK", SWAP];
/// Triggers that end with the gesture, so they can only show another variant for a moment.
const TEMPORARY: [&str; 2] = ["ON_HOVER", "ON_PRESS"];
const TRIGGERS: [&str; 6] = ["ON_CLICK", "DRAG", "MOUSE_ENTER", "MOUSE_LEAVE", "MOUSE_DOWN", "MOUSE_UP"];
const TIMEOUT: &str = "AFTER_TIMEOUT";

fn guid_to_string(value: &Value) -> Option<String> {
    let session = value["sessionID"].as_u64()?;
    // Figma stores "no destination" as an invalid GUID with every bit set.
    (session != u64::from(u32::MAX)).then(|| Some(format!("{session}:{}", value["localID"].as_u64()?)))?
}

fn guid_from_string(id: &str) -> Option<Value> {
    let (session, local) = id.split_once(':')?;
    Some(json!({ "sessionID": session.parse::<u64>().ok()?, "localID": local.parse::<u64>().ok()? }))
}

pub fn read_links(change: &Value) -> Vec<PrototypeLink> {
    let items = change["prototypeInteractions"].as_array();
    items.into_iter().flatten().filter(|item| item["isDeleted"] != true).map(read_link).collect()
}

/// Playback can choose any branch. Keep all reachable variants available without evaluating
/// variables here. Direct links may have been edited since their original Kiwi action was read.
pub(crate) fn visit_swap_targets(link: &PrototypeLink, visit: &mut impl FnMut(&str)) {
    fn actions(source: &Value, depth: usize, visit: &mut impl FnMut(&str)) {
        // Match the action list and nesting limits in prototypeState.ts.
        let Some(items) = source["actions"].as_array().filter(|items| items.len() <= 128) else { return };
        for action in items {
            match action["connectionType"].as_str() {
                Some("INTERNAL_NODE") if action["navigationType"] == SWAP => {
                    let target = &action["transitionNodeID"];
                    if let Some(id) = guid_to_string(target.get("guid").unwrap_or(target)) {
                        visit(&id);
                    }
                }
                Some("CONDITIONAL") if depth < 16 => {
                    if let Some(branches) = action["conditionalActions"].as_array().filter(|b| b.len() <= 128) {
                        for branch in branches {
                            actions(branch, depth + 1, visit);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    match link.action.as_str() {
        SWAP => {
            if let Some(id) = &link.destination_id {
                visit(id);
            }
        }
        "MULTIPLE" | "CONDITIONAL" => actions(&link.source, 0, visit),
        _ => {}
    }
}

fn read_link(source: &Value) -> PrototypeLink {
    let actions = source["actions"].as_array().map(Vec::as_slice).unwrap_or_default();
    let action = actions.first().unwrap_or(&Value::Null);
    let destination = guid_to_string(&action["transitionNodeID"]);
    let kind = match (actions.len(), action["connectionType"].as_str()) {
        (0, _) => "NONE",
        (1, Some("INTERNAL_NODE")) => action["navigationType"].as_str().unwrap_or("NAVIGATE"),
        (1, None) if destination.is_some() => action["navigationType"].as_str().unwrap_or("NAVIGATE"),
        (1, connection) => connection.unwrap_or("NONE"),
        _ => "MULTIPLE",
    };
    let text = |value: &Value, fallback: &str| value.as_str().unwrap_or(fallback).to_owned();
    PrototypeLink {
        id: guid_to_string(&source["id"]).unwrap_or_default(),
        timeout_ms: source["event"]["transitionTimeout"].as_f64()
            .filter(|_| source["event"]["interactionType"] == TIMEOUT)
            .map(|seconds| (seconds * 1000.0).round()),
        trigger: text(&source["event"]["interactionType"], "ON_CLICK"),
        action: kind.to_owned(),
        destination_id: destination,
        transition: text(&action["transitionType"], "INSTANT_TRANSITION"),
        // Kiwi stores f32 seconds. Rounding hides the noise of the conversion.
        duration_ms: (action["transitionDuration"].as_f64().unwrap_or(0.3) * 1000.0).round(),
        easing: text(&action["easingType"], "OUT_CUBIC"),
        inherited: false,
        source: source.clone(),
    }
}

pub fn read_flow(change: &Value) -> Option<FlowStart> {
    let start = change["prototypeStartingPoint"].as_object()?;
    let text = |key: &str| start.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    Some(FlowStart { name: text("name"), description: text("description"), position: text("position") })
}

/// Copies of a component's links, marked so that saving leaves them in the component.
pub(crate) fn inherit(links: &[PrototypeLink]) -> Vec<PrototypeLink> {
    links.iter().cloned().map(|link| PrototypeLink { inherited: true, ..link }).collect()
}

pub(crate) fn set_inherited(node: &mut FigNode, inherited: bool) {
    for link in &mut node.interactions {
        link.inherited = inherited;
    }
    for child in &mut node.children {
        set_inherited(child, inherited);
    }
}

const KEY: &str = "prototypeInteractions";

fn own(links: &[PrototypeLink]) -> Vec<PrototypeLink> {
    links.iter().cloned().map(|link| PrototypeLink { inherited: false, ..link }).collect()
}

fn merge(base: &Value, change: &Value) -> Value {
    match (base, change) {
        (Value::Object(base), Value::Object(change)) => {
            let mut out = base.clone();
            for (key, value) in change {
                let merged = match (key.as_str(), base.get(key), value) {
                    ("actions", Some(Value::Array(old)), Value::Array(new)) => Value::Array(
                        new.iter().enumerate().map(|(i, item)| merge(old.get(i).unwrap_or(&Value::Null), item)).collect(),
                    ),
                    (_, Some(old), _) => merge(old, value),
                    _ => value.clone(),
                };
                out.insert(key.clone(), merged);
            }
            Value::Object(out)
        }
        _ => change.clone(),
    }
}

/// Links of an override, completed with the fields it leaves to the component.
pub(super) fn resolve(component: &[PrototypeLink], edit: &Value) -> Vec<PrototypeLink> {
    edit[KEY].as_array().into_iter().flatten().filter(|item| item["isDeleted"] != true).map(|item| {
        let base = component.iter().find(|link| link.source["id"] == item["id"]);
        read_link(&base.map_or_else(|| item.clone(), |link| merge(&link.source, item)))
    }).collect()
}

/// Key of a component or of one of its layers in the override paths of an instance.
fn override_key(change: &Value) -> &Value {
    change.get("overrideKey").unwrap_or(&change["guid"])
}

fn root_override<'a>(instance: &'a Value, component: &Value) -> &'a Value {
    let edits = instance["symbolData"]["symbolOverrides"].as_array();
    let key = override_key(component);
    edits.into_iter().flatten()
        .find(|edit| edit["guidPath"]["guids"].as_array().is_some_and(|path| path.len() == 1 && &path[0] == key))
        .unwrap_or(&Value::Null)
}

pub(super) fn read_instance_links(instance: &Value, component: &Value) -> Vec<PrototypeLink> {
    let base = read_links(component);
    let edit = root_override(instance, component);
    match (edit.get(KEY), instance.get(KEY)) {
        // The list on the instance is only a copy, and it may be older than the component.
        (None, _) => inherit(&base),
        (Some(_), None) => resolve(&base, edit),
        (Some(_), Some(_)) => read_links(instance),
    }
}

/// Bring the links of a layer into its override, leaving it alone when they already match.
pub(super) fn write_override(edit: &mut Map<String, Value>, component: &[PrototypeLink], links: &[PrototypeLink]) {
    let base = own(component);
    let follows = !links.is_empty() && links.iter().all(|link| link.inherited);
    let next = if follows { base.clone() } else { own(links) };
    let saved = edit.get(KEY).cloned().unwrap_or_default();
    let current = if saved.is_array() { resolve(&base, &json!({ KEY: saved })) } else { base.clone() };
    // Figma does not keep the same order in both places.
    let same = |a: &[PrototypeLink], b: &[PrototypeLink]| a.len() == b.len() && a.iter().all(|link| b.contains(link));
    if same(&current, &next) {
        return;
    }
    if same(&next, &base) {
        edit.remove(KEY);
        return;
    }
    let mut items: Vec<Value> = next.iter().map(link_value).collect();
    let deleted = saved.as_array().into_iter().flatten().filter(|item| item["isDeleted"] == true).cloned();
    let disabled = base.iter().map(link_value).map(|mut item| {
        item["isDeleted"] = json!(true);
        item
    });
    for item in deleted.chain(disabled) {
        if !items.iter().any(|kept| kept["id"] == item["id"]) {
            items.push(item);
        }
    }
    edit.insert(KEY.into(), Value::Array(items));
}

/// Repeat the own links of each instance in the override of its component root, which is where
/// Figma resolves them from.
pub(super) fn sync_root_overrides(changes: &mut [Value], includes: impl Fn(&str) -> bool) {
    let components: HashMap<String, Value> = changes.iter().filter(|c| c["type"] == "SYMBOL")
        .filter_map(|c| Some((guid_to_string(&c["guid"])?, json!({ "guid": override_key(c), KEY: c[KEY] })))).collect();
    for change in changes.iter_mut().filter(|c| c["type"] == "INSTANCE") {
        if !guid_to_string(&change["guid"]).is_some_and(|id| includes(&id)) {
            continue;
        }
        let Some(component) = guid_to_string(&change["symbolData"]["symbolID"]).and_then(|id| components.get(&id)) else {
            continue;
        };
        let base = read_links(component);
        let links = if change.get(KEY).is_some() { read_links(change) } else { inherit(&base) };
        let mut edit = root_override(change, component).as_object().cloned()
            .unwrap_or_else(|| Map::from_iter([("guidPath".into(), json!({ "guids": [component["guid"]] }))]));
        write_override(&mut edit, &base, &links);
        let data = &mut change["symbolData"];
        if !data["symbolOverrides"].is_array() {
            data["symbolOverrides"] = json!([]);
        }
        let edits = data["symbolOverrides"].as_array_mut().unwrap();
        let place = edits.iter().position(|item| item["guidPath"] == edit["guidPath"]);
        match (place, edit.len() > 1) {
            (Some(i), true) => edits[i] = Value::Object(edit),
            (Some(i), false) => {
                edits.remove(i);
            }
            (None, true) => edits.insert(0, Value::Object(edit)),
            (None, false) => {}
        }
    }
}

fn link_value(link: &PrototypeLink) -> Value {
    let mut out = if link.source.is_object() {
        link.source.clone()
    } else {
        json!({ "event": { "interactionType": link.trigger }, "actions": [{}] })
    };
    if let Some(id) = guid_from_string(&link.id) {
        out["id"] = id;
    }
    let before = read_link(&out);
    if !EDITABLE.contains(&link.action.as_str()) {
        return out;
    }
    let is_new = link.source.is_null();
    if is_new || (&before.trigger, before.timeout_ms) != (&link.trigger, link.timeout_ms) {
        out["event"]["interactionType"] = json!(link.trigger);
        out["event"].as_object_mut().expect("a prototype event is an object").remove("transitionTimeout");
        if let Some(wait) = link.timeout_ms.filter(|_| link.trigger == TIMEOUT) {
            out["event"]["transitionTimeout"] = json!(wait / 1000.0);
        }
    }
    let action = &mut out["actions"][0];
    if is_new || (&before.action, &before.destination_id) != (&link.action, &link.destination_id) {
        let fields = action.as_object_mut().expect("a prototype action is an object");
        fields.remove("transitionNodeID");
        fields.remove("navigationType");
        let destination = link.destination_id.as_deref().and_then(guid_from_string);
        if link.action == "BACK" {
            fields.insert("connectionType".into(), json!("BACK"));
        } else {
            fields.insert("connectionType".into(), json!("INTERNAL_NODE"));
            fields.insert("navigationType".into(), json!(link.action));
            if let Some(id) = destination {
                fields.insert("transitionNodeID".into(), id);
            }
        }
    }
    if is_new || before.transition != link.transition {
        action["transitionType"] = json!(link.transition);
        // This flag would override the transition the person has just chosen.
        action.as_object_mut().unwrap().remove("transitionShouldSmartAnimate");
    }
    if is_new || before.duration_ms != link.duration_ms {
        action["transitionDuration"] = json!(link.duration_ms / 1000.0);
    }
    if is_new || before.easing != link.easing {
        action["easingType"] = json!(link.easing);
        action.as_object_mut().unwrap().remove("easingFunction");
    }
    out
}

/// Bring the links and the flow of `node` into its `NodeChange`, leaving it alone when they match.
pub(super) fn write(change: &mut Map<String, Value>, node: &FigNode, schema: &KiwiSchema) {
    let supports = |field: &str| {
        schema.definitions.iter().any(|d| d.name == "NodeChange" && d.fields.iter().any(|f| f.name == field))
    };
    if supports("prototypeInteractions") {
        write_links(change, &node.interactions);
    }
    if supports("prototypeStartingPoint") {
        let saved = change.get("prototypeStartingPoint").cloned().unwrap_or_default();
        match &node.flow_start {
            None => {
                change.remove("prototypeStartingPoint");
            }
            Some(flow) if read_flow(&json!({ "prototypeStartingPoint": saved })).as_ref() != Some(flow) => {
                change.insert("prototypeStartingPoint".into(), json!(flow));
            }
            Some(_) => {}
        }
    }
}

pub(super) fn write_links(change: &mut Map<String, Value>, links: &[PrototypeLink]) {
    let own = own(links);
    let saved = change.get(KEY).cloned().unwrap_or_default();
    if read_links(&json!({ KEY: saved })) == own {
        return;
    }
    let mut items: Vec<Value> = own.iter().map(link_value).collect();
    // Deleted entries are Figma's own history. The editor never shows them.
    items.extend(saved.as_array().into_iter().flatten().filter(|item| item["isDeleted"] == true).cloned());
    change.insert(KEY.into(), Value::Array(items));
}

/// Rewrite every destination inside raw interactions, including nested conditional actions.
pub(super) fn remap_value(value: &mut Value, target: &impl Fn(&str) -> Option<Value>) {
    match value {
        Value::Object(fields) => {
            for (key, field) in fields {
                if key == "transitionNodeID" {
                    if let Some(id) = guid_to_string(field).and_then(|id| target(&id)) {
                        *field = id;
                    }
                } else {
                    remap_value(field, target);
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|item| remap_value(item, target)),
        _ => {}
    }
}

/// Point the links of a copied tree to the copied layers and give each link its own ID.
/// Inherited links still belong to the component, so changing them would make them own links.
pub(crate) fn remap(node: &mut FigNode, ids: &HashMap<String, String>, next: &mut u64) {
    for link in node.interactions.iter_mut().filter(|link| !link.inherited) {
        link.id = format!("1:{next}");
        *next += 1;
        if let Some(id) = link.destination_id.as_ref().and_then(|id| ids.get(id)) {
            link.destination_id = Some(id.clone());
        }
        remap_value(&mut link.source, &|id| guid_from_string(ids.get(id)?));
        if link.source.is_object() {
            link.source["id"] = guid_from_string(&link.id).unwrap_or_default();
        }
    }
    for child in &mut node.children {
        remap(child, ids, next);
    }
}

/// Remove links to layers that were not copied. Their GUID may belong to an unrelated layer in
/// the file that receives the paste.
pub(super) fn keep_copied_destinations(changes: &mut [Value]) {
    let copied: HashSet<String> = changes.iter().filter_map(|c| guid_to_string(&c["guid"])).collect();
    fn leaves(value: &Value, copied: &HashSet<String>) -> bool {
        match value {
            Value::Object(fields) => fields.iter().any(|(key, field)| match key.as_str() {
                "transitionNodeID" => guid_to_string(field).is_some_and(|id| !copied.contains(&id)),
                _ => leaves(field, copied),
            }),
            Value::Array(items) => items.iter().any(|item| leaves(item, copied)),
            _ => false,
        }
    }
    let filter = |change: &mut Value| {
        let Some(items) = change.get_mut("prototypeInteractions").and_then(Value::as_array_mut) else { return };
        items.retain(|item| !leaves(item, &copied));
        if items.is_empty() {
            change.as_object_mut().unwrap().remove("prototypeInteractions");
        }
    };
    for change in changes {
        filter(change);
        if let Some(edits) = change.get_mut("symbolData").and_then(|d| d.get_mut("symbolOverrides")).and_then(Value::as_array_mut) {
            edits.iter_mut().for_each(filter);
        }
    }
}

/// Top-level frames, including the ones organized in sections, in canvas order.
pub fn screens(doc: &ParsedFigDocument) -> Vec<&FigNode> {
    doc.pages.iter().flat_map(page_screens).collect()
}

fn page_screens(page: &FigNode) -> Vec<&FigNode> {
    fn collect<'a>(parent: &'a FigNode, out: &mut Vec<&'a FigNode>) {
        for node in &parent.children {
            match node.node_type.as_str() {
                "SECTION" => collect(node, out),
                "FRAME" | "SYMBOL" | "INSTANCE" => out.push(node),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    collect(page, &mut out);
    out
}

/// Validate and store the links and the flow of one layer. Nothing changes on error.
pub(crate) fn update(
    doc: &mut ParsedFigDocument,
    node_id: &str,
    links: Option<&[PrototypeLink]>,
    flow: Option<&FlowStart>,
) -> AppResult<()> {
    let node = find_node(doc, node_id)
        .ok_or_else(|| AppError::NotFound(format!("Node '{node_id}' not found")))?;
    let screens = screens(doc);
    let is_screen = |id: &str| screens.iter().any(|screen| screen.id == id);
    // Figma only connects screens of the same page.
    let nearby = doc.pages.iter().find(|page| find_in(page, node_id).is_some()).map(page_screens).unwrap_or_default();
    let is_target = |id: &str| nearby.iter().any(|screen| screen.id == id);

    let variants = variants_around(doc, node_id);

    let mut stored = None;
    if let Some(links) = links {
        if node.node_type == "CANVAS" {
            return Err(AppError::InvalidInput("Escolha uma camada para criar a ligação.".into()));
        }
        // A link that was already broken must not block edits to the others.
        for link in links.iter().filter(|link| !node.interactions.contains(link)) {
            let known = node.interactions.iter().find(|old| !link.id.is_empty() && old.id == link.id);
            let same_target = known.is_some_and(|old| {
                (&old.action, &old.destination_id, &old.source) == (&link.action, &link.destination_id, &link.source)
            });
            let valid = same_target || match link.action.as_str() {
                "NAVIGATE" => link.destination_id.as_deref().is_some_and(is_target),
                "SWAP_STATE" => link.destination_id.as_deref().is_some_and(|id| variants.contains(id)),
                "BACK" => true,
                _ => false,
            };
            if !valid {
                return Err(AppError::InvalidInput(if link.action == "SWAP_STATE" {
                    "Escolha uma variante do mesmo componente como destino da ligação.".into()
                } else {
                    "Escolha uma tela desta página como destino da ligação.".into()
                }));
            }
            let trigger = link.trigger.as_str();
            let valid = known.is_some_and(|old| old.trigger == link.trigger && old.action == link.action)
                || TRIGGERS.contains(&trigger)
                || (TEMPORARY.contains(&trigger) && link.action == "SWAP_STATE")
                || (trigger == TIMEOUT && (is_screen(node_id) || node.node_type == "SYMBOL"));
            if !valid {
                return Err(AppError::InvalidInput("Este gatilho não pode ser usado nesta camada ou com esta ação.".into()));
            }
        }
        let mut next = crate::editor::ops::next_local_counter_pub(doc);
        let mut list = links.to_vec();
        for link in &mut list {
            link.duration_ms = link.duration_ms.clamp(0.0, 10_000.0).round();
            link.timeout_ms = link.timeout_ms.filter(|_| link.trigger == TIMEOUT).map(|wait| wait.clamp(0.0, 60_000.0).round());
            if link.id.is_empty() {
                link.id = format!("1:{next}");
                next += 1;
            }
        }
        if list.is_empty() {
            list = component_links(doc, node);
        } else if !list.iter().all(|link| link.inherited) {
            // In Figma, the first own link replaces the whole list of the component.
            list.iter_mut().for_each(|link| link.inherited = false);
        }
        stored = Some(list);
    }

    let mut start = None;
    if let Some(flow) = flow {
        if !is_screen(node_id) {
            return Err(AppError::InvalidInput("Um fluxo só pode começar em uma tela.".into()));
        }
        let name = flow.name.trim();
        if name.is_empty() {
            return Err(AppError::InvalidInput("Dê um nome ao fluxo.".into()));
        }
        let mut flow = FlowStart { name: name.to_owned(), ..flow.clone() };
        if flow.position.is_empty() {
            let last = screens.iter().filter_map(|s| s.flow_start.as_ref()).map(|f| f.position.as_str()).max();
            flow.position = format!("{}O", last.unwrap_or_default());
        }
        start = Some(flow);
    }

    let node = find_node_mut(doc, node_id).expect("the layer was found above");
    if let Some(links) = stored {
        node.interactions = links;
    }
    if start.is_some() {
        node.flow_start = start;
    }
    Ok(())
}

fn find_in<'a>(node: &'a FigNode, id: &str) -> Option<&'a FigNode> {
    if node.id == id { return Some(node); }
    node.children.iter().find_map(|child| find_in(child, id))
}

/// Variants of every component set that contains the layer, directly or through an instance.
fn variants_around<'a>(doc: &'a ParsedFigDocument, id: &str) -> HashSet<&'a str> {
    fn trail<'a>(node: &'a FigNode, id: &str, out: &mut Vec<&'a FigNode>) -> bool {
        out.push(node);
        if node.id == id || node.children.iter().any(|child| trail(child, id, out)) {
            return true;
        }
        out.pop();
        false
    }
    let roots = || doc.pages.iter().chain(&doc.internal_sets);
    let mut layers = Vec::new();
    let _ = roots().any(|root| trail(root, id, &mut layers));
    let components: HashSet<&str> = layers.iter().filter_map(|node| match node.node_type.as_str() {
        "SYMBOL" => Some(node.id.as_str()),
        _ => node.instance_ref.as_ref()?.symbol_id.as_deref(),
    }).collect();
    let mut found = HashSet::new();
    let mut pending: Vec<&FigNode> = roots().collect();
    while let Some(node) = pending.pop() {
        if node.is_component_set && node.children.iter().any(|child| components.contains(child.id.as_str())) {
            found.extend(node.children.iter().filter(|child| child.node_type == "SYMBOL").map(|child| child.id.as_str()));
        }
        pending.extend(&node.children);
    }
    found
}

fn component_links(doc: &ParsedFigDocument, node: &FigNode) -> Vec<PrototypeLink> {
    let id = node.instance_ref.as_ref().filter(|_| node.node_type == "INSTANCE").and_then(|r| r.symbol_id.as_deref());
    let master = id.and_then(|id| doc.pages.iter().chain(&doc.internal_sets).find_map(|root| find_in(root, id)));
    master.map(|master| inherit(&master.interactions)).unwrap_or_default()
}

#[cfg(test)]
mod tests;
