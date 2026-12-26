use super::*;
use crate::editor::{
    components::{detach_instance, instantiate_symbol_in_doc, switch_instance_variant},
    create_blank_document, execute_transaction,
    history::EditorHistoryStore,
    ops::{find_node_mut, EditorOp, NodePatch},
    undo_document, TransactionRequest,
};
use crate::figma::parser::{
    find_node, parse_fig_bytes_with_archive, parse_figma_clipboard, DocumentRole, RawFigArchive,
};
use crate::figma::roundtrip::{export_nodes_to_figma_clipboard, export_workspace_clipboard, serialize_document_to_fig_bytes};
use serde_json::json;
use std::collections::HashSet;

const HOME: &str = "20:100";
const PIX: &str = "20:200";

fn open(bytes: &[u8]) -> (ParsedFigDocument, RawFigArchive) {
    parse_fig_bytes_with_archive(bytes, None, "Fluxo.fig".into(), DocumentRole::Screen).unwrap()
}

fn sample() -> (ParsedFigDocument, RawFigArchive) {
    open(include_bytes!("../../../tests/fixtures/figma/laranjapay.fig"))
}

/// The third screen of the sample, brought to the page of the others so that they can link to it.
const RECEIPT: &str = "20:300";

fn on_one_page() -> (ParsedFigDocument, RawFigArchive) {
    let (mut doc, raw) = sample();
    let page = doc.pages.iter().find(|p| p.children.iter().any(|c| c.id == HOME)).unwrap().id.clone();
    apply(&mut doc, vec![EditorOp::ReparentNode { node_id: RECEIPT.into(), new_parent_id: page, index: None }]).unwrap();
    (doc, raw)
}

/// Reopen the sample after adding raw Figma fields to one node.
fn with_raw(id: &str, fields: Value) -> (ParsedFigDocument, RawFigArchive) {
    let (doc, mut raw) = sample();
    let node = raw_node(&mut raw, id);
    for (key, value) in fields.as_object().unwrap() {
        node[key] = value.clone();
    }
    open(&save(&doc, Some(&raw), &[]))
}

fn raw_node<'a>(raw: &'a mut RawFigArchive, id: &str) -> &'a mut Value {
    let (session, local) = id.split_once(':').unwrap();
    raw.raw_message["nodeChanges"].as_array_mut().unwrap().iter_mut()
        .find(|n| n["guid"]["sessionID"].to_string() == session && n["guid"]["localID"].to_string() == local)
        .unwrap()
}

fn save(doc: &ParsedFigDocument, raw: Option<&RawFigArchive>, edited: &[String]) -> Vec<u8> {
    let edited: HashSet<_> = edited.iter().cloned().collect();
    serialize_document_to_fig_bytes(doc, raw, &edited, &HashSet::new()).unwrap()
}

fn apply(doc: &mut ParsedFigDocument, ops: Vec<EditorOp>) -> AppResult<Vec<String>> {
    let request = TransactionRequest {
        doc_id: doc.id.clone(), label: "Protótipo".into(), source: "user".into(), coalesce_key: None, ops,
    };
    execute_transaction(doc, &mut EditorHistoryStore::default(), &request).map(|r| r.outcome.mutated_node_ids)
}

fn links(id: &str, links: Vec<PrototypeLink>) -> EditorOp {
    EditorOp::UpdateNode {
        node_id: id.into(), patch: NodePatch { interactions: Some(links), ..Default::default() },
    }
}

fn navigate(to: &str) -> PrototypeLink {
    PrototypeLink {
        id: String::new(), trigger: "ON_CLICK".into(), action: "NAVIGATE".into(),
        destination_id: Some(to.into()), transition: "PUSH_FROM_RIGHT".into(), duration_ms: 250.0,
        easing: "INOUT_CUBIC".into(), timeout_ms: None, inherited: false, source: Value::Null,
    }
}

fn back() -> PrototypeLink {
    PrototypeLink { action: "BACK".into(), destination_id: None, transition: "INSTANT_TRANSITION".into(), ..navigate("") }
}

fn guid(id: &str) -> Value {
    let (session, local) = id.split_once(':').unwrap();
    json!({ "sessionID": session.parse::<u64>().unwrap(), "localID": local.parse::<u64>().unwrap() })
}

fn raw_link(action: Value) -> Value {
    json!({ "prototypeInteractions": [{
        "id": guid("7:70"), "event": { "interactionType": "ON_CLICK" }, "actions": [action],
    }] })
}

fn child(doc: &ParsedFigDocument, screen: &str) -> String {
    find_node(doc, screen).unwrap().children[0].id.clone()
}

/// First instance of a component set and its main component.
fn instance(doc: &ParsedFigDocument) -> &FigNode {
    find_node(doc, "20:210").unwrap()
}

#[test]
fn reads_figma_links_in_milliseconds_and_the_flow_name() {
    let (doc, _) = with_raw("20:110", raw_link(json!({
        "transitionNodeID": guid(PIX), "connectionType": "INTERNAL_NODE", "navigationType": "NAVIGATE",
        "transitionType": "DISSOLVE", "transitionDuration": 0.3, "easingType": "OUT_CUBIC",
    })));
    let link = &find_node(&doc, "20:110").unwrap().interactions[0];
    assert_eq!((link.id.as_str(), link.trigger.as_str(), link.action.as_str()), ("7:70", "ON_CLICK", "NAVIGATE"));
    assert_eq!(link.destination_id.as_deref(), Some(PIX));
    assert_eq!((link.transition.as_str(), link.duration_ms, link.easing.as_str()), ("DISSOLVE", 300.0, "OUT_CUBIC"));

    let (doc, _) = with_raw(HOME, json!({ "prototypeStartingPoint": { "name": "Pix", "description": "Envio", "position": "!" } }));
    let flow = find_node(&doc, HOME).unwrap().flow_start.clone().unwrap();
    assert_eq!((flow.name.as_str(), flow.description.as_str(), flow.position.as_str()), ("Pix", "Envio", "!"));
}

#[test]
fn deleted_figma_links_are_hidden_and_empty_destinations_are_not_ids() {
    let mut fields = raw_link(json!({ "connectionType": "BACK" }));
    fields["prototypeInteractions"][0]["isDeleted"] = json!(true);
    let (doc, _) = with_raw("20:110", fields);
    assert!(find_node(&doc, "20:110").unwrap().interactions.is_empty());
    // Figma writes the invalid GUID when no destination was chosen.
    let none = json!({ "sessionID": 4294967295u32, "localID": 4294967295u32 });
    let (doc, _) = with_raw("20:110", raw_link(json!({ "connectionType": "INTERNAL_NODE", "transitionNodeID": none })));
    assert_eq!(find_node(&doc, "20:110").unwrap().interactions[0].destination_id, None);
}

#[test]
fn new_links_and_flows_survive_saving_new_and_imported_files() {
    let (imported, raw) = sample();
    let mut blank = create_blank_document("Novo.fig".into(), DocumentRole::Screen, Some("mobile"));
    let first = blank.pages[0].children[0].id.clone();
    apply(&mut blank, vec![EditorOp::DuplicateNodes { node_ids: vec![first.clone()], offset_x: None, offset_y: None }]).unwrap();
    let second = blank.pages[0].children[1].id.clone();
    for (mut doc, raw, from, to) in [
        (imported, Some(raw), HOME.to_string(), PIX.to_string()), (blank, None, first, second),
    ] {
        let edited = apply(&mut doc, vec![
            links(&from, vec![navigate(&to)]), links(&to, vec![back()]),
            EditorOp::UpdateNode { node_id: from.clone(), patch: NodePatch {
                flow_start: Some(FlowStart { name: "Principal".into(), description: String::new(), position: String::new() }),
                ..Default::default()
            } },
        ]).unwrap();
        let (saved, _) = open(&save(&doc, raw.as_ref(), &edited));
        let start = find_node(&saved, &from).unwrap();
        let link = &start.interactions[0];
        assert!(!link.id.is_empty());
        assert_eq!((link.action.as_str(), link.destination_id.as_deref()), ("NAVIGATE", Some(to.as_str())));
        assert_eq!((link.transition.as_str(), link.duration_ms, link.easing.as_str()), ("PUSH_FROM_RIGHT", 250.0, "INOUT_CUBIC"));
        let flow = start.flow_start.as_ref().unwrap();
        assert_eq!(flow.name, "Principal");
        assert!(!flow.position.is_empty());
        assert_eq!(find_node(&saved, &to).unwrap().interactions[0].action, "BACK");
    }
}

#[test]
fn editing_a_link_keeps_the_figma_fields_the_editor_does_not_show() {
    let mut fields = raw_link(json!({
        "transitionNodeID": guid(PIX), "connectionType": "INTERNAL_NODE", "navigationType": "NAVIGATE",
        "transitionType": "DISSOLVE", "transitionDuration": 0.3, "easingType": "CUSTOM_CUBIC",
        "easingFunction": [0.1, 0.2, 0.3, 1.0], "transitionPreserveScroll": true,
    }));
    fields["prototypeInteractions"].as_array_mut().unwrap().push(json!({
        "id": guid("7:71"), "event": { "interactionType": "ON_HOVER" },
        "actions": [{ "connectionType": "INTERNAL_NODE", "navigationType": "OVERLAY", "transitionNodeID": guid(PIX) }],
    }));
    let (mut doc, raw) = with_raw("20:110", fields);
    let mut next = find_node(&doc, "20:110").unwrap().interactions.clone();
    assert_eq!(next[1].action, "OVERLAY");
    let overlay = next[1].source.clone();
    next[0].duration_ms = 600.0;
    let edited = apply(&mut doc, vec![links("20:110", next)]).unwrap();
    let (_, mut raw) = open(&save(&doc, Some(&raw), &edited));
    let saved = &raw_node(&mut raw, "20:110")["prototypeInteractions"];
    let action = &saved[0]["actions"][0];
    assert_eq!(action["transitionPreserveScroll"], true);
    assert_eq!(action["easingFunction"].as_array().unwrap().len(), 4);
    assert!((action["transitionDuration"].as_f64().unwrap() - 0.6).abs() < 1e-6);
    assert_eq!(saved[1], overlay);
}

#[test]
fn removing_every_link_and_the_flow_clears_the_saved_file() {
    let mut fields = raw_link(json!({ "connectionType": "BACK" }));
    fields["prototypeStartingPoint"] = json!({ "name": "Pix", "position": "!" });
    let (mut doc, raw) = with_raw(HOME, fields);
    let edited = apply(&mut doc, vec![EditorOp::UpdateNode { node_id: HOME.into(), patch: NodePatch {
        interactions: Some(vec![]), clear_flow_start: true, ..Default::default()
    } }]).unwrap();
    let (saved, _) = open(&save(&doc, Some(&raw), &edited));
    let home = find_node(&saved, HOME).unwrap();
    assert!(home.interactions.is_empty());
    assert_eq!(home.flow_start, None);
}

#[test]
fn duplicated_screens_link_to_each_other_with_new_ids_and_no_second_flow() {
    let (mut doc, raw) = on_one_page();
    let (a, b) = (child(&doc, HOME), child(&doc, PIX));
    let screen3 = RECEIPT;
    apply(&mut doc, vec![
        links(&a, vec![navigate(PIX)]), links(&b, vec![navigate(screen3), back()]),
        EditorOp::UpdateNode { node_id: HOME.into(), patch: NodePatch {
            flow_start: Some(FlowStart { name: "Pix".into(), description: String::new(), position: String::new() }),
            ..Default::default()
        } },
    ]).unwrap();
    let edited = apply(&mut doc, vec![EditorOp::DuplicateNodes {
        node_ids: vec![HOME.into(), PIX.into()], offset_x: None, offset_y: None,
    }]).unwrap();
    let (saved, _) = open(&save(&doc, Some(&raw), &edited));
    let (home, pix) = (find_node(&saved, &edited[0]).unwrap(), find_node(&saved, &edited[1]).unwrap());
    let first = &home.children[0].interactions[0];
    assert_eq!(first.destination_id.as_deref(), Some(edited[1].as_str()));
    assert_ne!(first.id, find_node(&doc, &a).unwrap().interactions[0].id);
    // A destination outside the copied screens stays the same.
    assert_eq!(pix.children[0].interactions[0].destination_id.as_deref(), Some(screen3));
    assert_eq!(pix.children[0].interactions[1].action, "BACK");
    assert_eq!(home.flow_start, None);
}

#[test]
fn clipboard_keeps_links_between_copied_screens_and_drops_the_others() {
    let (mut doc, raw) = on_one_page();
    let (a, b) = (child(&doc, HOME), child(&doc, PIX));
    apply(&mut doc, vec![links(&a, vec![navigate(PIX)]), links(&b, vec![navigate(RECEIPT), back()])]).unwrap();
    let html = export_nodes_to_figma_clipboard(&doc, &[HOME.into(), PIX.into()], Some(&raw)).unwrap().html;
    let pasted = parse_figma_clipboard(&html, None).unwrap();
    assert_eq!(find_node(&pasted, &a).unwrap().interactions[0].destination_id.as_deref(), Some(PIX));
    // The number could belong to an unrelated layer in the file that receives the paste.
    let kept: Vec<_> = find_node(&pasted, &b).unwrap().interactions.iter().map(|l| l.action.as_str()).collect();
    assert_eq!(kept, ["BACK"]);
}

#[test]
fn undo_restores_the_previous_links() {
    let (mut doc, _) = sample();
    let mut history = EditorHistoryStore::default();
    let request = TransactionRequest {
        doc_id: doc.id.clone(), label: "Ligar".into(), source: "user".into(), coalesce_key: None,
        ops: vec![links(HOME, vec![navigate(PIX)])],
    };
    execute_transaction(&mut doc, &mut history, &request).unwrap();
    assert_eq!(find_node(&doc, HOME).unwrap().interactions.len(), 1);
    undo_document(&mut doc, &mut history).unwrap();
    assert!(find_node(&doc, HOME).unwrap().interactions.is_empty());
}

#[test]
fn rejects_missing_destinations_nested_layers_and_unknown_actions_without_changing_the_document() {
    let (mut doc, _) = sample();
    let nested = child(&doc, PIX);
    let unknown = PrototypeLink { action: "OVERLAY".into(), ..navigate(PIX) };
    let empty = PrototypeLink { destination_id: None, ..navigate(PIX) };
    for bad in [navigate("9:999"), navigate(&nested), unknown, empty] {
        assert!(apply(&mut doc, vec![links(HOME, vec![bad])]).is_err());
        assert!(find_node(&doc, HOME).unwrap().interactions.is_empty());
    }
    let flow = FlowStart { name: "Pix".into(), description: String::new(), position: String::new() };
    let nested_flow = EditorOp::UpdateNode { node_id: nested, patch: NodePatch { flow_start: Some(flow), ..Default::default() } };
    assert!(apply(&mut doc, vec![nested_flow]).is_err());
}

#[test]
fn a_link_to_a_deleted_screen_does_not_block_other_edits() {
    let (mut doc, _) = sample();
    apply(&mut doc, vec![links(HOME, vec![navigate(PIX)])]).unwrap();
    apply(&mut doc, vec![EditorOp::DeleteNodes { node_ids: vec![PIX.into()] }]).unwrap();
    let mut next = find_node(&doc, HOME).unwrap().interactions.clone();
    next.push(back());
    apply(&mut doc, vec![links(HOME, next)]).unwrap();
    assert_eq!(find_node(&doc, HOME).unwrap().interactions.len(), 2);
}

#[test]
fn instances_follow_their_component_until_they_get_their_own_links() {
    let (mut doc, _) = on_one_page();
    let symbol = {
        let mut node = find_node(&doc, "20:110").unwrap().clone();
        node.id = "50:1".into();
        node.node_type = "SYMBOL".into();
        node.interactions = vec![PrototypeLink { id: "50:9".into(), ..navigate(PIX) }];
        node.children.clear();
        node
    };
    doc.pages[0].children.push(symbol.clone());
    let source = doc.id.clone();
    let id = instantiate_symbol_in_doc(&mut doc, HOME, &symbol, &source, 0.0, 0.0).unwrap();
    assert!(find_node(&doc, &id).unwrap().interactions[0].inherited);

    let own = PrototypeLink { inherited: true, ..navigate(RECEIPT) };
    apply(&mut doc, vec![links(&id, vec![own, PrototypeLink { inherited: false, ..back() }])]).unwrap();
    assert!(find_node(&doc, &id).unwrap().interactions.iter().all(|l| !l.inherited));
    apply(&mut doc, vec![links(&id, vec![])]).unwrap();
    let restored = &find_node(&doc, &id).unwrap().interactions;
    assert_eq!((restored.len(), restored[0].inherited), (1, true));

    detach_instance(&mut doc, &id).unwrap();
    assert!(!find_node(&doc, &id).unwrap().interactions[0].inherited);
}

#[test]
fn figma_instances_inherit_and_override_links_through_a_save() {
    let (doc, raw) = sample();
    // The clipboard export turns the sample into native instances with a component set.
    let ids = [HOME.to_string(), PIX.to_string()];
    let ds = crate::figma::showcase::generate_showcase_ds_fig().unwrap();
    let (library, _) = parse_fig_bytes_with_archive(&ds, None, "DS".into(), DocumentRole::DesignSystem).unwrap();
    let html = export_workspace_clipboard(&doc, &ids, Some(&raw), &[library]).unwrap().html;
    let (doc, mut raw) = crate::figma::parser::parse_figma_clipboard_with_archive(&html, None).unwrap();
    let master = instance(&doc).instance_ref.as_ref().unwrap().symbol_id.clone().unwrap();
    raw_node(&mut raw, &master)["prototypeInteractions"] = raw_link(json!({
        "connectionType": "INTERNAL_NODE", "transitionNodeID": guid(HOME),
    }))["prototypeInteractions"].clone();
    let (mut opened, raw) = open(&save(&doc, Some(&raw), &[]));
    let link = &instance(&opened).interactions[0];
    assert_eq!((link.destination_id.as_deref(), link.inherited), (Some(HOME), true));

    // Any other edit must not freeze the inherited link on the instance.
    let id = instance(&opened).id.clone();
    let edited = apply(&mut opened, vec![EditorOp::UpdateNode {
        node_id: id.clone(), patch: NodePatch { opacity: Some(0.5), ..Default::default() },
    }]).unwrap();
    let (same, mut after) = open(&save(&opened, Some(&raw), &edited));
    assert!(instance(&same).interactions[0].inherited);
    let root = override_key(&mut after, &master);
    assert!(at(&overrides(&mut after, &id), &root).get("prototypeInteractions").is_none());

    // Own links on the instance and on one of its layers.
    let label = instance(&opened).children[0].id.clone();
    let edited = apply(&mut opened, vec![links(&id, vec![back()]), links(&label, vec![navigate(HOME)])]).unwrap();
    let (saved, _) = open(&save(&opened, Some(&raw), &edited));
    assert_eq!(instance(&saved).interactions[0].action, "BACK");
    assert!(!instance(&saved).interactions[0].inherited);
    let inner = &instance(&saved).children[0].interactions[0];
    assert_eq!((inner.destination_id.as_deref(), inner.inherited), (Some(HOME), false));
}

#[test]
fn switching_variants_keeps_the_links_of_the_instance() {
    let (app, _) = sample();
    let ds = crate::figma::showcase::generate_showcase_ds_fig().unwrap();
    let (library, _) = parse_fig_bytes_with_archive(&ds, None, "DS".into(), DocumentRole::DesignSystem).unwrap();
    let mut docs = [app, library];
    apply(&mut docs[0], vec![links("20:210", vec![navigate(HOME)])]).unwrap();
    switch_instance_variant(&mut docs, 0, "20:210", &HashMap::from([
        ("variant".into(), "Danger".into()), ("size".into(), "md".into()),
    ])).unwrap();
    assert_eq!(find_node_mut(&mut docs[0], "20:210").unwrap().interactions[0].destination_id.as_deref(), Some(HOME));
}

/// The exact operations sent by `PrototypePanel.tsx` and `App.tsx`. The interface tests simulate
/// the backend, so this is the check that both sides agree on the format.
#[test]
fn accepts_the_operations_sent_by_the_interface() {
    let (mut doc, _) = sample();
    let page = doc.pages.iter().find(|p| p.children.iter().any(|c| c.id == HOME)).unwrap().id.clone();
    let mut run = |ops: Value| {
        let request: TransactionRequest = serde_json::from_value(json!({
            "docId": doc.id, "label": "Protótipo", "source": "user", "ops": ops
        })).unwrap();
        execute_transaction(&mut doc, &mut EditorHistoryStore::default(), &request).unwrap().outcome
    };

    let created = run(json!([{ "op": "create_node", "parentId": page, "spec": {
        "nodeType": "FRAME", "name": "Tela 7", "x": 2820, "y": 0, "width": 390, "height": 700, "clipsContent": true,
        "fills": [{ "paintType": "SOLID", "visible": true, "opacity": 1, "color": { "r": 1, "g": 1, "b": 1, "a": 1 },
            "imageHash": null, "boundVariable": null }]
    } }])).primary_selected_id.unwrap();
    run(json!([{ "op": "update_node", "nodeId": HOME, "patch": { "interactions": [{
        "id": "", "trigger": "ON_CLICK", "action": "NAVIGATE", "destinationId": created,
        "transition": "INSTANT_TRANSITION", "durationMs": 300, "easing": "OUT_CUBIC", "inherited": false
    }] } }]));
    run(json!([{ "op": "update_node", "nodeId": HOME, "patch": { "flowStart": { "name": "Fluxo 1" } } }]));
    let copy = run(json!([{ "op": "duplicate_nodes", "nodeIds": [HOME], "offsetX": 900, "offsetY": 0 }]))
        .primary_selected_id.unwrap();
    run(json!([{ "op": "update_node", "nodeId": HOME, "patch": { "clearFlowStart": true } }]));

    let ids: Vec<_> = screens(&doc).iter().map(|s| s.id.clone()).collect();
    assert!(ids.contains(&created) && ids.contains(&copy));
    let copied = find_node(&doc, &copy).unwrap();
    assert_eq!(copied.interactions[0].destination_id.as_deref(), Some(created.as_str()));
    assert_eq!(find_node(&doc, HOME).unwrap().flow_start, None);
    let sent = serde_json::to_value(copied).unwrap();
    assert_eq!(sent["interactions"][0]["durationMs"], 300.0);
}

/// The sample with native instances and their component set, as Figma saves them.
fn native() -> (ParsedFigDocument, RawFigArchive) {
    let (doc, raw) = sample();
    let ds = crate::figma::showcase::generate_showcase_ds_fig().unwrap();
    let (library, _) = parse_fig_bytes_with_archive(&ds, None, "DS".into(), DocumentRole::DesignSystem).unwrap();
    let html = export_workspace_clipboard(&doc, &[HOME.into(), PIX.into()], Some(&raw), &[library]).unwrap().html;
    crate::figma::parser::parse_figma_clipboard_with_archive(&html, None).unwrap()
}

/// The same file with the component set on the page of the screens, where it can be edited.
fn native_with_set() -> (ParsedFigDocument, RawFigArchive) {
    let (doc, mut raw) = native();
    let (_, master, ..) = family(&doc, &raw);
    let set = guid_to_string(&raw_node(&mut raw, &master)["parentIndex"]["guid"]).unwrap();
    let page = doc.pages.iter().find(|p| find_in(p, &instance(&doc).id).is_some()).unwrap().id.clone();
    raw_node(&mut raw, &set)["parentIndex"]["guid"] = guid(&page);
    open(&save(&doc, Some(&raw), &[]))
}

fn to_variant(id: &str, trigger: &str) -> PrototypeLink {
    PrototypeLink { action: "SWAP_STATE".into(), trigger: trigger.into(), transition: "DISSOLVE".into(), ..navigate(id) }
}

#[test]
fn a_variant_swap_with_its_trigger_and_interval_survives_a_save() {
    let (mut doc, raw) = native_with_set();
    let (_, master, other, layer) = family(&doc, &raw);
    let wait = PrototypeLink { timeout_ms: Some(4000.0), ..to_variant(&other, "AFTER_TIMEOUT") };
    let mut edited = apply(&mut doc, vec![links(&master, vec![wait]), links(&layer, vec![to_variant(&other, "ON_HOVER")])]).unwrap();
    edited.push(master.clone());
    let (mut opened, mut raw) = open(&save(&doc, Some(&raw), &edited));
    let saved = &raw_node(&mut raw, &master)["prototypeInteractions"][0];
    assert_eq!(saved["event"], json!({ "interactionType": "AFTER_TIMEOUT", "transitionTimeout": 4.0 }));
    assert_eq!(saved["actions"][0]["navigationType"], "SWAP_STATE");
    assert_eq!(saved["actions"][0]["transitionNodeID"], guid(&other));
    let link = find_node(&opened, &master).unwrap().interactions[0].clone();
    assert_eq!((link.trigger.as_str(), link.timeout_ms, link.destination_id.as_deref()), ("AFTER_TIMEOUT", Some(4000.0), Some(other.as_str())));
    assert_eq!(find_node(&opened, &layer).unwrap().interactions[0].trigger, "ON_HOVER");

    let edited = apply(&mut opened, vec![links(&master, vec![PrototypeLink { timeout_ms: Some(1500.0), ..link.clone() }])]).unwrap();
    let (mut opened, mut raw) = open(&save(&opened, Some(&raw), &edited));
    assert_eq!(raw_node(&mut raw, &master)["prototypeInteractions"][0]["event"]["transitionTimeout"], 1.5);
    let link = find_node(&opened, &master).unwrap().interactions[0].clone();
    let edited = apply(&mut opened, vec![links(&master, vec![PrototypeLink { trigger: "ON_CLICK".into(), timeout_ms: None, ..link }])]).unwrap();
    let (_, mut raw) = open(&save(&opened, Some(&raw), &edited));
    assert_eq!(raw_node(&mut raw, &master)["prototypeInteractions"][0]["event"], json!({ "interactionType": "ON_CLICK" }));
}

#[test]
fn a_swap_only_accepts_variants_of_the_components_around_the_layer() {
    let (mut doc, raw) = native_with_set();
    let (id, master, other, layer) = family(&doc, &raw);
    for host in [&id, &master, &layer] {
        apply(&mut doc, vec![links(host, vec![to_variant(&other, "ON_CLICK")])]).unwrap();
    }
    let inner = find_node(&doc, &id).unwrap().children[0].id.clone();
    apply(&mut doc, vec![links(&inner, vec![to_variant(&other, "DRAG")])]).unwrap();
    let screen = crate::figma::prototype::screens(&doc).iter().find(|s| find_in(s, &id).is_some()).unwrap().id.clone();
    for (host, bad) in [
        (&screen, to_variant(&other, "ON_CLICK")),
        (&id, to_variant(&screen, "ON_CLICK")),
        (&id, to_variant("9:999", "ON_CLICK")),
        (&id, to_variant(&other, "ON_KEY_DOWN")),
        (&layer, to_variant(&other, "AFTER_TIMEOUT")),
        (&id, PrototypeLink { trigger: "ON_HOVER".into(), ..back() }),
    ] {
        let before = doc.clone();
        assert!(apply(&mut doc, vec![links(host, vec![bad.clone()])]).is_err(), "{bad:?}");
        assert_eq!(find_node(&doc, host).unwrap().interactions, find_node(&before, host).unwrap().interactions);
    }
}

/// GUIDs of an instance, its component, another variant and the first layer of the component.
fn family(doc: &ParsedFigDocument, raw: &RawFigArchive) -> (String, String, String, String) {
    let id = instance(doc).id.clone();
    let master = instance(doc).instance_ref.as_ref().unwrap().symbol_id.clone().unwrap();
    let changes = raw.raw_message["nodeChanges"].as_array().unwrap();
    let find = |test: &dyn Fn(&Value) -> bool| guid_to_string(&changes.iter().find(|c| test(c)).unwrap()["guid"]).unwrap();
    let set = &changes.iter().find(|c| c["guid"] == guid(&master)).unwrap()["parentIndex"]["guid"];
    let other = find(&|c| c["type"] == "SYMBOL" && &c["parentIndex"]["guid"] == set && c["guid"] != guid(&master));
    let layer = find(&|c| c["parentIndex"]["guid"] == guid(&master));
    (id, master, other, layer)
}

fn override_key(raw: &mut RawFigArchive, id: &str) -> Value {
    raw_node(raw, id).get("overrideKey").cloned().unwrap_or_else(|| guid(id))
}

fn swap(id: &str, to: &str) -> Value {
    json!({
        "id": guid(id), "isDeleted": false, "stateManagementVersion": 1, "event": { "interactionType": "ON_CLICK" },
        "actions": [{ "connectionType": "INTERNAL_NODE", "navigationType": "SWAP_STATE", "transitionNodeID": guid(to),
            "transitionType": "SMART_ANIMATE", "transitionDuration": 0.5, "easingType": "OUT_CUBIC" }]
    })
}

fn deleted(mut link: Value) -> Value {
    link["isDeleted"] = json!(true);
    link
}

fn overrides(raw: &mut RawFigArchive, id: &str) -> Vec<Value> {
    raw_node(raw, id)["symbolData"]["symbolOverrides"].as_array().cloned().unwrap_or_default()
}

fn at<'a>(edits: &'a [Value], key: &Value) -> &'a Value {
    edits.iter().find(|e| e["guidPath"]["guids"] == json!([key])).unwrap_or(&Value::Null)
}

fn fade(id: &str) -> EditorOp {
    EditorOp::UpdateNode { node_id: id.into(), patch: NodePatch { opacity: Some(0.5), ..Default::default() } }
}

#[test]
fn editing_an_instance_keeps_every_override_figma_saved() {
    let (doc, mut raw) = native();
    let (id, master, other, layer) = family(&doc, &raw);
    let (root, inner) = (override_key(&mut raw, &master), override_key(&mut raw, &layer));
    let own = json!([swap("60:1", &other), deleted(swap("60:2", &other))]);
    let node = raw_node(&mut raw, &id);
    node["prototypeInteractions"] = json!([own[0]]);
    node["name"] = json!("Botão"); // Figma keeps both names equal
    node["symbolData"]["symbolOverrides"] = json!([
        { "guidPath": { "guids": [root] }, "name": "Botão", "prototypeInteractions": own },
        { "guidPath": { "guids": [inner] }, "prototypeInteractions": [deleted(swap("60:3", &other))] },
        { "guidPath": { "guids": [inner, guid("70:1")] }, "name": "Camada de outra instância", "visible": false },
    ]);
    let (mut opened, mut raw) = open(&save(&doc, Some(&raw), &[]));
    let before = overrides(&mut raw, &id);
    let edited = apply(&mut opened, vec![fade(&id)]).unwrap();
    let (_, mut after) = open(&save(&opened, Some(&raw), &edited));
    let after = overrides(&mut after, &id);
    for edit in &before {
        let saved = after.iter().find(|e| e["guidPath"] == edit["guidPath"]).expect("the override is still there");
        for (key, value) in edit.as_object().unwrap() {
            assert_eq!(&saved[key], value, "{key}");
        }
    }
}

#[test]
fn overrides_that_only_change_one_field_are_read_over_the_component() {
    let (doc, mut raw) = native();
    let (id, _, other, layer) = family(&doc, &raw);
    let inner = override_key(&mut raw, &layer);
    raw_node(&mut raw, &layer)["prototypeInteractions"] = json!([swap("60:1", &other)]);
    raw_node(&mut raw, &id)["symbolData"]["symbolOverrides"] = json!([{ "guidPath": { "guids": [inner] },
        "prototypeInteractions": [{ "id": guid("60:1"), "isDeleted": false, "actions": [{ "transitionDuration": 0.25 }] }] }]);
    let (opened, _) = open(&save(&doc, Some(&raw), &[]));
    let link = &instance(&opened).children[0].interactions[0];
    assert_eq!((link.action.as_str(), link.transition.as_str(), link.duration_ms), ("SWAP_STATE", "SMART_ANIMATE", 250.0));
    assert_eq!((link.destination_id.as_deref(), link.inherited), (Some(other.as_str()), false));
}

#[test]
fn a_copy_of_the_component_links_on_the_instance_is_still_inherited() {
    let (doc, mut raw) = native();
    let (id, master, other, _) = family(&doc, &raw);
    let list = json!([swap("60:1", &other)]);
    raw_node(&mut raw, &master)["prototypeInteractions"] = list.clone();
    raw_node(&mut raw, &id)["prototypeInteractions"] = list.clone();
    let (mut opened, raw) = open(&save(&doc, Some(&raw), &[]));
    assert!(instance(&opened).interactions[0].inherited);
    let edited = apply(&mut opened, vec![fade(&id)]).unwrap();
    let (_, mut after) = open(&save(&opened, Some(&raw), &edited));
    let was = raw_node(&mut raw.clone(), &id)["prototypeInteractions"].clone();
    assert_eq!(raw_node(&mut after, &id)["prototypeInteractions"], was);
}

#[test]
fn an_outdated_copy_of_the_component_links_does_not_become_an_own_link() {
    let (doc, mut raw) = native();
    let (id, master, other, _) = family(&doc, &raw);
    raw_node(&mut raw, &master)["prototypeInteractions"] = json!([swap("60:2", &other)]);
    raw_node(&mut raw, &id)["prototypeInteractions"] = json!([swap("60:1", &other)]);
    let (opened, _) = open(&save(&doc, Some(&raw), &[]));
    let link = &instance(&opened).interactions[0];
    assert_eq!((link.id.as_str(), link.inherited), ("60:2", true));
}

#[test]
fn own_links_of_an_instance_survive_in_a_file_that_never_came_from_figma() {
    let (mut doc, _) = on_one_page();
    let mut symbol = find_node(&doc, "20:110").unwrap().clone();
    symbol.id = "50:1".into();
    symbol.node_type = "SYMBOL".into();
    symbol.instance_ref = None;
    symbol.children.clear();
    let page = doc.pages.iter().position(|p| p.children.iter().any(|c| c.id == HOME)).unwrap();
    doc.pages[page].children.push(symbol.clone());
    let source = doc.id.clone();
    let id = instantiate_symbol_in_doc(&mut doc, HOME, &symbol, &source, 0.0, 0.0).unwrap();
    apply(&mut doc, vec![links(&id, vec![navigate(PIX)])]).unwrap();
    let (saved, _) = open(&save(&doc, None, &[]));
    let link = &find_node(&saved, &id).unwrap().interactions[0];
    assert_eq!((link.destination_id.as_deref(), link.inherited), (Some(PIX), false));
}

#[test]
fn own_links_of_an_instance_are_saved_where_figma_resolves_them() {
    let (doc, mut raw) = native();
    let (id, master, other, layer) = family(&doc, &raw);
    let (root, inner) = (override_key(&mut raw, &master), override_key(&mut raw, &layer));
    raw_node(&mut raw, &master)["prototypeInteractions"] = json!([swap("60:1", &other)]);
    raw_node(&mut raw, &layer)["prototypeInteractions"] = json!([swap("60:2", &other)]);
    let (mut opened, raw) = open(&save(&doc, Some(&raw), &[]));
    let label = instance(&opened).children[0].id.clone();
    let edited = apply(&mut opened, vec![links(&id, vec![back()]), links(&label, vec![])]).unwrap();
    let (saved, mut after) = open(&save(&opened, Some(&raw), &edited));

    let edits = overrides(&mut after, &id);
    let list = at(&edits, &root)["prototypeInteractions"].as_array().unwrap();
    let state: Vec<_> = list.iter().map(|l| (l["actions"][0]["connectionType"].clone(), l["isDeleted"] == true)).collect();
    // The link of the component is turned off explicitly, as Figma does.
    assert_eq!(state, [(json!("BACK"), false), (json!("INTERNAL_NODE"), true)]);
    assert_eq!(at(&edits, &inner)["prototypeInteractions"][0]["isDeleted"], true);
    assert_eq!(instance(&saved).interactions.len(), 1);
    assert!(instance(&saved).children[0].interactions.is_empty());

    // Going back to the component clears the override.
    let mut saved = saved;
    let edited = apply(&mut saved, vec![links(&id, vec![])]).unwrap();
    let (restored, mut raw) = open(&save(&saved, Some(&after), &edited));
    assert!(instance(&restored).interactions[0].inherited);
    assert!(at(&overrides(&mut raw, &id), &root).get("prototypeInteractions").is_none());
}

#[test]
fn copied_and_duplicated_instances_keep_their_own_links() {
    let (doc, raw) = native();
    let (id, _, other, _) = family(&doc, &raw);
    let mut doc = doc;
    let label = instance(&doc).children[0].id.clone();
    let to_variant = read_link(&swap("60:1", &other));
    let screen = screens(&doc).into_iter().find(|s| find_node_in(s, &id)).unwrap().id.clone();
    find_node_mut(&mut doc, &id).unwrap().interactions = vec![to_variant];
    let edited = apply(&mut doc, vec![links(&label, vec![back()])]).unwrap();

    let html = export_nodes_to_figma_clipboard(&doc, &[id.clone()], Some(&raw)).unwrap().html;
    let (pasted, pasted_raw) = crate::figma::parser::parse_figma_clipboard_with_archive(&html, None).unwrap();
    let target = instance(&pasted).interactions[0].destination_id.clone().unwrap();
    let variant = pasted_raw.raw_message["nodeChanges"].as_array().unwrap().iter()
        .find(|c| c["guid"] == guid(&target)).expect("the variant travels with the instance");
    assert_eq!(variant["type"], "SYMBOL");
    assert_eq!(instance(&pasted).children[0].interactions[0].action, "BACK");

    let copy = apply(&mut doc, vec![EditorOp::DuplicateNodes {
        node_ids: vec![screen], offset_x: Some(900.0), offset_y: None,
    }]).unwrap();
    let edited: Vec<_> = edited.into_iter().chain(copy.clone()).chain([id]).collect();
    let (saved, _) = open(&save(&doc, Some(&raw), &edited));
    fn count(node: &FigNode) -> usize { node.interactions.len() + node.children.iter().map(count).sum::<usize>() }
    assert_eq!(count(find_node(&saved, &copy[0]).unwrap()), 2);
}

fn find_node_in(node: &FigNode, id: &str) -> bool {
    node.id == id || node.children.iter().any(|child| find_node_in(child, id))
}

#[test]
fn a_link_cannot_leave_its_page_because_figma_would_not_accept_it() {
    let (mut doc, _) = sample();
    let page = doc.pages.iter().position(|p| p.children.iter().any(|c| c.id == HOME)).unwrap();
    let mut far = find_node(&doc, PIX).unwrap().clone();
    far.id = "90:1".into();
    far.children.clear();
    let other = (page + 1) % doc.pages.len();
    doc.pages[other].children.push(far);
    assert!(apply(&mut doc, vec![links(HOME, vec![navigate("90:1")])]).is_err());
    assert!(apply(&mut doc, vec![links(HOME, vec![navigate(PIX)])]).is_ok());
}

#[test]
fn editing_a_field_saved_as_an_override_updates_the_override() {
    let (doc, mut raw) = native();
    let (id, master, ..) = family(&doc, &raw);
    let root = override_key(&mut raw, &master);
    let paint = |r: f64| json!([{ "type": "SOLID", "visible": true, "opacity": 1.0, "blendMode": "NORMAL",
        "color": { "r": r, "g": 0.0, "b": 0.0, "a": 1.0 } }]);
    let node = raw_node(&mut raw, &id);
    node["fillPaints"] = paint(0.25);
    node["symbolData"]["symbolOverrides"] = json!([{ "guidPath": { "guids": [root] }, "name": "Antes",
        "fillPaints": paint(0.25), "cornerRadius": 99.0, "rectangleTopLeftCornerRadius": 99.0 }]);
    let (mut opened, raw) = open(&save(&doc, Some(&raw), &[]));
    let mut fills = instance(&opened).fills.clone();
    fills[0].color.as_mut().unwrap().r = 1.0;
    let radius = find_node(&opened, &master).or_else(|| opened.internal_sets.iter().find_map(|s| find_in(s, &master)))
        .unwrap().corner_radius;
    let edited = apply(&mut opened, vec![EditorOp::UpdateNode { node_id: id.clone(), patch: NodePatch {
        name: Some("Depois".into()), fills: Some(fills), corner_radius: Some(radius), ..Default::default()
    } }]).unwrap();
    let (_, mut after) = open(&save(&opened, Some(&raw), &edited));
    let edits = overrides(&mut after, &id);
    let edit = at(&edits, &root);
    assert_eq!(edit["name"], "Depois");
    assert_eq!(edit["fillPaints"][0]["color"]["r"], 1.0);
    // Back to the radius of the component, so no corner may keep the old one.
    assert!(edit.get("cornerRadius").is_none() && edit.get("rectangleTopLeftCornerRadius").is_none());
}

#[test]
fn live_controls_survive_inserting_real_library_instances_and_reopening() {
    let library = crate::figma::shadcn_kit::generate_shadcn_design_system_fig().unwrap();
    let (ds, _) = parse_fig_bytes_with_archive(&library, None, "Biblioteca.ds.fig".into(), DocumentRole::DesignSystem).unwrap();
    let mut doc = create_blank_document("Controles".into(), DocumentRole::Screen, None);
    let frame = doc.pages[0].children[0].id.clone();
    let mut controls = Vec::new();
    for name in ["switch", "checkbox", "tabs", "input", "select", "textarea"] {
        let key = format!("shadcn:{name}");
        let symbol = ds.pages[2].children.iter().find(|n| n.component_key.as_ref() == Some(&key)).unwrap();
        let id = instantiate_symbol_in_doc(&mut doc, &frame, symbol, &ds.id, 20., 0.).unwrap();
        apply(&mut doc, vec![EditorOp::UpdateNode {
            node_id: id.clone(), patch: NodePatch { live_control: Some(true), ..Default::default() },
        }]).unwrap();
        controls.push((id, key));
    }
    let (reopened, _) = open(&save(&doc, None, &[]));
    for (id, key) in controls {
        let node = find_node(&reopened, &id).unwrap();
        assert_eq!(node.live_control, Some(true));
        let link = node.instance_ref.as_ref().unwrap();
        assert!(link.component_key.as_ref().unwrap().starts_with(&key));
    }
}

#[test]
fn conditional_mode_and_expression_sources_survive_native_kiwi_and_unrelated_edits() {
    let alias = json!({"dataType":"ALIAS","value":{"alias":{"guid":guid("7:100")}}});
    let number = json!({"dataType":"FLOAT","value":{"floatValue":1.0}});
    let expression = |name: &str| json!({"dataType":"EXPRESSION","value":{"expressionValue":{
        "expressionFunction":name, "expressionArguments":[alias,number]
    }}});
    let mut fields = raw_link(json!({
        "connectionType":"SET_VARIABLE", "targetVariable":{"id":{"guid":guid("7:100")}},
        "targetVariableData":expression("ADDITION")
    }));
    fields["prototypeInteractions"][0]["actions"].as_array_mut().unwrap().push(json!({
        "connectionType":"CONDITIONAL","conditionalActions":[
            {"condition":expression("EQUALS"),"actions":[{
                "connectionType":"SET_VARIABLE_MODE","targetVariableSetID":{"guid":guid("7:90")},"targetVariableModeID":guid("7:91")
            }]},
            {"actions":[{"connectionType":"INTERNAL_NODE","navigationType":"NAVIGATE","transitionNodeID":guid(PIX)}]}
        ]
    }));
    let mut doc = create_blank_document("Estado".into(), DocumentRole::Screen, None);
    let frame = &mut doc.pages[0].children[0];
    frame.interactions = read_links(&fields);
    let (mut reopened, archive) = open(&save(&doc, None, &[]));
    let id = reopened.pages[0].children[0].id.clone();
    let edited = apply(&mut reopened, vec![EditorOp::UpdateNode {
        node_id: id.clone(), patch: NodePatch { name: Some("Início".into()), ..Default::default() },
    }]).unwrap();
    let (after, _) = open(&save(&reopened, Some(&archive), &edited));
    let link = &find_node(&after, &id).unwrap().interactions[0];
    assert_eq!(link.action, "MULTIPLE");
    assert_eq!(link.source, fields["prototypeInteractions"][0]);
}
