use super::*;

#[test]
fn validates_loopback_and_rejects_reserved_ports_and_credentials() {
    for url in [
        "http://localhost:5173/home",
        "https://127.0.0.1:3000",
        "http://[::1]:8080/",
    ] {
        assert!(local_url(url, 9222).is_ok(), "{url}");
    }
    for url in [
        "https://example.org:3000",
        "https://localhost.test:3000",
        "file:///tmp/a",
        "data:text/html,ok",
        "http://127.0.0.1",
        "http://127.0.0.1:0",
        "http://localhost:9222/json",
        "https://[::1]:1420/",
        "http://user@127.0.0.1:5000",
        "http://localhost:3333@example.org:8080",
        "http://127.0.0.1:1420",
    ] {
        assert!(local_url(url, 9222).is_err(), "{url}");
    }
    for (w, h) in [(0, 500), (1024, 0), (u32::MAX, 2), (3840, 2161)] {
        assert!(viewport(w, h).is_err());
    }
}

#[test]
fn preview_url_limit_reports_bytes_without_echoing_the_address() {
    let prefix = "http://127.0.0.1:5173/#privado-";
    let address = format!("{prefix}{}", "a".repeat(8192 - prefix.len()));
    assert!(local_url(&address, 9222).is_ok());
    for longer in [format!("{address}a"), format!("{}é", &address[..8191])] {
        let message = local_url(&longer, 9222).unwrap_err().to_string();
        assert!(message.contains("8.192 bytes"), "{message}");
        assert!(!message.contains("privado"));
    }
}

#[test]
fn browser_actions_use_only_typed_events() {
    let key = json!({"kind":"key","event":"keyDown","key":"a","code":"KeyA","keyCode":65,"text":"a","modifiers":0});
    let action: BrowserAction = serde_json::from_value(key.clone()).unwrap();
    assert_eq!(serde_json::to_value(action).unwrap(), key);
    assert!(serde_json::from_value::<BrowserAction>(
        json!({"kind":"Runtime.evaluate","params":{}})
    )
    .is_err());
}

#[test]
fn reference_fragment_is_static_and_cannot_navigate() {
    for html in [
        "",
        r#"<meta http-equiv=refresh content="0; URL=http://localhost:5000/">"#,
        "<META/HTTP-EQUIV=refresh>",
        "<link rel=preconnect href='https://example.org'>",
        "<iframe srcdoc=''></iframe>",
        "<script>alert(1)</script>",
        "<svg><foreignObject/></svg>",
    ] {
        assert!(validate_reference(html).is_err(), "{html}");
    }
    assert!(validate_reference(
        "<style>body{margin:0}</style><div><!-- -->&lt;script&gt;<svg><defs><linearGradient><stop/></linearGradient></defs><path/></svg></div>"
    ).is_ok());
}

#[test]
fn reference_blocks_even_loopback_requests() {
    let request = json!({"method":"Fetch.requestPaused","params":{
        "requestId":"request", "request":{"url":"http://127.0.0.1:5000/"}
    }});
    let (commit, _) = watch::channel(());
    let (loading, _) = watch::channel(PageLoad::Idle);
    let action = |reference| on_event(&request, 9222, None, &commit, &loading, reference).unwrap();
    assert_eq!(action(true)["method"], "Fetch.failRequest");
    assert_eq!(action(false)["method"], "Fetch.continueRequest");
}

#[test]
fn child_frame_route_changes_do_not_invalidate_the_page() {
    let (commit, mut page) = watch::channel(());
    let (loading, _) = watch::channel(PageLoad::Idle);
    for id in ["child", "main"] {
        let event = json!({"method":"Page.navigatedWithinDocument","params":{"frameId":id}});
        on_event(&event, 9222, Some(&json!("main")), &commit, &loading, false);
        assert_eq!(page.has_changed().unwrap(), id == "main");
        page.borrow_and_update();
    }
}

#[test]
fn unpaired_surrogates_from_the_page_do_not_invalidate_a_message() {
    for (name, expected) in [
        (r"half \ud83d", "half \u{fffd}"),
        (r"\uDE00 half", "\u{fffd} half"),
        (r"\ud83d\ud83d\ude00", "\u{fffd}\u{1f600}"),
        (r"\ud83d\u0041\n", "\u{fffd}A\n"),
        // This is an escaped backslash followed by plain text.
        (r"\\ud83d \ud83d", "\\ud83d \u{fffd}"),
        (r"\ud83d\ude00 é", "\u{1f600} é"),
    ] {
        let raw = format!(r#"{{"id":7,"result":{{"name":"{name}"}}}}"#);
        let msg = parse_message(&raw).unwrap_or_else(|| panic!("{raw}"));
        assert_eq!(msg["id"], 7);
        assert_eq!(msg["result"]["name"], expected);
    }
    for raw in ["", "{", r#"{"id":"\"#, r#"{"id":"\é"}"#, r#"{"a":"\ud83"}"#] {
        assert!(parse_message(raw).is_none(), "{raw}");
    }
}

fn test_browser(
    requests: mpsc::Sender<Request>,
    committed: watch::Receiver<()>,
    loading: watch::Receiver<PageLoad>,
) -> Browser {
    Browser {
        port: 9222,
        chrome: Arc::new(Mutex::new(None)),
        requests,
        committed,
        loading,
        session: "main".into(),
        worker: tokio::spawn(async {}),
        diagnostics: Default::default(),
    }
}

#[tokio::test]
async fn history_waits_for_the_main_page_to_become_active_without_reloading() {
    use futures_util::FutureExt;
    let url = "http://localhost:5173/home";
    let target = |id: &str, url: &str| {
        json!({
            "method":"Target.targetInfoChanged",
            "params":{"targetInfo":{"type":"page","targetId":id,"url":url}}
        })
    };
    let stopped = |id: &str| json!({"method":"Page.frameStoppedLoading","params":{"frameId":id}});
    for (early, ready) in [
        (false, target("main", url)),
        (true, target("main", "http://localhost:5173/home#fragment")),
        (false, stopped("main")),
    ] {
        let (requests, mut rx) = mpsc::channel::<Request>(2);
        let (commit, committed) = watch::channel(());
        let (loading_tx, loading) = watch::channel(PageLoad::Idle);
        let mut browser = test_browser(requests, committed, loading);
        let main = json!("main");
        let event = |msg: Value| {
            on_event(&msg, 9222, Some(&main), &commit, &loading_tx, false);
        };
        let read = browser.action(BrowserAction::Navigate {
            url: "http://localhost:5173/redirect".into(),
        });
        tokio::pin!(read);
        assert!(read.as_mut().now_or_never().is_none());
        let (request, reply) = rx.try_recv().unwrap();
        assert_eq!(request["method"], "Page.navigate");
        event(json!({"method":"Page.frameStartedLoading","params":{"frameId":"main"}}));
        reply
            .send(json!({"result":{"frameId":"main","loaderId":"next"}}))
            .unwrap();
        // A title change can announce the old URL during navigation.
        event(target("main", "http://localhost:5173/previous"));
        if early {
            event(ready.clone());
        }
        event(json!({"method":"Page.frameNavigated","params":{"frame":{"id":"main","url":url}}}));
        if !early {
            event(target("other", url));
            event(target("main", "http://localhost:5173/previous"));
            event(target("main", "about:blank"));
            event(stopped("child"));
            assert!(read.as_mut().now_or_never().is_none());
            assert!(
                rx.try_recv().is_err(),
                "history requested before activation"
            );
            event(ready);
        }
        assert!(read.as_mut().now_or_never().is_none());
        let (request, _) = rx.try_recv().expect("history ready without any timer");
        assert_eq!(request["method"], "Page.getNavigationHistory");
    }
}

enum CapturePath {
    Interactive(BrowserAction),
    SavedPreview,
    Comparison,
}

// A navigation can leave a CDP screenshot without a reply. Drive the real
// Browser methods at their request channel so the race needs no sleeps.
async fn capture_across_navigation(path: CapturePath, invalidate: &[usize]) -> Vec<String> {
    let (requests, mut rx) = mpsc::channel::<Request>(2);
    let (commit, committed) = watch::channel(());
    let (_loading, loading) = watch::channel(PageLoad::Idle);
    let mut browser = test_browser(requests, committed, loading);
    let mut actions = Vec::new();
    let mut stale: Option<oneshot::Sender<Value>> = None;
    let mut shots = 0;
    let mut document = 0;
    let read = async {
        match path {
            CapturePath::Interactive(action) => browser.action(action).await,
            CapturePath::SavedPreview => browser.preview_capture().await,
            CapturePath::Comparison => browser.comparison_capture().await,
        }
    };
    tokio::pin!(read);
    let frame = loop {
        let (request, reply) = tokio::select! {
            result = &mut read => break result.unwrap(),
            request = rx.recv() => request.unwrap(),
        };
        if let Some(old) = stale.take() {
            assert!(old.is_closed(), "the previous screenshot must be abandoned");
        }
        let url = format!("http://localhost:5173/{document}");
        let result = match request["method"].as_str().unwrap() {
            method @ ("Input.dispatchMouseEvent" | "Page.reload") => {
                actions.push(method.to_owned());
                if method == "Page.reload" {
                    commit.send(()).unwrap();
                }
                json!({})
            }
            "Page.getFrameTree" => json!({"frameTree":{"frame":{"id":"main","url":url}}}),
            "Page.createIsolatedWorld" => json!({"executionContextId":document+1}),
            "Runtime.evaluate" => json!({"result":{"value":true}}),
            "Page.getNavigationHistory" => json!({"currentIndex":0,"entries":[{"url":url}]}),
            "Page.getLayoutMetrics" => {
                json!({"cssVisualViewport":{"clientWidth":390,"clientHeight":844}})
            }
            "Page.captureScreenshot" => {
                shots += 1;
                if invalidate.contains(&shots) {
                    stale = Some(reply);
                    document += 1;
                    commit.send(()).unwrap();
                    continue;
                }
                json!({"data":format!("image{document}")})
            }
            other => panic!("unexpected CDP method {other}"),
        };
        // Restoration of a cancelled comparison has no waiting receiver.
        let _ = reply.send(json!({"result":result}));
    };
    assert_eq!(document, invalidate.len());
    assert_eq!(frame.url, format!("http://localhost:5173/{document}"));
    assert!(frame.image.ends_with(&format!(",image{document}")));
    actions
}

#[tokio::test]
async fn navigation_replaces_pending_frame_without_replaying_mouse_or_reload() {
    let click = BrowserAction::Mouse {
        event: "mouseReleased".into(),
        x: 10.,
        y: 10.,
        delta_x: 0.,
        delta_y: 0.,
        buttons: 0,
        click_count: 1,
    };
    for (action, expected) in [
        (click, "Input.dispatchMouseEvent"),
        (BrowserAction::Reload, "Page.reload"),
    ] {
        assert_eq!(
            capture_across_navigation(CapturePath::Interactive(action), &[1, 2, 3, 4]).await,
            [expected]
        );
    }
}

#[tokio::test]
async fn navigation_replaces_the_pending_saved_preview() {
    assert!(capture_across_navigation(CapturePath::SavedPreview, &[1])
        .await
        .is_empty());
}

#[tokio::test]
async fn navigation_during_second_comparison_image_restarts_the_sample() {
    assert!(capture_across_navigation(CapturePath::Comparison, &[2])
        .await
        .is_empty());
}

#[cfg(feature = "integration-inputs")]
#[tokio::test]
#[ignore = "Requer Google Chrome local e sockets loopback"]
async fn chrome_comparison_waits_for_reload_then_renders_only_static_pixels() {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", server.local_addr().unwrap());
    let (requested, mut requests) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        let first = Arc::new(std::sync::atomic::AtomicBool::new(true));
        while let Ok((mut client, _)) = server.accept().await {
            let requested = requested.clone();
            let first = first.clone();
            tokio::spawn(async move {
                let mut buf = [0; 4096];
                let Ok(n) = client.read(&mut buf).await else {
                    return;
                };
                let path = String::from_utf8_lossy(&buf[..n])
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("")
                    .to_string();
                if path.is_empty() {
                    return;
                }
                let _ = requested.send(path.clone());
                let html = match path.as_str() {
                    "/" => {
                        if first.swap(false, std::sync::atomic::Ordering::Relaxed) {
                            "<body style='background:red'>"
                        } else {
                            sleep(Duration::from_millis(350)).await;
                            "<body style='background:red'><img hidden src='/broken' onerror='document.body.style.background=\"green\"'>"
                        }
                    }
                    "/broken" => {
                        sleep(Duration::from_millis(140)).await;
                        "not an image"
                    }
                    _ => "",
                };
                let _ = client.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{html}").as_bytes()).await;
            });
        }
    });
    let mut site = Browser::open(&url, 51, 47).await.unwrap();
    let initial = site.comparison_capture().await.unwrap();
    // External DevTools reload. The old document remains visible while the
    // server delays the new response and the broken image resolves.
    site.call("Page.reload", json!({})).await.unwrap();
    let actual = site.comparison_capture().await.unwrap();
    assert_ne!(initial.image, actual.image);
    assert_eq!(actual.url, url);
    assert_eq!((actual.width, actual.height), (51, 47));
    let green = render_reference("<style>body{background:green}</style>", 51, 47)
        .await
        .unwrap();
    use base64::{engine::general_purpose::STANDARD, Engine};
    let png = STANDARD
        .decode(green.strip_prefix("data:image/png;base64,").unwrap())
        .unwrap();
    assert_eq!(png[16..20], 51u32.to_be_bytes());
    assert_eq!(png[20..24], 47u32.to_be_bytes());
    assert_eq!(actual.image, green);
    let html = format!(
        r#"
        <style>@import url('{url}forbidden');body {{margin:0;background:red}}</style>
        <div style="width:51px;height:47px;background-image:url({green})">
          <svg width="1" height="1" onload="document.body.innerHTML=''"></svg>
        </div>
    "#
    );
    let reference = render_reference(&html, 51, 47).await.unwrap();
    assert_eq!(reference, green);
    let mut paths = Vec::new();
    while let Ok(path) = requests.try_recv() {
        paths.push(path);
    }
    assert_eq!(paths.iter().filter(|s| *s == "/").count(), 2);
    assert!(paths.iter().any(|s| s == "/broken"));
    assert!(!paths.iter().any(|s| s == "/forbidden"));
    assert_eq!(site.comparison_capture().await.unwrap().image, actual.image);
}

#[test]
fn history_hides_initial_blank_and_nonlocal_entries() {
    let mut state = json!({"currentIndex":1,"entries":[
        {"id":1,"url":"about:blank"},
        {"id":2,"url":"http://localhost:3000/"},
        {"id":3,"url":"http://localhost:3000/orders"},
        {"id":4,"url":"http://example.org:3000"}
    ]});
    assert_eq!(neighbors(&state, 9222), (None, Some(3)));
    state["currentIndex"] = json!(2);
    assert_eq!(neighbors(&state, 9222), (Some(2), None));
}

#[cfg(feature = "integration-inputs")]
async fn check_shared_page(port: u16, url: &str) {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../node_modules");
    let server = super::code_browser::devtools_server(&root, port).unwrap();
    let mut process = tokio::process::Command::new(server["command"].as_str().unwrap());
    for var in server["env"].as_array().unwrap() {
        process.env(
            var["name"].as_str().unwrap(),
            var["value"].as_str().unwrap(),
        );
    }
    let mut child = process
        .args(
            server["args"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap()),
        )
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let tool = |id: i32, name: &str, args: Value| {
        json!({
            "jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}
        })
    };
    for message in [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-06-18","capabilities":{},
            "clientInfo":{"name":"figmify-test","version":"1"}
        }}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        tool(2, "list_pages", json!({})),
        tool(3, "take_snapshot", json!({"pageId":1})),
        tool(
            4,
            "navigate_page",
            json!({"pageId":1,"type":"url","url":format!("{url}/via-mcp")}),
        ),
        tool(5, "list_console_messages", json!({"pageId":1})),
        tool(6, "list_network_requests", json!({"pageId":1})),
        tool(7, "take_screenshot", json!({"pageId":1})),
    ] {
        stdin
            .write_all(format!("{message}\n").as_bytes())
            .await
            .unwrap();
        let Some(id) = message["id"].as_u64() else {
            continue;
        };
        loop {
            let response: Value =
                serde_json::from_str(&lines.next_line().await.unwrap().unwrap()).unwrap();
            if response["id"] != id {
                continue;
            }
            assert!(
                response["error"].is_null() && response["result"]["isError"] != true,
                "{response}"
            );
            let content = &response["result"]["content"];
            match id {
                2 => assert!(content.to_string().contains(url)),
                3 => assert!(content.to_string().contains("figmify-test")),
                7 => assert!(content
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|item| item["type"] == "image")),
                _ => {}
            }
            break;
        }
    }
    child.kill().await.unwrap();
}

#[cfg(feature = "integration-inputs")]
async fn preview_server() -> String {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", server.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut client, _)) = server.accept().await {
            tokio::spawn(async move {
                let mut request = [0; 4096];
                let _ = client.read(&mut request).await;
                let response = if request.starts_with(b"GET /redirect ") {
                    "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1420/rejected\r\nConnection: close\r\n\r\n"
                } else if request.starts_with(b"GET /home ") {
                    "HTTP/1.1 302 Found\r\nLocation: /#home\r\nConnection: close\r\n\r\n"
                } else {
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n<input autofocus oninput='document.title=this.value'><a href='/next' style='display:block;height:300px'>Next</a>"
                };
                let _ = client.write_all(response.as_bytes()).await;
            });
        }
    });
    url
}

#[cfg(feature = "integration-inputs")]
#[tokio::test]
#[ignore = "Requer Google Chrome local e sockets loopback"]
async fn chrome_first_capture_after_local_redirect_needs_no_retry_or_reload() {
    let url = preview_server().await;
    let mut site = Browser::open(&format!("{url}home"), 390, 844)
        .await
        .unwrap();
    // Bypass the interactive retry loop so the very first history read must succeed.
    let frame = timeout(Duration::from_secs(10), site.capture(false))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(frame.url, format!("{url}#home"));
    assert!(!frame.can_back && !frame.can_forward);
    let navigation = site.call("Runtime.evaluate", json!({
        "expression":"performance.getEntriesByType('navigation').map(n => [n.type, n.redirectCount])",
        "returnByValue":true
    })).await.unwrap();
    assert_eq!(navigation["result"]["value"], json!([["navigate", 1]]));
}

#[cfg(feature = "integration-inputs")]
#[tokio::test]
#[ignore = "Requer Google Chrome local e sockets loopback"]
async fn chrome_stays_open_when_the_page_uses_an_unpaired_surrogate() {
    let url = preview_server().await;
    let mut site = Browser::open(&url, 390, 844).await.unwrap();
    site.preview_capture().await.unwrap();
    let state = site
        .call(
            "Runtime.evaluate",
            json!({"userGesture":true, "awaitPromise":true, "returnByValue":true, "expression":r#"(async () => {
                const frame = document.createElement('iframe');
                frame.name = 'half \ud83d';
                frame.src = '/child';
                const loaded = new Promise(resolve => frame.onload = resolve);
                document.body.append(frame);
                await loaded;
                window.open('/popup', 'half \ud83d');
                return ['half \ud83d', performance.timeOrigin];
            })()"#}),
        )
        .await
        .unwrap();
    // Replies are normalized as well, not only notifications.
    assert_eq!(state["result"]["value"][0], "half \u{fffd}");
    let frame = site.action(BrowserAction::Frame).await.unwrap();
    assert_eq!(frame.url, url);
    let origin = site
        .call(
            "Runtime.evaluate",
            json!({"expression":"performance.timeOrigin"}),
        )
        .await
        .unwrap();
    assert_eq!(state["result"]["value"][1], origin["result"]["value"]);
}

#[cfg(feature = "integration-inputs")]
#[tokio::test]
#[ignore = "Requer Google Chrome local e sockets loopback"]
async fn chrome_preview_url_limit_allows_recovery_in_the_same_document() {
    let url = preview_server().await;
    let mut site = Browser::open(&url, 390, 844).await.unwrap();
    site.preview_capture().await.unwrap();
    let initial = site
        .call(
            "Runtime.evaluate",
            json!({"expression": "history.replaceState(null, '', '#' + 'p'.repeat(8300)); performance.timeOrigin"}),
        )
        .await
        .unwrap();
    let error = site.action(BrowserAction::Frame).await.err().unwrap();
    assert!(error.to_string().contains("8.192 bytes"), "{error}");
    let restored = site
        .call(
            "Runtime.evaluate",
            json!({"expression": "history.replaceState(null, '', location.pathname); performance.timeOrigin"}),
        )
        .await
        .unwrap();
    assert_eq!(site.action(BrowserAction::Frame).await.unwrap().url, url);
    assert!(initial["result"]["value"].is_number());
    assert_eq!(initial["result"]["value"], restored["result"]["value"]);
}

#[cfg(feature = "integration-inputs")]
#[tokio::test]
#[ignore = "Requer Google Chrome local e sockets loopback"]
async fn chrome_unstable_comparison_is_withheld_and_the_preview_still_works() {
    let url = preview_server().await;
    let mut site = Browser::open(&url, 120, 80).await.unwrap();
    site.comparison_capture().await.unwrap();
    site.call(
        "Runtime.evaluate",
        json!({"expression":r#"(() => {
        document.body.innerHTML = '<main style="height:600px"></main>';
        scrollTo(0,150);
        let n = 0;
        function draw() {
            document.body.style.backgroundColor = 'rgb(' + (++n % 255) + ',0,0)';
            requestAnimationFrame(draw);
        }
        draw();
    })()"#}),
    )
    .await
    .unwrap();
    let result = site.comparison_capture().await;
    assert!(result
        .err()
        .is_some_and(|e| e.to_string().contains("instável")));
    assert!(site
        .action(BrowserAction::Capture)
        .await
        .unwrap()
        .image
        .starts_with("data:image/png"));
    let y = site
        .call("Runtime.evaluate", json!({"expression":"scrollY"}))
        .await
        .unwrap();
    assert_eq!(y["result"]["value"], 150);
}

#[cfg(feature = "integration-inputs")]
#[tokio::test]
#[ignore = "Requer Google Chrome local e sockets loopback"]
async fn chrome_comparison_preserves_the_current_scroll_when_a_route_changes() {
    let url = preview_server().await;
    let mut site = Browser::open(&url, 120, 80).await.unwrap();
    site.preview_capture().await.unwrap();
    for y in [150, 60] {
        let setup = format!(
            r#"
            scrollTo(0, {y});
            addEventListener('scroll', function changeRoute() {{
                if (scrollY !== 0) return;
                removeEventListener('scroll', changeRoute);
                history.replaceState(null, '', '#route-{y}');
            }});
            scrollY
        "#
        );
        let before = site
            .call("Runtime.evaluate", json!({"expression":setup}))
            .await
            .unwrap();
        assert_eq!(before["result"]["value"], y);
        let frame = site.comparison_capture().await.unwrap();
        assert_eq!(frame.url, format!("{url}#route-{y}"));
        let after = site
            .call("Runtime.evaluate", json!({"expression":"scrollY"}))
            .await
            .unwrap();
        assert_eq!(after["result"]["value"], y);
    }
}

#[cfg(feature = "integration-inputs")]
#[tokio::test]
#[ignore = "Requer Google Chrome local e sockets loopback"]
async fn chrome_comparison_restores_nested_scroll_and_web_animations() {
    let url = preview_server().await;
    let mut site = Browser::open(&url, 120, 80).await.unwrap();
    site.comparison_capture().await.unwrap();
    let setup = r#"(() => {
        document.body.innerHTML = `<style>
            *{scroll-behavior:smooth}
            body{margin:0;height:600px;width:800px;background:red}
            section{width:120px;height:80px;overflow:auto;background:blue}
            main{height:400px;width:400px}
            div{background:lime;height:80px;width:120px;outline:none}
            main{animation:arrive 60s forwards paused}
            @keyframes arrive {from{transform:translateY(80px)}to{transform:translateY(0)}}
        </style>
        <section><main><div tabindex="0"></div></main></section>`;
        const el = document.querySelector('div');
        el.focus();
        const pulse = el.animate([{opacity:0},{opacity:1}], {duration:1000, iterations:Infinity});
        pulse.pause();
        pulse.currentTime = 300;
        document.querySelector('section').scrollTo({left:70,top:100,behavior:'instant'});
        scrollTo({left:100,top:200,behavior:'instant'});
        return true;
    })()"#;
    site.call("Runtime.evaluate", json!({"expression":setup}))
        .await
        .unwrap();
    let state = r#"(() => {
        const section = document.querySelector('section');
        const [anim] = document.activeElement.getAnimations();
        return [scrollX, scrollY, section.scrollLeft, section.scrollTop, document.activeElement.tagName,
            anim.playState, anim.currentTime, getComputedStyle(document.activeElement).opacity,
            document.adoptedStyleSheets.length, document.getAnimations().length];
    })()"#;
    let expected = json!([100, 200, 70, 100, "DIV", "paused", 300, "0.3", 0, 2]);
    let green = render_reference("<style>body{background:lime}</style>", 120, 80)
        .await
        .unwrap();
    for _ in 0..2 {
        let shot = site.comparison_capture().await.unwrap();
        let after = site
            .call(
                "Runtime.evaluate",
                json!({"expression":state, "returnByValue":true}),
            )
            .await
            .unwrap();
        assert_eq!(after["result"]["value"], expected);
        assert_eq!(
            super::visual_diff::compare(&green, &shot.image, 120, 80, &[])
                .unwrap()
                .above16,
            0
        );
    }

    // Signal the exact moment the capture reaches the origin. Dropping the
    // future here reproduces a cancelled turn without racing a wall clock.
    site.call(
        "Runtime.evaluate",
        json!({"expression":r#"
        addEventListener('scroll', () => {
            if (!scrollY) history.replaceState({}, '', '#comparing');
        });
    "#}),
    )
    .await
    .unwrap();
    let mut signal = site.committed.clone();
    signal.borrow_and_update();
    tokio::select! {
        _ = signal.changed() => {},
        _ = site.comparison_capture() => panic!("expected intermediate scroll signal"),
    }
    let after = site
        .call(
            "Runtime.evaluate",
            json!({"expression":state, "returnByValue":true}),
        )
        .await
        .unwrap();
    assert_eq!(after["result"]["value"], expected);
}

#[cfg(feature = "integration-inputs")]
#[tokio::test]
#[ignore = "Requer Google Chrome local, Node, chrome-devtools-mcp e sockets loopback"]
async fn chrome_preview_navigation_and_input() {
    use BrowserAction::*;
    let url = preview_server().await;
    let mut chrome = Browser::open(&url, 640, 480).await.unwrap();
    let port = chrome.port();
    let frame = chrome.action(Frame).await.unwrap();
    assert!(frame.image.starts_with("data:image/jpeg;base64,/9j"));
    assert!(chrome
        .action(Capture)
        .await
        .unwrap()
        .image
        .starts_with("data:image/png;base64,iVBOR"));
    assert_eq!(frame.url, url);
    assert!(!frame.can_back && !frame.can_forward);
    for event in ["mousePressed", "mouseReleased"] {
        chrome
            .action(Mouse {
                event: event.into(),
                x: 48.0,
                y: 110.0,
                buttons: u8::from(event == "mousePressed"),
                click_count: 1,
                delta_x: 0.,
                delta_y: 0.,
            })
            .await
            .unwrap();
    }
    let next = chrome.action(Frame).await.unwrap();
    assert_eq!(next.url, format!("{url}next"));
    assert!(next.can_back);
    assert!(chrome.action(Back).await.unwrap().can_forward);
    assert_eq!(chrome.action(Forward).await.unwrap().url, next.url);
    assert_eq!(chrome.action(Reload).await.unwrap().url, next.url);
    let resized = chrome
        .action(Resize {
            width: 390,
            height: 844,
        })
        .await
        .unwrap();
    assert_eq!((resized.width, resized.height), (390, 844));
    assert!(chrome
        .action(Navigate {
            url: format!("{url}redirect")
        })
        .await
        .is_err());
    assert_eq!(chrome.action(Frame).await.unwrap().url, next.url);
    for event in ["keyDown", "keyUp"] {
        chrome
            .action(Key {
                event: event.into(),
                key: "f".into(),
                code: "KeyF".into(),
                modifiers: 0,
                key_code: 70,
                text: if event == "keyDown" {
                    "f".into()
                } else {
                    String::new()
                },
            })
            .await
            .unwrap();
    }
    chrome
        .action(Insert {
            text: "igmify-test".to_owned(),
        })
        .await
        .unwrap();
    timeout(Duration::from_secs(20), check_shared_page(port, &next.url))
        .await
        .unwrap();
    assert_eq!(
        chrome.action(Frame).await.unwrap().url,
        format!("{}/via-mcp", next.url)
    );
    // The app owns the PNG and its destination. Capture the page after MCP
    // navigated it, without passing a repository path to the MCP server.
    let repo_dir = tempfile::tempdir().unwrap();
    let preview = crate::acp::turn::Preview::new(repo_dir.path());
    let frame = chrome.action(Capture).await.unwrap();
    assert_eq!(frame.url, format!("{}/via-mcp", next.url));
    assert_eq!((frame.width, frame.height), (resized.width, resized.height));
    preview.save_capture(&frame.image).unwrap();
    assert_eq!(
        preview.read().unwrap().as_deref(),
        Some(frame.image.as_str())
    );
    let mut files = std::fs::read_dir(repo_dir.path().join(".figmify")).unwrap();
    let file = files.next().unwrap().unwrap().path();
    assert!(files.next().is_none());
    assert!(file.is_file() && file.extension().is_some_and(|ext| ext == "png"));
    let png = std::fs::read(file).unwrap();
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(png[16..20], frame.width.to_be_bytes());
    assert_eq!(png[20..24], frame.height.to_be_bytes());

    let profile = chrome.chrome.lock().as_ref().unwrap().profile.clone();
    drop(chrome);
    assert!(!profile.exists());
    assert!(tokio::net::TcpStream::connect(("127.0.0.1", port))
        .await
        .is_err());
    // Also exercise immediate teardown, e.g. when the first URL fails.
    let (started, _, _) = timeout(Duration::from_secs(10), Chrome::start())
        .await
        .unwrap()
        .unwrap();
    let profile = started.profile.clone();
    drop(started);
    sleep(Duration::from_millis(100)).await;
    assert!(!profile.exists());
}

#[test]
fn inspect_point_validation_and_source_location_sanitization_protect_boundaries() {
    assert_eq!(inspect::validate_inspect_point(120.5, 240.0).unwrap(), (120.5, 240.0));
    for (x, y) in [(-1.0, 10.0), (10.0, -0.5), (3841.0, 10.0), (10.0, 2161.0), (f64::NAN, 10.0), (f64::INFINITY, 0.0)] {
        assert!(inspect::validate_inspect_point(x, y).is_err(), "{x},{y}");
    }

    let root = tempfile::tempdir().unwrap();
    let repo = root.path();
    assert_eq!(
        inspect::sanitize_source_location(
            Some(&format!("{}/src/components/Button.tsx:42:13", repo.display())),
            Some(repo),
        )
        .as_deref(),
        Some("src/components/Button.tsx:42:13")
    );
    // Outside paths must never expose home directories or absolute paths.
    assert_eq!(
        inspect::sanitize_source_location(
            Some("/Users/alice/secret/private-lib/Widget.tsx:18"),
            Some(repo),
        )
        .as_deref(),
        Some("Widget.tsx:18")
    );
    assert_eq!(
        inspect::sanitize_source_location(Some("src/App.tsx?t=1234:15"), Some(repo)).as_deref(),
        Some("src/App.tsx:15")
    );
    assert_eq!(inspect::sanitize_source_location(Some(""), Some(repo)), None);
    assert_eq!(inspect::sanitize_source_location(None, Some(repo)), None);
}

#[cfg(feature = "integration-inputs")]
#[tokio::test]
#[ignore = "Requer Google Chrome local e sockets loopback"]
async fn chrome_inspects_element_and_walks_parents_without_mutating_page() {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    let html = r#"<!doctype html><html lang="pt-BR"><head><meta charset="utf-8"><style>
        body { margin: 0; font-family: sans-serif; }
        .card { position: absolute; left: 40px; top: 40px; width: 260px; height: 140px; padding: 16px; background: rgb(245, 247, 250); border-radius: 12px; }
        #cta { width: 180px; height: 44px; background: rgb(72, 59, 232); color: rgb(255, 255, 255); border: 0; border-radius: 8px; }
        #secret { position: absolute; left: 40px; top: 220px; width: 180px; height: 32px; }
    </style></head><body>
        <section class="card" data-testid="checkout-card">
            <button id="cta" aria-label="Finalizar compra" onclick="window.__clicked = true">Finalizar</button>
        </section>
        <input id="secret" type="password" value="super-secret-token" />
        <div id="form" style="position: absolute; left: 340px; top: 40px; width: 200px">
            <div id="note" contenteditable style="height: 40px">typed-note</div>
            <textarea>typed-draft</textarea>
        </div>
    </body></html>"#;

    let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/checkout", server.local_addr().unwrap());
    let body = html.to_owned();
    tokio::spawn(async move {
        while let Ok((mut client, _)) = server.accept().await {
            let body = body.clone();
            tokio::spawn(async move {
                let mut buf = [0; 4096];
                if let Ok(1..) = client.read(&mut buf).await {
                    let _ = client
                        .write_all(
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}"
                            )
                            .as_bytes(),
                        )
                        .await;
                }
            });
        }
    });

    let mut chrome = Browser::open(&url, 640, 400).await.unwrap();
    let button = chrome
        .inspect_element(100.0, 72.0, 0, None)
        .await
        .unwrap()
        .expect("button element should be found");
    assert_eq!(button.tag, "button");
    assert_eq!(button.id.as_deref(), Some("cta"));
    assert_eq!(button.aria_label.as_deref(), Some("Finalizar compra"));
    assert_eq!(button.text_preview.as_deref(), Some("Finalizar"));
    assert!(button.has_parent);
    assert_eq!(button.page_url, url);

    // Walking up one ancestor selects the enclosing card section without clicking the button.
    let card = chrome
        .inspect_element(100.0, 72.0, 1, None)
        .await
        .unwrap()
        .expect("parent card should be found");
    assert_eq!(card.tag, "section");
    assert_eq!(card.test_id.as_deref(), Some("checkout-card"));
    assert_eq!(card.ancestor_depth, 1);

    // Password inputs must NEVER expose their value in textPreview.
    let password = chrome
        .inspect_element(80.0, 232.0, 0, None)
        .await
        .unwrap()
        .expect("input element should be found");
    assert_eq!(password.tag, "input");
    assert_eq!(password.text_preview, None);
    let serialized = serde_json::to_string(&password).unwrap();
    assert!(!serialized.contains("super-secret-token"));

    // Neither may a parent repeat what was typed in the fields inside it.
    let form = chrome
        .inspect_element(360.0, 60.0, 1, None)
        .await
        .unwrap()
        .expect("parent of the editable text should be found");
    assert_eq!(form.id.as_deref(), Some("form"));
    assert_eq!(form.text_preview, None);
}

#[cfg(feature = "integration-inputs")]
#[tokio::test]
#[ignore = "Requer Google Chrome local e sockets loopback"]
async fn chrome_picker_crosses_frames_and_shadow_and_restores_motion_without_leaking_errors() {
    let mut chrome = Browser::open(&preview_server().await, 640, 400).await.unwrap();
    let setup = r#"(() => {
        document.body.innerHTML = '<iframe style="position:absolute;left:40px;top:30px;border:4px solid"></iframe><div style="position:fixed;inset:0"></div><vite-error-overlay></vite-error-overlay>';
        const root = document.querySelector('iframe').contentDocument.body.attachShadow({mode:"open"});
        root.innerHTML = '<button id="buy" style="width:160px;height:60px">Buy</button><textarea>private-data</textarea>';
        root.firstChild.__reactFiber$test = {type:function Buy(){},_debugSource:{fileName:"src/Buy.tsx",lineNumber:4,columnNumber:7}};
        window.motion = document.body.animate({opacity:[.9,1]}, {duration:6000,iterations:Infinity});
        window.paused = document.body.animate({opacity:[.9,1]}, {duration:6000,iterations:Infinity});
        paused.pause();
        console.error("private-data");
        setTimeout(() => {throw new TypeError("private-data")}, 5);
    })()"#;
    let result = chrome.call("Runtime.evaluate", json!({"expression":setup})).await.unwrap();
    assert!(result["exceptionDetails"].is_null(), "{result}");
    chrome.freeze_picker(true).await.unwrap();
    sleep(Duration::from_millis(150)).await;
    let states = json!({"expression":"motion.playState + ',' + paused.playState"});
    assert_eq!(chrome.call("Runtime.evaluate",states.clone()).await.unwrap()["result"]["value"], "paused,paused");
    let item = chrome.inspect_element(74.,60.,0,None).await.unwrap().unwrap();
    assert_eq!(item.component_name.as_deref(),Some("Buy"));
    assert_eq!(item.source_location.as_deref(),Some("src/Buy.tsx:4:7"));
    assert!(item.selector.contains(" >>iframe>> ") && item.selector.contains(" >>> "), "{}",item.selector);
    assert_eq!((item.rect.x,item.rect.y),(52.,42.));
    assert_eq!(chrome.inspect_element(74.,60.,2,None).await.unwrap().unwrap().tag,"iframe");
    chrome.freeze_picker(false).await.unwrap();
    assert_eq!(chrome.call("Runtime.evaluate",states).await.unwrap()["result"]["value"], "running,paused");
    chrome.check_overlay().await;
    let log = serde_json::to_string(&chrome.diagnostics.lock().since(0)).unwrap();
    assert!(log.contains("TypeError") && log.contains("Erro no console") && log.contains("Vite"),"{log}");
    assert!(!log.contains("private-data"));
}

#[cfg(feature = "integration-inputs")]
#[tokio::test]
#[ignore = "Requer Google Chrome local e sockets loopback"]
async fn chrome_capture_keeps_visible_flex_items_at_their_scrolled_positions() {
    let mut chrome = Browser::open(&preview_server().await, 640, 500).await.unwrap();
    chrome.call("Runtime.evaluate", json!({"expression": r#"
        document.head.innerHTML = '<style>body{margin:0;display:flex;flex-direction:column}section{height:100px;flex:none}</style>';
        document.body.innerHTML = Array.from({length:10}, (_, i) => '<section>Item ' + (i+1) + '</section>').join('');
        window.scrollTo(0, 500);
    "#})).await.unwrap();
    let mut ws = crate::workspace::WorkspaceState::empty();
    chrome.measure_dom().await.unwrap().import(&mut ws).unwrap();
    let body = &ws.documents[0].pages[0].children[0].children[0];
    assert_eq!(body.children.len(), 5);
    for (index, item) in body.children.iter().enumerate() {
        assert_eq!(item.children[0].text.as_ref().unwrap().characters, format!("Item {}", index + 6));
        assert_eq!(body.y + item.y, index as f64 * 100.);
    }
    assert_eq!(chrome.call("Runtime.evaluate", json!({"expression":"scrollY"})).await.unwrap()["result"]["value"], 500);
}

#[cfg(feature = "integration-inputs")]
#[tokio::test]
#[ignore = "Requer Google Chrome local e sockets loopback"]
async fn chrome_captures_editable_local_layers_and_modes_in_one_reversible_transaction() {
    use crate::editor::library::{undo_in_workspace,redo_in_workspace};
    let mut chrome = Browser::open(&preview_server().await, 640, 400).await.unwrap();
    chrome.call("Runtime.evaluate", json!({"expression":r#"
        document.documentElement.className='keep dark';
        document.head.innerHTML='<style>:root{--action:#112233}.dark{--action:#abcdef}</style>';
        document.body.innerHTML='<section style="display:flex;gap:12px;background:var(--action);border-radius:9px;border:2px solid red;padding:10px"><span>Comprar</span><input type=password value=private><svg width=20 height=20><path d="M1 1L19 1L10 19Z" /></svg></section>';
    "#})).await.unwrap();
    let capture = chrome.measure_dom().await.unwrap();
    assert_eq!(chrome.call("Runtime.evaluate",json!({"expression":"document.documentElement.className"})).await.unwrap()["result"]["value"],"keep dark");
    let mut ws = crate::workspace::WorkspaceState::empty();
    capture.import(&mut ws).unwrap();
    let doc = &ws.documents[0];
    let id = doc.id.clone();
    let section = &doc.pages[0].children[0].children[0].children[0];
    assert_eq!(section.auto_layout.as_ref().unwrap().spacing,12.);
    assert_eq!(section.corner_radius,9.);
    assert_eq!(section.stroke_weight,2.);
    assert_eq!(section.fills[0].color.as_ref().unwrap().to_hex(),"#ABCDEF");
    assert_eq!(section.children[0].children[0].text.as_ref().unwrap().characters,"Comprar");
    assert!(!section.children[2].children[0].vector_paths.is_empty());
    assert!(!serde_json::to_string(&doc).unwrap().contains("private"));
    assert_eq!(doc.variables[0].mode_values["light"],"#112233ff");
    let bytes = crate::figma::roundtrip::serialize_document_to_fig_bytes(doc,None,&Default::default(),&Default::default()).unwrap();
    let saved = crate::figma::parser::parse_fig_bytes_with_archive(&bytes,None,"Capture.fig".into(),crate::figma::parser::DocumentRole::Screen).unwrap().0;
    assert!(serde_json::to_string(&saved).unwrap().contains("Comprar"));
    undo_in_workspace(&mut ws.documents,&mut ws.history,&id).unwrap();
    assert!(ws.documents[0].variables.is_empty());
    assert!(ws.documents[0].pages[0].children[0].children.is_empty());
    redo_in_workspace(&mut ws.documents,&mut ws.history,&id).unwrap();
    assert_eq!(ws.documents[0].variables.len(),1);
}

#[cfg(feature = "integration-inputs")]
#[tokio::test]
#[ignore = "Requer Google Chrome local e sockets loopback"]
async fn chrome_live_grid_is_independent_of_the_shared_page_and_comparison_viewport() {
    use super::viewports::{Grid,Size};
    let url=preview_server().await;
    let mut chrome=Browser::open(&url,600,400).await.unwrap();
    chrome.call("Runtime.evaluate",json!({"expression":"document.title='preserved'"})).await.unwrap();
    let mut grid=Grid::default();
    let sizes=vec![Size{width:390,height:844},Size{width:768,height:900},Size{width:1440,height:900}];
    assert!(grid.refresh(&mut chrome,vec![sizes[0];4]).await.is_err());
    for _ in 0..2 {
        let frames=grid.refresh(&mut chrome,sizes.clone()).await.unwrap();
        assert_eq!(frames.iter().map(|f|f.width).collect::<Vec<_>>(),vec![390,768,1440]);
        assert!(frames.iter().all(|f|f.url==url && f.image.starts_with("data:image/")));
    }
    grid.refresh(&mut chrome,vec![]).await.unwrap();
    assert_eq!(chrome.call("Runtime.evaluate",json!({"expression":"document.title"})).await.unwrap()["result"]["value"],"preserved");
    let frame=chrome.comparison_capture().await.unwrap();
    assert_eq!((frame.width,frame.height),(600,400));
}
