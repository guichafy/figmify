//! Incremental imports in authorized Design turns. The index belongs to the
//! page so undo, deletion detection and saving all see the same revision.
use super::compose;
use crate::{
    acp::files,
    code_connect::CodeConnectEntry,
    editor::{
        compose::compose_frame_staged,
        library::execute_in_workspace,
        ops::{EditorOp, VariableUpdate},
        TransactionRequest,
    },
    figma::parser::{find_node, Conversion, ParsedFigDocument},
    workspace::WorkspaceState,
};
use serde_json::{json, Value};
use std::path::Path;

pub(super) fn input(tokens: bool) -> Value {
    let mut schema = if tokens {
        json!({"type":"object","properties":{
            "docId":{"type":"string"}, "parentId":{"type":"string"},
            "updates":{"type":"array","minItems":1,"maxItems":128,"items":{
                "type":"object","properties":{
                    "collectionName":{"type":"string"}, "variableName":{"type":"string"},
                    "valueType":{"type":"string","enum":["COLOR","FLOAT","STRING"]},
                    "modeValues":{"type":"object","additionalProperties":{}}
                },"required":["collectionName","variableName","valueType","modeValues"]
            }}
        },"required":["docId","parentId","updates"]})
    } else {
        compose::schema()["inputSchema"].take()
    };
    for field in ["key", "sourcePath", "sourceHash"] {
        schema["properties"][field] = json!({"type":"string","minLength":1,"maxLength":240});
        schema["required"]
            .as_array_mut()
            .unwrap()
            .push(json!(field));
    }
    schema
}

fn field<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args[key]
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 240 && !s.chars().any(char::is_control))
        .ok_or_else(|| format!("Invalid {key}"))
}

fn orphan(doc: &ParsedFigDocument, record: &Conversion) -> bool {
    if let Some(node) = &record.node_id {
        return find_node(doc, node).is_none();
    }
    record.variables.iter().any(|token| {
        !doc.variables
            .iter()
            .any(|v| format!("{}/{}", v.collection_name, v.name) == *token)
    })
}

fn checked_path(ws: &WorkspaceState, path: &str) -> bool {
    !Path::new(path).is_absolute()
        && !path.contains(['\\', '?', '#', ':'])
        && !path.split('/').any(|s| s.is_empty() || s.starts_with('.'))
        && ws
            .target_repo_path
            .as_deref()
            .is_some_and(|repo| files::scoped_entry(repo, path).is_ok_and(|f| f.is_file()))
}

fn suggest(ws: &mut WorkspaceState, doc: usize, id: &str, path: &str, export: &str) -> bool {
    let Some(frame) = find_node(&ws.documents[doc], id) else {
        return false;
    };
    let registry = &ws.active_ds().code_connect;
    if registry
        .find_match(frame.component_key.as_deref(), &frame.name)
        .is_some()
    {
        return false;
    }
    let scanned = ws
        .repo_scanned_components
        .iter()
        .find(|c| c.file_path == path && c.name == export);
    let entry = CodeConnectEntry {
        id: uuid::Uuid::new_v4().to_string(),
        figma_component_key: frame.component_key.clone(),
        figma_name_pattern: frame.name.clone(),
        component_name: export.into(),
        import_path: scanned.map_or_else(|| path.to_string(), |c| c.import_path.clone()),
        export_type: scanned.map_or_else(|| "named".into(), |c| c.export_type.clone()),
        storybook_id: None,
        prop_mappings: vec![],
        slots: vec![],
        notes: Some(format!("Origem · {path}")),
        source: "agent_suggested".into(),
    };
    ws.active_ds_mut().code_connect.upsert_entry(entry);
    true
}

pub(super) fn execute(
    ws: &mut WorkspaceState,
    tool: &str,
    args: &Value,
) -> Result<(String, bool), String> {
    let doc_id = field(args, "docId")?;
    let index = ws
        .documents
        .iter()
        .position(|d| d.id == doc_id)
        .ok_or("Document not found")?;
    let doc = &ws.documents[index];
    let records = || {
        doc.pages.iter().flat_map(|page| {
            page.conversions
                .iter()
                .flat_map(|entries| entries.iter())
                .map(move |(key, record)| (page, key, record))
        })
    };
    if tool == "conversion_status" {
        let mut items = records().map(|(page, key, record)| {
            json!({"key":key,"parentId":page.id,"kind":record.kind,"sourcePath":record.source_path,
                "sourceHash":record.source_hash,"nodeId":record.node_id,"orphan":orphan(doc,record),
                "sourceMissing":!checked_path(ws,&record.source_path)})
        }).collect::<Vec<_>>();
        items.sort_by(|a, b| a["key"].as_str().cmp(&b["key"].as_str()));
        return Ok((json!({"docId":doc_id,"items":items}).to_string(), false));
    }

    let key = field(args, "key")?;
    let path = field(args, "sourcePath")?;
    let hash = field(args, "sourceHash")?;
    let page_id = field(args, "parentId")?;
    if !checked_path(ws, path)
        || !hash
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b':'))
    {
        return Err("Use a regular project source file and a compact source hash".into());
    }
    let page = doc
        .pages
        .iter()
        .find(|p| p.id == page_id && !p.locked)
        .ok_or("Select an unlocked page")?;
    let export = match tool {
        "upsert_screen"
            if key.starts_with("route:/") && !key.contains(['?', '#']) && !key.contains("://") =>
        {
            None
        }
        "upsert_variables" if key == format!("tokens:{path}") => None,
        "upsert_component" if path.ends_with(".tsx") || path.ends_with(".jsx") => Some(
            key.strip_prefix(path)
                .and_then(|s| s.strip_prefix('#'))
                .filter(|s| {
                    s.starts_with(|c: char| c.is_ascii_uppercase())
                        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                })
                .ok_or("Expected sourcePath#ExportName")?,
        ),
        _ => return Err("Use route:/path, tokens:sourcePath or sourcePath#ExportName".into()),
    };
    let old = records().find(|(_, k, _)| *k == key);
    let mut replace_id = None;
    if let Some((owner, _, record)) = old {
        if owner.id != page_id || record.kind != tool {
            return Err("Key is already assigned to another page or type".into());
        }
        if !orphan(doc, record) {
            replace_id = record.node_id.clone();
            if record.source_hash == hash && record.source_path == path {
                let linked = export
                    .zip(replace_id.as_deref())
                    .is_some_and(|(name, id)| suggest(ws, index, id, path, name));
                return Ok((
                    json!({"key":key,"nodeId":replace_id,"unchanged":true,"linkSuggested":linked})
                        .to_string(),
                    linked,
                ));
            }
        }
    }
    let mut record = Conversion {
        kind: tool.into(),
        source_path: path.into(),
        source_hash: hash.into(),
        node_id: None,
        variables: vec![],
    };
    let mut ops = vec![];
    if tool == "upsert_variables" {
        let updates: Vec<VariableUpdate> =
            serde_json::from_value(args["updates"].clone()).map_err(|_| "Invalid updates")?;
        if !(1..=128).contains(&updates.len()) {
            return Err("Expected 1–128 variables".into());
        }
        for u in &updates {
            if u.variable_name.trim().is_empty()
                || u.collection_name.trim().is_empty()
                || u.mode_values.is_empty()
                || u.mode_values.len() > 16
                || u.mode_values.iter().any(|(name, v)| {
                    name.trim().is_empty()
                        || !match u.value_type.as_str() {
                            "COLOR" => v.as_str().is_some_and(|s| {
                                s.is_ascii() && crate::editor::ops::parse_hex_color(s).is_some()
                            }),
                            "FLOAT" => v.is_number(),
                            "STRING" => v.is_string(),
                            _ => false,
                        }
                })
            {
                return Err("Invalid variable or mode value".into());
            }
            record
                .variables
                .push(format!("{}/{}", u.collection_name, u.variable_name));
        }
        ops.push(EditorOp::UpdateDocumentVariables {
            updates,
            create_missing: true,
        });
    } else {
        let (id, _, staged) =
            compose_frame_staged(&ws.documents, index, page_id, ws.active_ds(), args)?;
        let frame = find_node(&staged, &id).ok_or("Missing frame")?.clone();
        let target = replace_id.clone().unwrap_or(id);
        ops.push(EditorOp::ImportFrame {
            page_id: page.id.clone(),
            frame: Box::new(frame),
            replace_id,
        });
        if export.is_some() {
            ops.push(EditorOp::CreateComponent {
                node_id: target.clone(),
                name: None,
            });
        }
        record.node_id = Some(target);
    }
    let node_id = record.node_id.clone();
    ops.push(EditorOp::RecordConversion {
        page_id: page.id.clone(),
        key: key.into(),
        record,
    });
    execute_in_workspace(
        &mut ws.documents,
        &mut ws.history,
        &TransactionRequest {
            doc_id: doc_id.into(),
            label: "Agente: Sincronizar código com o Canvas".into(),
            source: "ai_mcp".into(),
            coalesce_key: None,
            ops,
        },
    )
    .map_err(|e| e.to_string())?;
    let linked = export
        .zip(node_id.as_deref())
        .is_some_and(|(name, id)| suggest(ws, index, id, path, name));
    Ok((
        json!({"key":key,"nodeId":node_id,"unchanged":false,"linkSuggested":linked}).to_string(),
        true,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{
        create_blank_document,
        library::{redo_in_workspace, undo_in_workspace},
    };
    use crate::figma::{
        parser::{parse_fig_bytes_with_archive, DocumentRole},
        roundtrip::serialize_document_to_fig_bytes,
    };
    use crate::mcp_server::{dispatch, Access};

    #[test]
    fn design_only_conversions_are_idempotent_reversible_and_survive_reopening() {
        let repo = tempfile::tempdir().unwrap();
        files::write_scoped_file(
            repo.path(),
            "src/Buy.tsx",
            "export function Buy() {return null}",
        )
        .unwrap();
        let mut ws = WorkspaceState::empty();
        ws.target_repo_path = Some(repo.path().into());
        let doc = create_blank_document("Page.fig".into(), DocumentRole::Screen, None);
        let id = doc.id.clone();
        let mut args = json!({"docId":id,"parentId":doc.pages[0].id,"name":"Buy",
            "sourcePath":"src/Buy.tsx","sourceHash":"a1","key":"src/Buy.tsx#Buy",
            "width":200,"height":100,"elements":[{"nodeType":"TEXT","text":"Order","width":80,"height":32}]});
        ws.documents.push(doc);
        for tool in [
            "upsert_component",
            "upsert_screen",
            "upsert_variables",
            "conversion_status",
        ] {
            assert!(dispatch(&mut ws, tool, &args, Access::ReadOnly).is_err());
            assert!(dispatch(&mut ws, tool, &args, Access::Standalone).is_err());
        }
        let run = |ws: &mut WorkspaceState, tool: &str, args: &Value| {
            let (text, changed) = dispatch(ws, tool, args, Access::Canvas).unwrap();
            (serde_json::from_str::<Value>(&text).unwrap(), changed)
        };
        let (one, changed) = run(&mut ws, "upsert_component", &args);
        assert!(changed && one["linkSuggested"] == true);
        let symbol = one["nodeId"].as_str().unwrap();
        let key = find_node(&ws.documents[0], symbol)
            .unwrap()
            .component_key
            .clone();
        assert!(key.is_some());
        assert_eq!(
            ws.active_ds()
                .code_connect
                .find_match(key.as_deref(), "Buy")
                .unwrap()
                .import_path,
            "src/Buy.tsx"
        );
        assert!(!repo.path().join(".figmify").exists());
        assert!(!run(&mut ws, "upsert_component", &args).1);
        args["sourceHash"] = json!("a2");
        args["width"] = json!(240);
        assert_eq!(run(&mut ws, "upsert_component", &args).0["nodeId"], symbol);
        assert_eq!(
            find_node(&ws.documents[0], symbol).unwrap().component_key,
            key
        );
        undo_in_workspace(&mut ws.documents, &mut ws.history, &id).unwrap();
        assert_eq!(find_node(&ws.documents[0], symbol).unwrap().width, 200.);
        assert_eq!(
            run(&mut ws, "conversion_status", &args).0["items"][0]["sourceHash"],
            "a1"
        );
        redo_in_workspace(&mut ws.documents, &mut ws.history, &id).unwrap();
        assert_eq!(find_node(&ws.documents[0], symbol).unwrap().width, 240.);
        args["key"] = json!("route:/checkout");
        assert!(run(&mut ws, "upsert_screen", &args).1);
        assert!(!run(&mut ws, "upsert_screen", &args).1);
        assert_eq!(ws.documents[0].pages[0].children.len(), 3);
        args["key"] = json!("tokens:src/Buy.tsx");
        args["updates"] = json!([{"collectionName":"Shop","variableName":"color/action","valueType":"COLOR","modeValues":{"light":"#FFFFFF","dark":"#000000"}}]);
        assert!(run(&mut ws, "upsert_variables", &args).1);
        assert!(!run(&mut ws, "upsert_variables", &args).1);
        assert_eq!(ws.documents[0].variables.len(), 1);
        let bytes = serialize_document_to_fig_bytes(
            &ws.documents[0],
            None,
            &Default::default(),
            &Default::default(),
        )
        .unwrap();
        ws.documents[0] =
            parse_fig_bytes_with_archive(&bytes, None, "Page.fig".into(), DocumentRole::Screen)
                .unwrap()
                .0;
        args["docId"] = json!(ws.documents[0].id);
        let status = run(&mut ws, "conversion_status", &args).0;
        assert_eq!(status["items"].as_array().unwrap().len(), 3);
        assert!(
            status["items"]
                .as_array()
                .unwrap()
                .iter()
                .all(|row| row["orphan"] == false),
            "{status}"
        );
        args["sourcePath"] = json!("../Buy.tsx");
        assert!(dispatch(&mut ws, "upsert_component", &args, Access::Canvas).is_err());
    }
}
