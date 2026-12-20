use super::*;

fn read_context(ws: &mut WorkspaceState, args: &Value) -> Value {
    let (text, mutated) = try_execute(ws, "get_implementation_context", args).unwrap();
    assert!(!mutated);
    serde_json::from_str(&text).unwrap()
}

#[test]
fn context_reports_only_relevant_bindings_and_gaps() {
    let mut ws = WorkspaceState::initialize_with_showcase("acme");
    let doc = &ws.documents[1];
    let root = &doc.pages[0].children[0];
    let args = json!({"docId":doc.id,"nodeId":root.id,"limit":64});
    let page = read_context(&mut ws, &args);
    let button = page["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["codeConnect"]["entryId"] == "cc-btn-primary")
        .unwrap();
    assert_eq!(button["codeConnect"]["props"]["variant"], "primary");
    assert_eq!(button["codeConnect"]["props"]["children"], "Upgrade Plan");
    assert!(button["codeConnect"]["props"].get("label").is_none());
    assert_eq!(
        page["components"]["cc-btn-primary"]["importPath"],
        "@/components/ui/Button"
    );
    assert!(page["pending"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["kind"] == "unmappedComponent"));
    assert!(!page["tokens"].as_object().unwrap().is_empty());
    let child = read_context(
        &mut ws,
        &json!({"docId":args["docId"],"nodeId":button["id"]}),
    );
    assert_eq!(child["nodes"][0]["targetX"], 0.);
    assert_eq!(child["components"].as_object().unwrap().len(), 1);
    assert!(!child["pending"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["kind"] == "unmappedComponent"));
}

#[test]
fn context_pages_preserve_subpixel_local_and_selection_coordinates() {
    let mut ws = WorkspaceState::initialize_with_sample();
    let doc = &mut ws.documents[1];
    let root = &mut doc.pages[0].children[0];
    root.x = 555.;
    root.width = 359.75;
    root.children.truncate(1);
    let container = &mut root.children[0];
    container.x = 11.25;
    container.children.truncate(1);
    let nested = &mut container.children[0];
    nested.children.clear();
    nested.x = -1.125;
    nested
        .bound_variables
        .insert("gap".into(), "unknown-token".into());
    let mut hidden = container.clone();
    hidden.visible = false;
    root.children.insert(0, hidden);
    let mut args = json!({"docId":doc.id, "nodeId":root.id, "limit":2});
    let page = read_context(&mut ws, &args);
    assert_eq!(page["target"]["width"], 359.75);
    assert_eq!(page["nodes"][0]["x"], 0.);
    assert_eq!(page["totalNodes"], 3);
    assert_eq!(page["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(page["nextOffset"], 2);
    args["offset"] = page["nextOffset"].clone();
    let next = read_context(&mut ws, &args);
    assert!(next["nextOffset"].is_null());
    assert_eq!(next["nodes"][0]["parentId"], page["nodes"][1]["id"]);
    assert_eq!(next["nodes"][0]["targetX"], 10.125);
    assert_eq!(next["nodes"][0]["x"], -1.125);
    assert!(next["pending"]
        .as_array()
        .unwrap()
        .iter()
        .any(|i| i["kind"] == "unresolvedToken"));
    for (field, value) in [("offset", -1), ("offset", 3), ("limit", 0), ("limit", 65)] {
        let mut invalid = args.clone();
        invalid[field] = json!(value);
        assert!(try_execute(&mut ws, "get_implementation_context", &invalid).is_err());
    }
}

#[test]
fn images_require_a_matching_layer_and_are_returned_as_image_content() {
    let mut ws = WorkspaceState::initialize_with_sample();
    let doc = &ws.documents[1];
    let root = &doc.pages[0].children[0];
    let avatar = &root.children[0].children[0].children[0];
    let mut args =
        json!({"docId":doc.id, "nodeId":avatar.id, "imageHash":avatar.fills[0].image_hash});
    let root_id = root.id.clone();
    let tool = "get_image_asset";
    let image = tool_result(tool, try_execute(&mut ws, tool, &args).map(|(s, _)| s));
    assert_eq!(image["content"][0]["type"], "image");
    assert_eq!(image["content"][0]["mimeType"], "image/png");
    args["nodeId"] = json!(root_id);
    let err = tool_result(tool, try_execute(&mut ws, tool, &args).map(|(s, _)| s));
    assert_eq!(err["isError"], true);
    assert_eq!(err["content"][0]["type"], "text");
}

#[test]
fn snapshot_errors_never_silently_load_samples_or_grant_project_access() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("context.json");
    assert!(load_workspace_from_snapshot(&file).is_err());
    std::fs::write(&file, "broken").unwrap();
    assert!(load_workspace_from_snapshot(&file).is_err());
    let mut ws = WorkspaceState::initialize_with_showcase("acme");
    ws.target_repo_path = Some(dir.path().to_owned());
    persist_standalone_snapshot(&ws, &file).unwrap();
    let mut loaded = load_workspace_from_snapshot(&file).unwrap();
    assert_eq!(loaded.documents[1].id, ws.documents[1].id);
    assert!(loaded.target_repo_path.is_none());
    assert!(try_execute(&mut loaded, "get_project_skills", &json!({})).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(file).unwrap().permissions().mode() & 0o077,
            0
        );
    }
}

#[test]
fn mcp_saves_only_fig_files_inside_the_repository() {
    let mut ws = WorkspaceState::initialize_with_showcase("acme");
    let dir = tempfile::tempdir().unwrap();
    ws.target_repo_path = Some(dir.path().to_owned());
    let mut args = json!({"docId":ws.documents[1].id});
    for bad in ["../escape.fig", "some.ts", "../escape"] {
        args["path"] = json!(bad);
        assert!(try_execute(&mut ws, "save_fig_document", &args).is_err());
    }
    args["path"] = json!("design/screen.fig");
    assert!(try_execute(&mut ws, "save_fig_document", &args).unwrap().1);
    assert!(dir.path().join("design/screen.fig").is_file());
}

#[test]
fn live_bridge_checks_auth_and_propagates_tool_errors() {
    let ws = WorkspaceState::initialize_with_showcase("acme");
    let doc = &ws.documents[1];
    let args = json!({"docId":doc.id,"nodeId":doc.pages[0].children[0].id,"limit":1});
    let workspace = Mutex::new(ws);
    let call = |token: &str, args: &Value| {
        let line =
            json!({"token":token, "tool":"get_implementation_context","args":args}).to_string();
        bridge_response(&workspace, "valid", &line, &AtomicBool::new(false), &|_| {
            panic!("unexpected mutation")
        })
    };
    assert!(!call("invalid", &args).ok);
    assert!(!call("valid", &json!({})).ok);
    let response = call("valid", &args);
    assert!(response.ok);
    let page: Value = serde_json::from_str(&response.text).unwrap();
    assert_eq!(page["target"]["nodeId"], args["nodeId"]);
    assert_eq!(page["nodes"].as_array().unwrap().len(), 1);
}

#[test]
fn small_icons_are_inline_and_complex_paths_deferred_to_svg() {
    let mut ws = WorkspaceState::initialize_with_sample();
    let doc = &ws.documents[1];
    let icon = doc.pages[0].children[0].children[1]
        .children
        .iter()
        .find(|n| n.name == "Icon/Sparkle")
        .unwrap();
    let id = icon.id.clone();
    let args = json!({"docId":doc.id,"nodeId":id});
    let paths = json!(icon.vector_paths);
    let page = read_context(&mut ws, &args);
    assert_eq!(page["nodes"][0]["vectorPaths"], paths);

    let icon = crate::editor::ops::find_node_mut(&mut ws.documents[1], &id).unwrap();
    icon.vector_paths[0].data.push_str(&" L0 0".repeat(500));
    let complex = read_context(&mut ws, &args);
    assert!(complex["nodes"][0].get("vectorPaths").is_none());
    assert_eq!(complex["nodes"][0]["vectorTool"], "render_frame_svg");
}

#[test]
fn design_gate_controls_each_request_and_never_allows_file_writes() {
    let mut ws = WorkspaceState::initialize_with_showcase("acme");
    let dir = tempfile::tempdir().unwrap();
    ws.target_repo_path = Some(dir.path().to_owned());
    let doc_id = ws.documents[1].id.clone();
    let before = ws.documents.len();
    let gate = AtomicBool::new(false);
    let workspace = Mutex::new(ws);
    let updates = std::cell::Cell::new(0);
    let request = |tool: &str, args: Value| {
        let line = json!({"token":"key", "tool":tool,"args":args}).to_string();
        bridge_response(&workspace, "key", &line, &gate, &|_| {
            updates.set(updates.get() + 1)
        })
    };
    assert!(request("list_frames", json!({})).ok);
    assert!(!request("create_document", json!({"name":"Denied.fig"})).ok);
    gate.store(true, Ordering::Release);
    assert!(request("create_document", json!({"name":"Allowed.fig"})).ok);
    assert!(
        !request(
            "save_fig_document",
            json!({"docId":doc_id,"path":"denied.fig"})
        )
        .ok
    );
    assert!(!dir.path().join("denied.fig").exists());
    gate.store(false, Ordering::Release);
    assert!(!request("create_document", json!({"name":"Late.fig"})).ok);
    assert_eq!(workspace.lock().documents.len(), before + 1);
    assert_eq!(updates.get(), 1);
}

#[test]
fn desktop_snapshots_are_read_only_but_standalone_snapshots_stay_editable() {
    let ws = WorkspaceState::initialize_with_showcase("acme");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("context.json");
    persist_read_only_snapshot(&ws, &path).unwrap();
    let original = std::fs::read(&path).unwrap();
    let mut fallback = Standalone::default();
    let create = json!({"name":"No mutation"});
    assert!(fallback.call(&path, "list_frames", &json!({})).is_ok());
    assert!(fallback.call(&path, "create_document", &create).is_err());
    let mut loaded = load_workspace_from_snapshot(&path).unwrap();
    assert!(!execute_mcp_tool_on_workspace(&mut loaded, "create_document", &create).1);
    assert_eq!(std::fs::read(&path).unwrap(), original);

    persist_standalone_snapshot(&ws, &path).unwrap();
    Standalone::default()
        .call(&path, "create_document", &create)
        .unwrap();
    assert_eq!(
        load_workspace_from_snapshot(&path).unwrap().documents.len(),
        ws.documents.len() + 1
    );
}

#[test]
fn compose_frame_validates_the_entire_batch_and_undo_restores_the_page() {
    let mut ws = WorkspaceState::initialize_with_showcase("acme");
    let doc = &ws.documents[1];
    let page = &doc.pages[0];
    let before = page.children.len();
    let right = page
        .children
        .iter()
        .map(|n| n.x + n.width)
        .reduce(f64::max)
        .unwrap();
    let args = json!({
        "docId":doc.id,"parentId":page.id,"name":"Nova tela","width":390,"height":844,"fillHex":"#181818",
        "elements":[
            {"nodeType":"TEXT","text":"Acesso","fontSize":21.5,"x":24,"y":42,"fillHex":"#ffffff"},
            {"componentName":"Button","labelText":"Entrar","x":24,"y":140,"width":342,"height":42}
        ]
    });
    let mut invalid = args.clone();
    invalid["elements"][1] = json!({"nodeType":"TEXT","fillHex":"ABCDEFxx"});
    assert!(try_execute(&mut ws, "compose_frame", &invalid).is_err());
    assert_eq!(ws.documents[1].pages[0].children.len(), before);
    assert!(!ws.history.by_doc.contains_key(&ws.documents[1].id));
    let (text, changed) = dispatch(&mut ws, "compose_frame", &args, Access::Canvas).unwrap();
    assert!(changed);
    let response: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(response["history"]["undoCount"], 1);
    assert_eq!(
        response["outcome"]["primarySelectedId"],
        response["frameId"]
    );
    let page = &ws.documents[1].pages[0];
    assert_eq!(page.children.len(), before + 1);
    let frame = page.children.last().unwrap();
    assert_eq!(frame.id, response["frameId"]);
    assert!(frame.x > right);
    assert_eq!(frame.children.len(), 2);
    assert_eq!(frame.children[0].text.as_ref().unwrap().font_size, 21.5);
    let context = read_context(
        &mut ws,
        &json!({"docId":args["docId"],"nodeId":response["frameId"]}),
    );
    assert_eq!(
        context["nodes"][2]["codeConnect"]["props"]["children"],
        "Entrar"
    );
    let (_, changed) =
        try_execute(&mut ws, "undo_last_batch", &json!({"docId":args["docId"]})).unwrap();
    assert!(changed);
    assert_eq!(ws.documents[1].pages[0].children.len(), before);
}

#[test]
fn list_frames_exposes_empty_pages_and_real_positions() {
    let mut ws = WorkspaceState::initialize_with_sample();
    ws.documents[1].pages[0].children.clear();
    let (text, changed) = try_execute(&mut ws, "list_frames", &json!({})).unwrap();
    let result: Value = serde_json::from_str(&text).unwrap();
    assert!(!changed);
    assert_eq!(result[1]["pages"][0]["pageId"], ws.documents[1].pages[0].id);
    assert_eq!(
        result[1]["frames"][0]["x"],
        ws.documents[1].pages[1].children[0].x
    );
    assert_eq!(
        result[1]["frames"][0]["y"],
        ws.documents[1].pages[1].children[0].y
    );
}

#[test]
fn list_tools_matches_the_transport_authority() {
    let names = |access| {
        schemas_for(access)
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap().to_string())
            .collect::<HashSet<_>>()
    };
    let read = names(Access::ReadOnly);
    let live = names(Access::Canvas);
    let standalone = names(Access::Standalone);
    assert!(read.is_subset(&live) && live.is_subset(&standalone));
    assert!(read.contains("render_frame_svg") && read.contains("get_project_skills"));
    assert!(!read.contains("compose_frame") && live.contains("compose_frame"));
    assert!(!live.contains("save_fig_document") && standalone.contains("save_fig_document"));
}

#[test]
fn cross_file_overrides_survive_v101_and_reach_ir_and_context() {
    for (preset, id, prop, expected) in [
        ("acme", "2:18", "children", "Upgrade Plan"),
        ("acme", "2:21", "value", "$2,480"),
        ("laranjapay", "20:195", "children", "Fazer Pix agora"),
    ] {
        let mut ws = WorkspaceState::initialize_with_showcase(preset);
        let doc = &ws.documents[1];
        assert_eq!(doc.figma_version, 101);
        let ir = build_design_ir(
            find_node(doc, id).unwrap(),
            &ws.active_ds().code_connect,
            &[],
        );
        let cc = ir.root.code_connect.unwrap();
        assert_eq!(cc.resolved_props[prop], expected);
        assert!(!cc.resolved_props.contains_key("Label"));
        assert!(ir.llm_markdown.contains(expected));
        let args = json!({"docId":doc.id,"nodeId":id});
        let page = read_context(&mut ws, &args);
        assert_eq!(page["nodes"][0]["codeConnect"]["props"][prop], expected);
    }
}
