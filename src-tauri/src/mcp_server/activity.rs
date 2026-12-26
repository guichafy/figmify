//! Project-scoped activity. Keep only known tool names, validated document
//! references and bounded numeric metadata, never raw prompts or tool results.
use super::*;
use serde_json::Map;
use std::collections::VecDeque;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Call {
    tool: String,
    source: &'static str,
    duration_ms: u64,
    ok: bool,
    doc_id: Option<String>,
    node_ids: Vec<String>,
    payload: Map<String, Value>,
}

#[derive(Default)]
pub(crate) struct Session {
    pub(super) external: Option<super::external::Server>,
    calls: VecDeque<Call>,
}

#[derive(Serialize)]
pub(crate) struct Activity {
    enabled: bool,
    calls: Vec<Call>,
}

#[tauri::command]
pub(crate) fn mcp_activity(state: tauri::State<'_, crate::ManagedAppState>) -> Activity {
    let ws = state.workspace.lock();
    Activity {
        enabled: ws.mcp.external.is_some(),
        calls: ws.mcp.calls.iter().cloned().collect(),
    }
}

pub(super) fn record(
    ws: &mut WorkspaceState,
    source: &'static str,
    tool: &str,
    args: &Value,
    start: std::time::Instant,
    ok: bool,
    changed: bool,
) {
    static TOOLS: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| {
        let mut names = session_tool_names(true);
        names.extend(code_tool_names());
        names
    });
    let Some(known) = TOOLS.iter().find(|x| x.as_str() == tool) else {
        return;
    };
    let doc = ws
        .documents
        .iter()
        .find(|d| args["docId"].as_str() == Some(&d.id));
    let mut node_ids = Vec::new();
    let mut payload = Map::new();
    if let Some(doc) = doc {
        if changed {
            if let Some(history) = ws.history.by_doc.get(&doc.id) {
                for id in history.last_ai_node_ids.iter().take(12) {
                    if !node_ids.contains(id) && find_node(doc, id).is_some() {
                        node_ids.push(id.clone());
                    }
                }
            }
        }
        for key in ["nodeId", "parentId"] {
            if let Some(id) = args[key].as_str().filter(|id| find_node(doc, id).is_some()) {
                if !node_ids.iter().any(|v| v == id) {
                    node_ids.push(id.to_owned());
                }
                payload.insert(key.into(), json!(id));
            }
        }
    }
    for key in [
        "offset",
        "limit",
        "width",
        "height",
        "x",
        "y",
        "opacity",
        "cornerRadius",
        "fontSize",
    ] {
        if args[key].is_number() {
            payload.insert(key.into(), args[key].clone());
        }
    }
    for key in ["updates", "elements", "nodeIds"] {
        if let Some(items) = args[key].as_array() {
            payload.insert(format!("{key}Count"), json!(items.len()));
        }
    }
    if let Some(args) = args.as_object() {
        payload.insert("argumentCount".into(), json!(args.len()));
    }
    let item = Call {
        tool: known.clone(),
        source,
        duration_ms: start.elapsed().as_millis() as u64,
        ok,
        doc_id: doc.map(|d| d.id.clone()),
        node_ids,
        payload,
    };
    ws.mcp.calls.push_front(item);
    ws.mcp.calls.truncate(100);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_discards_free_form_fields_and_unknown_tools() {
        let mut ws = WorkspaceState::initialize_with_sample();
        let args = json!({"docId":ws.documents[1].id,"nodeId":ws.documents[1].pages[0].children[0].id,
            "name":"private text","extra":{"label":"private text"},"width":42});
        for _ in 0..103 {
            record(
                &mut ws,
                "canvas",
                "update_node",
                &args,
                std::time::Instant::now(),
                true,
                false,
            );
        }
        record(
            &mut ws,
            "canvas",
            "private text",
            &args,
            std::time::Instant::now(),
            false,
            false,
        );
        assert_eq!(ws.mcp.calls.len(), 100);
        let newest = json!(ws.mcp.calls.front());
        assert_eq!(newest["nodeIds"][0], args["nodeId"]);
        assert_eq!(newest["payload"]["width"], 42);
        assert!(!serde_json::to_string(&ws.mcp.calls)
            .unwrap()
            .contains("private text"));
    }
}
