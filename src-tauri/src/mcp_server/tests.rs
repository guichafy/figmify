use super::*;

fn read_context(ws: &mut WorkspaceState, args: &Value) -> Value {
    let (text, mutated) = try_execute(ws, "get_implementation_context", args).unwrap();
    assert!(!mutated);
    serde_json::from_str(&text).unwrap()
}

#[test]
fn context_reports_only_relevant_bindings_and_gaps() {
    let mut ws = WorkspaceState::initialize_with_sample();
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
    let mut ws = WorkspaceState::legacy_fixture();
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
    let mut ws = WorkspaceState::legacy_fixture();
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
    let mut ws = WorkspaceState::initialize_with_sample();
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
    let mut ws = WorkspaceState::initialize_with_sample();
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

#[tokio::test]
async fn live_bridge_checks_auth_and_propagates_tool_errors() {
    let ws = WorkspaceState::initialize_with_sample();
    let doc = &ws.documents[1];
    let args = json!({"docId":doc.id,"nodeId":doc.pages[0].children[0].id,"limit":1});
    let workspace = Mutex::new(ws);
    let call = async |token: &str, args: &Value| {
        let line =
            json!({"token":token, "tool":"get_implementation_context","args":args}).to_string();
        bridge_response(
            &workspace,
            "valid",
            &line,
            &AtomicBool::new(false),
            &|_| panic!("unexpected mutation"),
            None,
        )
        .await
    };
    assert!(!call("invalid", &args).await.ok);
    assert!(!call("valid", &json!({})).await.ok);
    let response = call("valid", &args).await;
    assert!(response.ok);
    let page: Value = serde_json::from_str(&response.text).unwrap();
    assert_eq!(page["target"]["nodeId"], args["nodeId"]);
    assert_eq!(page["nodes"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn comparison_requires_an_authenticated_code_bridge_and_no_arguments() {
    let workspace = Arc::new(Mutex::new(WorkspaceState::empty()));
    let invoked = Arc::new(AtomicBool::new(false));
    let compare: CompareCallback = {
        let ws = workspace.clone();
        let called = invoked.clone();
        Arc::new(move || {
            assert!(
                ws.try_lock().is_some(),
                "capture must run outside the workspace lock"
            );
            let repeated = called.swap(true, Ordering::AcqRel);
            Box::pin(async move {
                tokio::task::yield_now().await;
                if repeated {
                    Err("Chrome closed".into())
                } else {
                    Ok(json!({"pctAbove16":1.25}).to_string())
                }
            })
        })
    };
    let call = async |token: &str, args: Value, code: bool| {
        let line = json!({"token":token,"tool":"compare_preview_to_figma","args":args}).to_string();
        bridge_response(
            &workspace,
            "code-key",
            &line,
            &AtomicBool::new(!code),
            &|_| panic!("comparison must not mutate"),
            code.then_some(&compare),
        )
        .await
    };
    assert!(!call("wrong", json!({}), true).await.ok);
    assert!(!call("code-key", json!({}), false).await.ok);
    for args in [
        json!(null),
        json!([]),
        json!({"path":"/tmp/a.png"}),
        json!({"nodeId":"2:18"}),
    ] {
        assert!(!call("code-key", args, true).await.ok);
    }
    assert!(!invoked.load(Ordering::Acquire));
    let valid = call("code-key", json!({}), true).await;
    assert!(valid.ok);
    assert_eq!(
        serde_json::from_str::<Value>(&valid.text).unwrap()["pctAbove16"],
        1.25
    );
    let failed = call("code-key", json!({}), true).await;
    assert!(!failed.ok);
    assert_eq!(failed.text, "Chrome closed");
}

#[tokio::test]
#[ignore = "requires permission to bind a loopback socket"]
async fn code_bridge_compares_the_live_page_without_allowing_canvas_writes() {
    let workspace = Arc::new(Mutex::new(WorkspaceState::empty()));
    let bridge = start_code_mcp_bridge(
        workspace.clone(),
        Arc::new(|| Box::pin(async { Ok(json!({"above16": 5}).to_string()) })),
    )
    .await
    .unwrap();
    tokio::task::spawn_blocking(move || {
        let call = |name: &str| call_live_bridge(&bridge.addr, &bridge.token, name, &json!({}));
        assert!(call("list_frames").is_ok());
        assert!(call("create_document").is_err());
        let report = call("compare_preview_to_figma").unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&report).unwrap()["above16"],
            5
        );
        drop(bridge);
    })
    .await
    .unwrap();
    assert!(workspace.lock().documents.is_empty());
}

#[test]
fn small_icons_are_inline_and_complex_paths_deferred_to_svg() {
    let mut ws = WorkspaceState::legacy_fixture();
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

// An agent may write this CSS over the theme file of an app created by Figmify.
#[test]
fn design_tokens_have_what_the_app_needs() {
    let mut ws = WorkspaceState::initialize_with_sample();
    let dir = tempfile::tempdir().unwrap();
    for file in crate::workspace::web_app::render("Loja", ws.active_ds()).unwrap() {
        let path = dir.path().join(&file.path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, file.bytes).unwrap();
    }
    let css = |ws: &mut WorkspaceState| -> Value {
        let (text, _) = try_execute(ws, "get_design_tokens", &json!({})).unwrap();
        let bundle: Value = serde_json::from_str(&text).unwrap();
        json!([bundle["cssVariables"], bundle["tailwindTheme"]])
    };
    assert!(!css(&mut ws).to_string().contains("--brand-foreground: "));
    ws.target_repo_path = Some(dir.path().to_owned());
    let completed = css(&mut ws);
    for format in completed.as_array().unwrap() {
        assert!(
            format.as_str().unwrap().contains("--brand-foreground: "),
            "{format}"
        );
    }
    let shown = ws.design_tokens();
    assert_eq!(
        completed,
        json!([shown.css_variables, shown.tailwind_theme])
    );

    // The interface may have received the export before the app needed something, or may write
    // any other file.
    ws.target_repo_path = None;
    let earlier = ws.design_tokens().css_variables;
    assert_eq!(ws.complete_export(earlier.clone()), earlier);
    ws.target_repo_path = Some(dir.path().to_owned());
    assert_eq!(ws.complete_export(earlier), shown.css_variables);
    assert_eq!(ws.complete_export("export const a = 1;".into()), "export const a = 1;");
}

#[tokio::test]
async fn design_gate_controls_each_request_and_never_allows_file_writes() {
    let mut ws = WorkspaceState::initialize_with_sample();
    let dir = tempfile::tempdir().unwrap();
    ws.target_repo_path = Some(dir.path().to_owned());
    let doc_id = ws.documents[1].id.clone();
    let before = ws.documents.len();
    let gate = AtomicBool::new(false);
    let workspace = Mutex::new(ws);
    let updates = std::cell::Cell::new(0);
    let request = async |tool: &str, args: Value| {
        let line = json!({"token":"key", "tool":tool,"args":args}).to_string();
        bridge_response(
            &workspace,
            "key",
            &line,
            &gate,
            &|_| updates.set(updates.get() + 1),
            None,
        )
        .await
    };
    assert!(request("list_frames", json!({})).await.ok);
    assert!(
        !request("create_document", json!({"name":"Denied.fig"}))
            .await
            .ok
    );
    gate.store(true, Ordering::Release);
    assert!(
        request("create_document", json!({"name":"Allowed.fig"}))
            .await
            .ok
    );
    assert!(
        !request(
            "save_fig_document",
            json!({"docId":doc_id,"path":"denied.fig"})
        )
        .await
        .ok
    );
    assert!(!dir.path().join("denied.fig").exists());
    gate.store(false, Ordering::Release);
    assert!(
        !request("create_document", json!({"name":"Late.fig"}))
            .await
            .ok
    );
    assert_eq!(workspace.lock().documents.len(), before + 1);
    assert_eq!(updates.get(), 1);
}

#[test]
fn desktop_snapshots_are_read_only_but_standalone_snapshots_stay_editable() {
    let ws = WorkspaceState::initialize_with_sample();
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
    let mut ws = WorkspaceState::initialize_with_sample();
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
    let mut ws = WorkspaceState::legacy_fixture();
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
    assert!(read.is_subset(&live) && read.is_subset(&standalone));
    assert_eq!(
        live.difference(&standalone).map(String::as_str).collect::<HashSet<_>>(),
        HashSet::from(["conversion_status", "upsert_component", "upsert_variables", "upsert_screen"])
    );
    assert!(read.contains("render_frame_svg") && read.contains("get_project_skills"));
    assert!(!read.contains("compose_frame") && live.contains("compose_frame"));
    assert!(!live.contains("save_fig_document") && standalone.contains("save_fig_document"));
}

#[test]
fn comparison_is_only_advertised_for_live_read_only_sessions() {
    let name = "compare_preview_to_figma";
    for live in [false, true] {
        for access in [Access::ReadOnly, Access::Canvas, Access::Standalone] {
            let expected = access == Access::ReadOnly && live;
            let tools = stdio_schemas(access, live);
            let item = tools.as_array().unwrap().iter().find(|t| t["name"] == name);
            assert_eq!(item.is_some(), expected);
            if let Some(item) = item {
                assert_eq!(item["inputSchema"]["properties"], json!({}));
                assert_eq!(item["inputSchema"]["additionalProperties"], false);
                assert!(tools
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|t| t["name"] != "compose_frame"));
            }
        }
    }
    assert!(code_tool_names().iter().any(|tool| tool == name));
    for live in [false, true] {
        assert!(!session_tool_names(live).iter().any(|tool| tool == name));
    }
    let mut ws = WorkspaceState::empty();
    assert!(try_execute(&mut ws, name, &json!({})).is_err());
}

#[test]
fn cross_file_overrides_survive_v101_and_reach_ir_and_context() {
    let mut legacy = WorkspaceState::legacy_fixture();
    // A project mapping can target an imported variant by pattern even when
    // its original Design System isn't installed.
    let button = &mut legacy.active_ds_mut().code_connect.entries[0];
    button.figma_name_pattern = "variant=Primary*".into();
    button.figma_component_key = None;
    for (mut ws, id, prop, expected) in [
        (
            WorkspaceState::initialize_with_sample(),
            "2:18",
            "children",
            "Upgrade Plan",
        ),
        (
            WorkspaceState::initialize_with_sample(),
            "2:21",
            "value",
            "$2,480",
        ),
        (legacy, "20:195", "children", "Fazer Pix agora"),
    ] {
        let doc = &ws.documents[1];
        assert_eq!(doc.figma_version, 101);
        let ir = crate::figma::ir::build_design_ir(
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

fn assert_no_key_recursive(value: &Value, forbidden: &str, path: &str) {
    match value {
        Value::Object(map) => {
            assert!(
                !map.contains_key(forbidden),
                "unexpected key '{forbidden}' at {path}"
            );
            for (k, v) in map {
                assert_no_key_recursive(v, forbidden, &format!("{path}.{k}"));
            }
        }
        Value::Array(items) => {
            for (i, v) in items.iter().enumerate() {
                assert_no_key_recursive(v, forbidden, &format!("{path}[{i}]"));
            }
        }
        _ => {}
    }
}

#[test]
fn protocol_version_negotiation_and_initialize_instructions() {
    assert_eq!(
        SUPPORTED_MCP_PROTOCOL_VERSIONS,
        &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"]
    );
    for version in SUPPORTED_MCP_PROTOCOL_VERSIONS {
        assert_eq!(negotiate_protocol_version(Some(version)), *version);
    }
    assert_eq!(negotiate_protocol_version(None), "2025-11-25");
    assert_eq!(
        negotiate_protocol_version(Some("2099-01-01")),
        "2025-11-25"
    );

    let ro = initialize_result(&json!({"protocolVersion": "2025-03-26"}), true);
    let rw = initialize_result(&json!({"protocolVersion": "2099-01-01"}), false);
    assert_eq!(ro["protocolVersion"], "2025-03-26");
    assert_eq!(rw["protocolVersion"], "2025-11-25");
    assert_eq!(ro["serverInfo"]["name"], "figmify");
    assert_eq!(rw["capabilities"], json!({ "tools": {} }));
    let ro_instr = ro["instructions"].as_str().unwrap();
    let rw_instr = rw["instructions"].as_str().unwrap();
    assert!(!ro_instr.is_empty() && !rw_instr.is_empty());
    assert_ne!(ro_instr, rw_instr);
    assert!(ro_instr.to_ascii_lowercase().contains("read-only"));
    assert!(ro_instr.contains("get_implementation_context"));
    assert!(rw_instr.to_ascii_lowercase().contains("canvas"));
    assert!(rw_instr.contains("compose_frame"));
}

#[test]
fn tool_schemas_avoid_one_of_and_type_variant_props() {
    let sets = [
        ("canvas", stdio_schemas(Access::Canvas, true)),
        ("read_only", stdio_schemas(Access::ReadOnly, true)),
        ("standalone", mcp_tool_schemas()),
    ];
    for (label, schemas) in sets {
        let tools = schemas.as_array().unwrap();
        assert!(!tools.is_empty(), "{label} should advertise tools");
        for tool in tools {
            let name = tool["name"].as_str().unwrap();
            let input_schema = &tool["inputSchema"];
            assert_eq!(
                input_schema["type"], "object",
                "{label}.{name} inputSchema.type must be object"
            );
            assert!(
                input_schema["properties"].is_object(),
                "{label}.{name} inputSchema.properties must be object"
            );
            assert_no_key_recursive(input_schema, "oneOf", &format!("{label}.{name}"));
            if name == "switch_instance_variant" {
                assert_eq!(
                    input_schema["properties"]["variantProps"]["additionalProperties"],
                    json!({ "type": "string" }),
                    "{label}.switch_instance_variant must type variantProps values as strings"
                );
            }
            if name == "compose_frame" {
                let desc = input_schema["properties"]["elements"]["items"]["description"]
                    .as_str()
                    .unwrap_or("");
                assert!(
                    desc.contains("nodeType") && desc.contains("componentName"),
                    "{label}.compose_frame elements.items.description must clarify nodeType vs componentName"
                );
            }
        }
    }
}

#[test]
fn compose_frame_rejects_missing_or_both_node_type_and_component_name() {
    let mut ws = WorkspaceState::initialize_with_sample();
    let doc = &ws.documents[1];
    let page = &doc.pages[0];
    let doc_id = doc.id.clone();
    let page_id = page.id.clone();
    let before = page.children.len();

    for bad_element in [
        json!({"x": 0, "y": 0, "width": 100, "height": 40}),
        json!({"nodeType": "TEXT", "componentName": "Button", "x": 0, "y": 0}),
    ] {
        let args = json!({
            "docId": doc_id,
            "parentId": page_id,
            "name": "Invalid",
            "width": 390,
            "height": 844,
            "elements": [bad_element]
        });
        assert!(try_execute(&mut ws, "compose_frame", &args).is_err());
    }
    assert_eq!(ws.documents[1].pages[0].children.len(), before);
    assert!(!ws.history.by_doc.contains_key(&doc_id));
}

#[test]
fn mcp_write_history_labels_are_agent_neutral() {
    let mut ws = WorkspaceState::initialize_with_sample();

    let (created_doc_text, mutated) = try_execute(&mut ws, "create_document", &json!({})).unwrap();
    assert!(mutated);
    let created_doc: Value = serde_json::from_str(&created_doc_text).unwrap();
    assert_eq!(created_doc["name"], "AgentScreen.fig");

    let doc_id = ws.documents[1].id.clone();
    let page_id = ws.documents[1].pages[0].id.clone();

    let assert_last_label = |ws: &WorkspaceState, tool: &str| {
        let label = &ws.history.by_doc[&doc_id].undo_stack.last().unwrap().label;
        assert!(
            label.starts_with("Agente:"),
            "{tool} recorded non-neutral label: {label}"
        );
        assert!(
            !label.contains("Devin:"),
            "{tool} label still contains 'Devin:': {label}"
        );
    };

    let (composed_text, _) = try_execute(
        &mut ws,
        "compose_frame",
        &json!({
            "docId": doc_id,
            "parentId": page_id,
            "name": "Neutral",
            "width": 320,
            "height": 480,
            "elements": [{"nodeType": "TEXT", "text": "Oi", "x": 16, "y": 16}]
        }),
    )
    .unwrap();
    let frame_id = serde_json::from_str::<Value>(&composed_text).unwrap()["frameId"]
        .as_str()
        .unwrap()
        .to_string();
    assert_last_label(&ws, "compose_frame");

    try_execute(
        &mut ws,
        "create_frame",
        &json!({"docId": doc_id, "parentId": frame_id, "name": "Box"}),
    )
    .unwrap();
    assert_last_label(&ws, "create_frame");

    let (elem_text, _) = try_execute(
        &mut ws,
        "create_element",
        &json!({"docId": doc_id, "parentId": frame_id, "nodeType": "RECTANGLE"}),
    )
    .unwrap();
    let rect_id = serde_json::from_str::<Value>(&elem_text).unwrap()["outcome"]["createdNodeIds"]
        [0]
        .as_str()
        .unwrap()
        .to_string();
    assert_last_label(&ws, "create_element");

    try_execute(
        &mut ws,
        "insert_ds_component",
        &json!({"docId": doc_id, "parentId": frame_id, "componentName": "Button"}),
    )
    .unwrap();
    assert_last_label(&ws, "insert_ds_component");

    try_execute(
        &mut ws,
        "update_node",
        &json!({"docId": doc_id, "nodeId": rect_id, "name": "Updated"}),
    )
    .unwrap();
    assert_last_label(&ws, "update_node");

    try_execute(
        &mut ws,
        "apply_auto_layout",
        &json!({"docId": doc_id, "nodeId": frame_id, "mode": "VERTICAL"}),
    )
    .unwrap();
    assert_last_label(&ws, "apply_auto_layout");

    try_execute(
        &mut ws,
        "bind_design_token",
        &json!({"docId": doc_id, "nodeId": rect_id, "tokenName": "primary", "fallbackHex": "#3b82f6"}),
    )
    .unwrap();
    assert_last_label(&ws, "bind_design_token");

    try_execute(
        &mut ws,
        "set_variable_mode",
        &json!({"docId": doc_id, "nodeId": frame_id, "modeId": "dark"}),
    )
    .unwrap();
    assert_last_label(&ws, "set_variable_mode");

    let (set_text, _) = try_execute(
        &mut ws,
        "create_component_set",
        &json!({"docId": doc_id, "nodeId": frame_id, "name": "CardSet"}),
    )
    .unwrap();
    assert_last_label(&ws, "create_component_set");
    let set_id = serde_json::from_str::<Value>(&set_text).unwrap()["outcome"]["createdNodeIds"][0]
        .as_str()
        .unwrap()
        .to_string();
    let set_node = find_node(&ws.documents[1], &set_id).unwrap().clone();
    let inst_id = crate::editor::components::instantiate_symbol_in_doc(
        &mut ws.documents[1],
        &page_id,
        &set_node,
        &doc_id,
        0.0,
        0.0,
    )
    .unwrap();

    try_execute(
        &mut ws,
        "switch_instance_variant",
        &json!({"docId": doc_id, "nodeId": inst_id, "variantProps": {"variant": "Secondary"}}),
    )
    .unwrap();
    assert_last_label(&ws, "switch_instance_variant");

    try_execute(
        &mut ws,
        "delete_nodes",
        &json!({"docId": doc_id, "nodeIds": [inst_id]}),
    )
    .unwrap();
    assert_last_label(&ws, "delete_nodes");
}

#[test]
fn shadcn_context_and_paged_catalog_preserve_origins_without_exposing_registry_addresses() {
    let repo = tempfile::tempdir().unwrap();
    let mut ws = WorkspaceState::empty();
    ws.design_systems.set_active("shadcn-ui").unwrap();
    ws.target_repo_path = Some(repo.path().into());
    ws.active_ds_mut().registry_url = Some("https://example.org/index.json".into());
    std::fs::write(
        repo.path().join("components.json"),
        json!({
            "style":"radix-nova","aliases":{"ui":"@app/ui"},
            "registries":{"@squad":{"url":"https://example.org/r/{name}.json","headers":{}}}
        })
        .to_string(),
    )
    .unwrap();
    let mut button = ws.active_ds().catalog_components[0].clone();
    button.import_path = "@app/ui/button".into();
    ws.component_libraries.by_file.insert(button.file_path.clone(), vec!["base".into()]);
    ws.repo_scanned_components.push(button);
    let snapshot = repo.path().join("snapshot.json");
    persist_read_only_snapshot(&ws, &snapshot).unwrap();
    assert!(!std::fs::read_to_string(&snapshot)
        .unwrap()
        .contains("example.org"));
    let mut saved = load_workspace_from_snapshot(&snapshot).unwrap();
    assert_eq!(session_tool_names(true).len(), 39);
    assert_eq!(code_tool_names().len(), 21);
    for state in [&mut ws, &mut saved] {
        let read = |state: &mut WorkspaceState, tool, args: Value| {
            let (text, changed) = dispatch(state, tool, &args, Access::ReadOnly).unwrap();
            assert!(!changed && !text.contains("example.org"));
            serde_json::from_str::<Value>(&text).unwrap()
        };
        let ctx = read(state, "get_shadcn_context", json!({}));
        assert_eq!(ctx["componentsJson"]["registries"], json!(["@squad"]));
        assert_eq!(ctx["componentsJson"]["uiAlias"], "@app/ui");
        assert_eq!(ctx["libraries"]["imported"], json!(["base"]));
        assert_eq!(ctx["active"], true);
        assert!(read(state, "get_active_design_system", json!({}))["registryUrl"].is_null());
        let first = read(
            state,
            "list_components",
            json!({"query":"BUTTON","limit":1}),
        );
        assert_eq!(first["nextOffset"], 1);
        assert_eq!(first["localComponents"][0]["origin"], "repository");
        assert_eq!(first["localComponents"][0]["fileLibraries"], json!(["base"]));
        assert!(first["localComponents"][0].get("sourcePreview").is_none());
        let second = read(
            state,
            "list_components",
            json!({"query":"button","offset":1}),
        );
        assert_eq!(second["localComponents"][0]["origin"], "profile");
        assert_eq!(second["localComponents"][0]["fileLibraries"], json!([]));
        assert!(second["nextOffset"].is_null());
        assert_eq!(
            read(state, "list_components", json!({})),
            json!(state.component_catalog())
        );
        assert!(try_execute(state, "list_components", &json!({"limit":51})).is_err());
        assert!(try_execute(state, "get_shadcn_context", &json!({"path":"another"})).is_err());
    }
}

fn has_one_of_key(val: &Value) -> bool {
    match val {
        Value::Object(map) => {
            map.contains_key("oneOf") || map.values().any(has_one_of_key)
        }
        Value::Array(arr) => arr.iter().any(has_one_of_key),
        _ => false,
    }
}

fn shadcn_workspace_with_library() -> (WorkspaceState, String, String) {
    let mut ws = WorkspaceState::empty();
    ws.design_systems.set_active("shadcn-ui").unwrap();
    let lib_bytes = crate::figma::shadcn_kit::generate_shadcn_design_system_fig().unwrap();
    let (lib_doc, _) = crate::figma::parser::parse_fig_bytes_with_archive(
        &lib_bytes,
        None,
        "Biblioteca.ds.fig".into(),
        DocumentRole::DesignSystem,
    )
    .unwrap();
    let screen = create_blank_document("Telas.fig".into(), DocumentRole::Screen, Some("desktop"));
    let screen_id = screen.id.clone();
    let page_id = screen.pages[0].id.clone();
    ws.documents.push(lib_doc);
    ws.documents.push(screen);
    resolve_cross_file_references(&mut ws.documents);
    (ws, screen_id, page_id)
}

#[test]
fn mcp_design_agent_can_list_sets_compose_nested_shadcn_screen_and_switch_modes_and_props() {
    let (mut ws, screen_id, page_id) = shadcn_workspace_with_library();

    // 1. list_component_sets returns Button with variant/size + showLeftIcon/leftIcon
    let (sets_raw, mutated) = dispatch(&mut ws, "list_component_sets", &json!({"query": "Button"}), Access::ReadOnly).unwrap();
    assert!(!mutated);
    let sets_val: Value = serde_json::from_str(&sets_raw).unwrap();
    let btn_set = sets_val["componentSets"].as_array().unwrap().iter().find(|s| s["setName"] == "Button").unwrap();
    assert!(btn_set["propDefs"].as_array().unwrap().iter().any(|p| p["name"] == "showLeftIcon"));
    assert!(btn_set["propDefs"].as_array().unwrap().iter().any(|p| p["name"] == "leftIcon"));

    // 2. list_variable_collections returns Theme(Light/Dark) and Style(Vega..Rhea)
    let (cols_raw, mutated) = dispatch(&mut ws, "list_variable_collections", &json!({}), Access::ReadOnly).unwrap();
    assert!(!mutated);
    let cols_val: Value = serde_json::from_str(&cols_raw).unwrap();
    let cols = cols_val["collections"].as_array().unwrap();
    assert!(cols.iter().any(|c| c["name"] == "Theme" && c["modes"].as_array().unwrap().len() == 2));
    assert!(cols.iter().any(|c| c["name"] == "Style" && c["modes"].as_array().unwrap().len() == 8));

    // 3. compose_frame with nested Auto Layout FRAME + semantic tokens + real Button instance
    let (composed_raw, mutated) = dispatch(
        &mut ws,
        "compose_frame",
        &json!({
            "docId": screen_id,
            "parentId": page_id,
            "name": "Settings Card",
            "width": 640,
            "height": 420,
            "fillToken": "color/background",
            "modes": { "Theme": "Dark", "Style": "Vega" },
            "autoLayout": { "direction": "VERTICAL", "spacing": 16, "padding": 24 },
            "elements": [
                {
                    "nodeType": "FRAME",
                    "name": "CardContainer",
                    "width": 592,
                    "height": 220,
                    "fillToken": "color/card",
                    "strokeToken": "color/border",
                    "strokeWeight": 1,
                    "radiusToken": "radius/card",
                    "autoLayout": { "direction": "VERTICAL", "spacing": 12, "padding": 20 },
                    "elements": [
                        {
                            "componentName": "Button",
                            "variantProps": { "variant": "outline", "size": "sm" },
                            "componentProps": {
                                "showLeftIcon": true,
                                "leftIcon": "shadcn:icon/plus",
                                "label": "Novo"
                            }
                        }
                    ]
                }
            ]
        }),
        Access::Canvas,
    )
    .unwrap();
    assert!(mutated);
    let composed: Value = serde_json::from_str(&composed_raw).unwrap();
    let frame_id = composed["frameId"].as_str().unwrap().to_string();

    let screen = ws.documents.iter().find(|d| d.id == screen_id).unwrap();
    let root = find_node(screen, &frame_id).unwrap();
    let card = &root.children[0];
    assert_eq!(card.name, "CardContainer");
    assert_eq!(card.bound_variables.get("fill").map(String::as_str), Some("color/card"));
    let btn = &card.children[0];
    assert_eq!(btn.node_type, "INSTANCE");
    assert_eq!(btn.instance_ref.as_ref().unwrap().resolution, "cross_file_ds");
    assert_eq!(btn.variant_properties.get("variant").map(String::as_str), Some("outline"));
    assert_eq!(btn.variant_properties.get("size").map(String::as_str), Some("sm"));
    assert_eq!(btn.children[0].visible, true);
    assert_eq!(btn.children[1].text.as_ref().unwrap().characters, "Novo");
    let btn_id = btn.id.clone();

    // 4. set_collection_mode(Style -> Lyra) and set_instance_properties work undoably with "Agente: ..." label
    let (_, m_mode) = dispatch(
        &mut ws,
        "set_collection_mode",
        &json!({ "docId": screen_id, "nodeId": frame_id, "collection": "Style", "mode": "Lyra" }),
        Access::Canvas,
    )
    .unwrap();
    assert!(m_mode);
    assert!(ws
        .history
        .by_doc
        .get(&screen_id)
        .and_then(|s| s.undo_stack.last())
        .is_some_and(|e| e.label.starts_with("Agente:") && e.source == "ai_mcp"));
    let screen = ws.documents.iter().find(|d| d.id == screen_id).unwrap();
    let card_after = &find_node(screen, &frame_id).unwrap().children[0];
    assert_eq!(card_after.corner_radius, 0.0);

    let (_, m_props) = dispatch(
        &mut ws,
        "set_instance_properties",
        &json!({
            "docId": screen_id,
            "nodeId": btn_id,
            "properties": { "label": "Atualizar", "showLeftIcon": false }
        }),
        Access::Canvas,
    )
    .unwrap();
    assert!(m_props);
    assert!(ws
        .history
        .by_doc
        .get(&screen_id)
        .and_then(|s| s.undo_stack.last())
        .is_some_and(|e| e.label.starts_with("Agente:") && e.source == "ai_mcp"));
    let screen = ws.documents.iter().find(|d| d.id == screen_id).unwrap();
    let btn_after = find_node(screen, &btn_id).unwrap();
    assert_eq!(btn_after.children[0].visible, false);
    assert_eq!(btn_after.children[1].text.as_ref().unwrap().characters, "Atualizar");
}

#[test]
fn mcp_shadcn_theme_color_edits_preserve_missing_and_aliased_style_values() {
    for linked in [false, true] {
        let (mut ws, _, _) = shadcn_workspace_with_library();
        let library = &mut ws.documents[0];
        let font = library
            .variables
            .iter()
            .find(|v| v.name == "font/sans")
            .unwrap()
            .clone();
        library.variables.retain(|v| v.name != "font/sans");
        let mode = crate::figma::shadcn_kit::shadcn_style_values("Vega")
            .unwrap()
            .mode_id;
        let mut add = |id: &str, name: &str, value: Value| {
            let mut var = font.clone();
            var.id = id.into();
            var.name = name.into();
            var.value = value.clone();
            var.mode_values = [(mode.to_string(), value)].into();
            library.variables.push(var);
        };
        if linked {
            add("source-font", "brand/font", json!("Georgia"));
            add(&font.id, "font/sans", json!({"alias": "source-font"}));
        }
        add(
            "source-shadow",
            "brand/shadow",
            json!("0 1px 3px rgb(0 0 0 / 18%)"),
        );
        add("shadow", "shadow/sm", json!({"alias": "source-shadow"}));
        // The parser stores resolved mode values with the alias in a separate field.
        resolve_cross_file_references(&mut ws.documents);
        let (response, mutated) = dispatch(
            &mut ws,
            "apply_shadcn_theme",
            &json!({"accentTheme": "green"}),
            Access::Canvas,
        )
        .unwrap();
        assert!(mutated);
        let preview = &serde_json::from_str::<Value>(&response).unwrap()["preview"];
        assert_eq!(
            preview["metrics"]["fontSans"],
            if linked { "Georgia" } else { "Inter" }
        );
        assert_eq!(
            preview["styleTokens"]["--shadow-md"],
            "0 2px 6px rgb(0 0 0 / 18%)"
        );
        let variable = |name: &str| ws.documents[0].variables.iter().find(|v| v.name == name);
        if linked {
            let font = variable("font/sans").unwrap();
            assert_eq!(font.alias_target.as_deref(), Some("brand/font"));
            assert_eq!(font.mode_values[mode], "Georgia");
        } else {
            assert!(variable("font/sans").is_none());
        }
        let shadow = variable("shadow/sm").unwrap();
        assert_eq!(shadow.alias_target.as_deref(), Some("brand/shadow"));
        assert_eq!(shadow.mode_values[mode], "0 1px 3px rgb(0 0 0 / 18%)");
        assert!(variable("shadow/md").is_none());
        assert!(variable("shadow/lg").is_none());
        assert!(!preview["changes"].as_array().unwrap().iter().any(|item| {
            let token = item["token"].as_str().unwrap();
            token.starts_with("--font-") || token.starts_with("--shadow-")
        }));
    }
}

#[test]
fn mcp_enforces_canvas_only_theme_depth_128_limit_no_oneof_and_code_readonly_isolation() {
    let parent = tempfile::tempdir().unwrap();
    let store = crate::design_systems::DesignSystemStore::with_builtin_presets();
    let mut ws = crate::workspace::project::ProjectRequest::Create {
        parent: parent.path().into(),
        name: "McpGuard".into(),
        profile_id: "shadcn-ui".into(),
        source: crate::workspace::project::Source::Blank {
            preset: crate::workspace::project::Preset::Desktop,
        },
    }
    .load(&store)
    .unwrap();
    let root = ws.target_repo_path.clone().unwrap();
    let theme_before = std::fs::read_to_string(root.join("src/styles/theme.css")).unwrap();
    let comp_before = std::fs::read_to_string(root.join("components.json")).unwrap();

    let profile = root.join(crate::design_systems::PROFILES_FILE);
    let profile_before = std::fs::read(&profile).ok();
    let html_before = std::fs::read(root.join("index.html")).unwrap();
    // All disk targets must remain untouched, even with syncToCode=true.
    let (response, m_theme) = dispatch(
        &mut ws,
        "apply_shadcn_theme",
        &json!({
            "style": "nova",
            "accentTheme": "blue",
            "syncToCode": true
        }),
        Access::Canvas,
    )
    .unwrap();
    assert!(m_theme);
    let result = serde_json::from_str::<Value>(&response).unwrap();
    assert_eq!(result["canvasOnly"], true);
    assert!(!result["preview"]["changes"].as_array().unwrap().is_empty());
    assert_eq!(std::fs::read(&profile).ok(), profile_before);
    assert_eq!(std::fs::read(root.join("index.html")).unwrap(), html_before);
    assert_eq!(std::fs::read_to_string(root.join("src/styles/theme.css")).unwrap(), theme_before);
    assert_eq!(std::fs::read_to_string(root.join("components.json")).unwrap(), comp_before);
    // Verify MCP apply_shadcn_theme records neutral agent label + ai_mcp source in history
    assert!(ws
        .history
        .by_doc
        .values()
        .any(|s| s.undo_stack.last().is_some_and(|e| e.label == "Agente: Aplicar tema shadcn" && e.source == "ai_mcp")));

    // 2. compose_frame with 129 recursive nodes OR depth 7 fails cleanly leaving doc untouched
    let screen_doc = ws.documents.iter().find(|d| d.role == DocumentRole::Screen).unwrap();
    let screen_id = screen_doc.id.clone();
    let page_id = screen_doc.pages[0].id.clone();
    let frames_before = screen_doc.pages[0].children.len();

    let too_many: Vec<Value> = (0..129)
        .map(|i| json!({ "nodeType": "RECTANGLE", "name": format!("R{i}"), "width": 10, "height": 10 }))
        .collect();
    assert!(dispatch(
        &mut ws,
        "compose_frame",
        &json!({ "docId": screen_id, "parentId": page_id, "name": "TooMany", "width": 400, "height": 400, "elements": too_many }),
        Access::Canvas,
    )
    .is_err());

    // Build depth-7 nested frame chain
    let mut deep = json!({ "nodeType": "TEXT", "text": "leaf" });
    for d in 0..7 {
        deep = json!({
            "nodeType": "FRAME",
            "name": format!("D{d}"),
            "width": 100,
            "height": 100,
            "elements": [deep]
        });
    }
    assert!(dispatch(
        &mut ws,
        "compose_frame",
        &json!({ "docId": screen_id, "parentId": page_id, "name": "TooDeep", "width": 400, "height": 400, "elements": [deep] }),
        Access::Canvas,
    )
    .is_err());
    assert_eq!(
        ws.documents.iter().find(|d| d.id == screen_id).unwrap().pages[0].children.len(),
        frames_before
    );

    // 3. Every MCP tool schema has ZERO "oneOf" keys anywhere
    for access in [Access::ReadOnly, Access::Canvas, Access::Standalone] {
        let schemas = schemas_for(access);
        assert!(!has_one_of_key(&schemas), "Found forbidden oneOf in MCP schema");
    }

    // 4. On Code read-only bridge, all 4 new write tools fail while 2 new read tools succeed
    assert!(dispatch(&mut ws, "list_component_sets", &json!({}), Access::ReadOnly).is_ok());
    assert!(dispatch(&mut ws, "list_variable_collections", &json!({}), Access::ReadOnly).is_ok());
    for write_tool in [
        "instantiate_component",
        "set_instance_properties",
        "set_collection_mode",
        "apply_shadcn_theme",
    ] {
        assert!(
            dispatch(&mut ws, write_tool, &json!({}), Access::ReadOnly).is_err(),
            "{write_tool} must fail in ReadOnly mode"
        );
    }
}

#[test]
fn design_and_code_prompts_expose_shadcn_library_guidance_and_active_modes() {
    let (mut ws, screen_id, page_id) = shadcn_workspace_with_library();
    let design_prompt = crate::acp::turn::prompt(
        crate::acp::turn::Mode::Design,
        "Crie uma tela de configurações",
        &ws.active_ds().build_acp_context_block(),
        None,
        &session_tool_names(true),
        "",
    );
    assert!(design_prompt.contains("list_component_sets"));
    assert!(design_prompt.contains("list_variable_collections"));
    assert!(design_prompt.contains("get_shadcn_context"));

    let (composed_raw, _) = dispatch(
        &mut ws,
        "compose_frame",
        &json!({
            "docId": screen_id,
            "parentId": page_id,
            "name": "HandoffFrame",
            "width": 480,
            "height": 320,
            "modes": { "Theme": "Dark", "Style": "Nova" },
            "elements": [
                {
                    "componentName": "Button",
                    "componentProps": {
                        "showLeftIcon": true,
                        "leftIcon": "shadcn:icon/sparkles",
                        "label": "Gerar"
                    }
                }
            ]
        }),
        Access::Canvas,
    )
    .unwrap();
    let frame_id = serde_json::from_str::<Value>(&composed_raw).unwrap()["frameId"]
        .as_str()
        .unwrap()
        .to_string();
    let (ctx_raw, _) = dispatch(
        &mut ws,
        "get_implementation_context",
        &json!({ "docId": screen_id, "nodeId": frame_id }),
        Access::ReadOnly,
    )
    .unwrap();
    let ctx: Value = serde_json::from_str(&ctx_raw).unwrap();
    assert_eq!(ctx["target"]["activeModes"]["Theme"], "Dark");
    assert_eq!(ctx["target"]["activeModes"]["Style"], "Nova");
    let btn_node = ctx["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["type"] == "INSTANCE" && n["componentProps"].is_object())
        .unwrap();
    assert_eq!(btn_node["componentProps"]["showLeftIcon"], json!(true));
    assert_eq!(btn_node["resolvedIcons"]["leftIcon"], json!("sparkles"));
}

#[test]
fn compact_context_keeps_exact_rows_and_exports_safe_design_jsx() {
    let mut ws = WorkspaceState::initialize_with_sample();
    let doc = &mut ws.documents[1];
    let mut button = find_node(doc, "2:18").unwrap().clone();
    button.children.clear();
    let root = &mut doc.pages[0].children[0];
    root.name = "List </Frame>".into();
    root.children = (0..63)
        .map(|n| {
            let mut row = button.clone();
            row.id = format!("row-{n}");
            row.name = format!("Subscription item {n}");
            row.y = 0.125 + n as f64 * 42.25;
            row
        })
        .collect();
    let mut args = json!({"docId":doc.id, "nodeId":root.id, "limit":64});
    let full = read_context(&mut ws, &args);
    args["compact"] = json!(true);
    let small = read_context(&mut ws, &args);
    eprintln!(
        "Repeated rows: {} -> {} bytes",
        full.to_string().len(),
        small.to_string().len()
    );
    assert!(small.to_string().len() * 2 <= full.to_string().len());
    for key in ["target", "components", "tokens", "pending", "nextOffset"] {
        assert_eq!(small[key], full[key]);
    }
    for (index, row) in small["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
        .skip(1)
    {
        let mut expanded = small["elements"][row["template"].as_str().unwrap()].clone();
        expanded
            .as_object_mut()
            .unwrap()
            .extend(row.as_object().unwrap().clone());
        expanded.as_object_mut().unwrap().remove("template");
        for value in expanded.as_object_mut().unwrap().values_mut() {
            if let Some(id) = value["style"].as_str() {
                *value = small["styles"][id].clone();
            }
        }
        assert_eq!(expanded, full["nodes"][index]);
    }
    if std::env::var_os("FIGMIFY_MEASURE_CONTEXT").is_some() {
        eprintln!("FULL {full}");
        eprintln!("COMPACT {small}");
    }
    args["format"] = json!("jsx");
    for tool in ["get_frame_ir", "get_implementation_context"] {
        let (data, changed) = try_execute(&mut ws, tool, &args).unwrap();
        let result: Value = serde_json::from_str(&data).unwrap();
        assert!(!changed);
        let jsx = result["jsx"].as_str().unwrap();
        assert!(jsx.starts_with("<>"));
        assert!(jsx.contains("row-62") && !jsx.contains("</Frame>"));
        assert!(result.get("nodes").is_none());
    }
    args["format"] = json!("html");
    assert!(try_execute(&mut ws, "get_implementation_context", &args).is_err());
    let doc = &ws.documents[1];
    let mut root = doc.pages[0].children[0].clone();
    let more = root.children.clone();
    root.children.extend(more.into_iter().map(|mut row| {
        row.id.push_str("-end");
        row
    }));
    let ir = crate::figma::ir::build_design_ir(&root, &ws.active_ds().code_connect, &[]);
    assert!(
        ir.llm_markdown.len() > 16384,
        "{} bytes",
        ir.llm_markdown.len()
    );
    let prompt = crate::acp::turn::prompt(
        crate::acp::turn::Mode::Code,
        "x",
        "",
        Some((&doc.id, &ir)),
        &code_tool_names(),
        "",
    );
    assert!(prompt.contains("row-62-end") && !prompt.contains("IR parcial"));
}

#[test]
fn compact_context_pages_the_repository_showcase_without_omitting_layers() {
    use crate::figma::{
        parser::{parse_fig_bytes, DocumentRole},
        showcase::generate_showcase_app_fig,
    };
    let mut ws = WorkspaceState::initialize_with_sample();
    let doc = parse_fig_bytes(
        &generate_showcase_app_fig().unwrap(),
        None,
        "example.fig".into(),
        DocumentRole::Screen,
    )
    .unwrap();
    let ids: Vec<_> = doc
        .pages
        .iter()
        .flat_map(|page| &page.children)
        .filter(|n| n.visible)
        .map(|n| n.id.clone())
        .collect();
    let doc_id = doc.id.clone();
    ws.documents.push(doc);
    let mut sizes = [0; 2];
    let mut count = 0;
    for id in ids {
        let mut args = json!({"docId":doc_id,"nodeId":id,"limit":64});
        loop {
            args["compact"] = json!(false);
            let full = read_context(&mut ws, &args);
            args["compact"] = json!(true);
            let small = read_context(&mut ws, &args);
            let ids = |page: &Value| {
                page["nodes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| n["id"].clone())
                    .collect::<Vec<_>>()
            };
            assert_eq!(ids(&full), ids(&small));
            count += ids(&full).len();
            if std::env::var_os("FIGMIFY_MEASURE_CONTEXT").is_some() {
                eprintln!("SHOWCASE {full}");
                eprintln!("DENSE {small}");
            }
            sizes[0] += full.to_string().len();
            sizes[1] += small.to_string().len();
            if small["nextOffset"].is_null() {
                break;
            }
            args["offset"] = small["nextOffset"].clone();
        }
    }
    assert!(count > 0);
    eprintln!("Showcase: {count} nodes, {sizes:?} bytes");
}

#[tokio::test]
async fn grounding_is_only_available_on_code_and_never_writes() {
    let repo = tempfile::tempdir().unwrap();
    let mut ws = WorkspaceState::initialize_with_sample();
    ws.target_repo_path = Some(repo.path().to_owned());
    let expected = crate::code_connect::grounding::report(&ws).unwrap();
    let workspace = Mutex::new(ws);
    let compare: CompareCallback = Arc::new(|| panic!("must not capture"));
    for tool in ["get_design_grounding", "icon_map"] {
        assert!(code_tool_names().contains(&tool.to_owned()));
        assert!(!session_tool_names(true).contains(&tool.to_owned()));
        let call = async |code: bool| {
            bridge_response(
                &workspace, "test", &json!({"token":"test","tool":tool,"args":{}}).to_string(),
                &AtomicBool::new(!code), &|_| panic!("read only"), code.then_some(&compare),
            ).await
        };
        assert!(!call(false).await.ok);
        let answer = call(true).await;
        assert!(answer.ok);
        let data: Value = serde_json::from_str(&answer.text).unwrap();
        assert_eq!(&data, if tool == "icon_map" { &expected["icons"] } else { &expected });
    }
    assert_eq!(std::fs::read_dir(repo.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn design_diff_is_read_only_and_requires_code_and_exact_selection() {
    let repo = tempfile::tempdir().unwrap();
    let mut ws = WorkspaceState::initialize_with_sample();
    ws.target_repo_path = Some(repo.path().to_owned());
    let args = json!({"docId":ws.documents[1].id,"nodeId":"2:18"});
    let workspace = Mutex::new(ws);
    let compare: CompareCallback = Arc::new(|| panic!("must not capture"));
    let call = async |code: bool, args: Value| {
        bridge_response(
            &workspace, "test", &json!({"token":"test","tool":"design_diff","args":args}).to_string(),
            &AtomicBool::new(!code), &|_| panic!("read only"), code.then_some(&compare),
        ).await
    };
    assert!(code_tool_names().iter().any(|name| name=="design_diff"));
    assert!(!session_tool_names(true).iter().any(|name| name=="design_diff"));
    assert!(!call(false,args.clone()).await.ok);
    assert!(!call(true,json!({"path":"other"})).await.ok);
    let result=call(true,args).await;
    assert!(result.ok);
    assert_eq!(result.text,"null");
    assert!(!repo.path().join(".figmify").exists());
}

#[test]
fn lint_is_read_only_and_checks_document_scope() {
    let mut ws = WorkspaceState::initialize_with_sample();
    let args = json!({"docId":ws.documents[1].id, "preset":"strict"});
    let (body, changed) = dispatch(&mut ws, "lint_document", &args, Access::ReadOnly).unwrap();
    assert!(!changed && serde_json::from_str::<Value>(&body).unwrap()["findings"].is_array());
    for (key, value) in [("preset","unsupported"), ("nodeId","missing")] {
        let mut bad = args.clone();
        bad[key] = json!(value);
        assert!(dispatch(&mut ws, "lint_document", &bad, Access::Canvas).is_err());
    }
}

#[test]
fn batch_rolls_back_and_commits_one_canvas_history_entry() {
    let mut ws = WorkspaceState::initialize_with_sample();
    let doc = &ws.documents[1];
    let doc_id = doc.id.clone();
    let frame = &doc.pages[0].children[0];
    let before = frame.name.clone();
    let mut args = json!({"docId":doc_id,"updates":[
        {"nodeId":frame.id,"name":"New name"}, {"nodeId":"unknown","opacity":0.75}
    ]});
    assert!(dispatch(&mut ws, "batch", &args, Access::Canvas).is_err());
    assert_eq!(ws.documents[1].pages[0].children[0].name, before);
    args["updates"][1]["nodeId"] = args["updates"][0]["nodeId"].clone();
    assert!(dispatch(&mut ws, "batch", &args, Access::ReadOnly).is_err());
    assert!(dispatch(&mut ws, "batch", &args, Access::Canvas).unwrap().1);
    assert_eq!(ws.documents[1].pages[0].children[0].opacity, 0.75);
    undo_in_workspace(&mut ws.documents,&mut ws.history,&doc_id).unwrap();
    assert_eq!(ws.documents[1].pages[0].children[0].name, before);
    args["updates"] = json!(vec![args["updates"][0].clone();129]);
    assert!(dispatch(&mut ws, "batch", &args, Access::Canvas).is_err());
}
