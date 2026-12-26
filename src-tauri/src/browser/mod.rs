//! A preview and Chrome DevTools MCP share a single page in a disposable Chrome.
//! Only typed input, navigation and pixels cross the Tauri boundary. The CDP
//! endpoint comes from the child profile, never from the site or the frontend.
use crate::error::{AppError, AppResult};
use futures_util::{SinkExt, StreamExt};
use parking_lot::Mutex;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::Arc,
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::JoinHandle,
    time::{sleep, timeout},
};
use tokio_tungstenite::{
    connect_async_with_config,
    tungstenite::{protocol::WebSocketConfig, Message},
};

#[derive(Serialize, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum BrowserAction {
    FreezePicker { enabled: bool },
    Diagnostics { include: bool, clear: bool },
    Frame,
    Capture,
    Reload,
    Back,
    Forward,
    Navigate {
        url: String,
    },
    Resize {
        width: u32,
        height: u32,
    },
    Mouse {
        event: String,
        x: f64,
        y: f64,
        #[serde(default)]
        delta_x: f64,
        #[serde(default)]
        delta_y: f64,
        #[serde(default)]
        buttons: u8,
        #[serde(default)]
        click_count: u8,
    },
    Key {
        event: String,
        key: String,
        code: String,
        modifiers: u8,
        key_code: u32,
        #[serde(default)]
        text: String,
    },
    Insert {
        text: String,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserFrame {
    pub url: String,
    pub image: String,
    pub width: u32,
    pub height: u32,
    pub can_back: bool,
    pub can_forward: bool,
    pub diagnostics: Vec<diagnostics::Diagnostic>,
}

fn invalid(message: &str) -> AppError {
    AppError::InvalidInput(message.to_owned())
}

fn disconnected() -> AppError {
    invalid("O Chrome encerrou a conexão. Reabra o preview local.")
}

fn local_url(input: &str, debug_port: u16) -> AppResult<Url> {
    if input.len() > 8192 {
        return Err(AppError::PreviewUrlTooLong);
    }
    let error = || {
        invalid("Use localhost, 127.0.0.1 ou [::1] com a porta do projeto, sem credenciais. As portas do app e do DevTools são reservadas.")
    };
    let url = Url::parse(input.trim()).map_err(|_| error())?;
    if !matches!(url.scheme(), "http" | "https")
        || !matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
        || matches!(url.port(), None | Some(0 | 1420))
        || url.port() == Some(debug_port)
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(error());
    }
    Ok(url)
}

fn viewport(width: u32, height: u32) -> AppResult<()> {
    if !(1..=3840).contains(&width) || !(1..=2160).contains(&height) {
        return Err(invalid("Use dimensões de até 3840 × 2160 px no preview."));
    }
    Ok(())
}

// The renderer emits a small HTML/SVG vocabulary. Keep out navigational
// elements (including meta refresh and link hints) before parsing any HTML.
// The origin, CSP and browser-level network guard are owned by the host.
fn validate_reference(html: &str) -> AppResult<()> {
    if html.len() > 16 * 1024 * 1024 || html.trim().is_empty() {
        return Err(invalid("Use uma referência do Canvas de até 16 MiB."));
    }
    for tag in html.split('<').skip(1) {
        if tag.starts_with("!--") {
            continue;
        }
        let tag = tag
            .trim_start_matches('/')
            .split([' ', '\t', '\n', '\r', '/', '>'])
            .next()
            .unwrap_or("");
        if !matches!(
            tag,
            "style"
                | "div"
                | "span"
                | "svg"
                | "defs"
                | "linearGradient"
                | "stop"
                | "path"
                | "line"
                | "img"
        ) {
            return Err(invalid(
                "A referência do Canvas contém um elemento não permitido.",
            ));
        }
    }
    Ok(())
}

pub async fn render_reference(html: &str, width: u32, height: u32) -> AppResult<String> {
    viewport(width, height)?;
    validate_reference(html)?;
    timeout(Duration::from_secs(15), async {
        let mut renderer = Browser::launch(None, width, height).await?;
        let tree = renderer.call("Page.getFrameTree", json!({})).await?;
        let document = format!(r#"<!doctype html><html lang="pt-BR"><head>
            <meta charset="utf-8">
            <meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'none'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'">
            </head><body>{html}</body></html>"#);
        renderer.call("Page.setDocumentContent", json!({
            "frameId":tree["frameTree"]["frame"]["id"], "html":document
        })).await?;
        renderer.wait_for_paint(true).await?;
        renderer.screenshot(true).await
    })
    .await
    .map_err(|_| invalid("O Chrome demorou a renderizar a seleção do Canvas."))?
}

pub(crate) fn chrome_executable() -> AppResult<PathBuf> {
    let candidates = [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/usr/bin/google-chrome-stable",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ];
    std::env::var_os("CHROME_PATH")
        .map(PathBuf::from)
        .into_iter()
        .chain(candidates.map(PathBuf::from))
        .find(|p| p.is_absolute() && p.is_file())
        .ok_or_else(|| {
            invalid("Instale o Google Chrome ou defina CHROME_PATH com o caminho do executável.")
        })
}

struct Chrome {
    child: Child,
    profile: PathBuf,
}

impl Drop for Chrome {
    fn drop(&mut self) {
        // Reap before removing the data directory, even on startup failure.
        let _ = self.child.kill();
        let _ = self.child.wait();
        // Renderer/GPU helpers can still be closing their cache files when
        // the browser exits. A single remove_dir_all can leave a profile behind.
        for delay in [0, 20, 60, 120] {
            if delay > 0 {
                std::thread::sleep(Duration::from_millis(delay));
            }
            match std::fs::remove_dir_all(&self.profile) {
                Ok(()) => break,
                // A helper can remove a cache entry mid-traversal. NotFound
                // only means we're done when the profile root is gone too.
                Err(_) if matches!(self.profile.try_exists(), Ok(false)) => break,
                Err(_) => continue,
            }
        }
    }
}

impl Chrome {
    async fn start() -> AppResult<(Self, u16, String)> {
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let profile = builder.prefix("figmify-preview-").tempdir()?;
        let child = Command::new(chrome_executable()?)
            .arg(format!("--user-data-dir={}", profile.path().display()))
            .args([
                "--headless=new",
                "--no-first-run",
                "--no-default-browser-check",
                "--disable-extensions",
                "--disable-sync",
                "--disable-background-networking",
                "--disable-component-update",
                "--password-store=basic",
                "--use-mock-keychain",
                "--remote-debugging-address=127.0.0.1",
                "--remote-debugging-port=0",
                "about:blank",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        let mut chrome = Self {
            child,
            profile: profile.keep(),
        };
        let file = chrome.profile.join("DevToolsActivePort");
        loop {
            if chrome.child.try_wait()?.is_some() {
                return Err(invalid(
                    "O Chrome não iniciou. Verifique a instalação e as permissões.",
                ));
            }
            if let Ok(contents) = tokio::fs::read_to_string(&file).await {
                let mut lines = contents.lines();
                if let (Some(port), Some(path)) = (
                    lines.next().and_then(|s| s.parse::<u16>().ok()),
                    lines.next(),
                ) {
                    if port != 0 && path.starts_with("/devtools/browser/") {
                        return Ok((chrome, port, format!("ws://127.0.0.1:{port}{path}")));
                    }
                }
            }
            sleep(Duration::from_millis(40)).await;
        }
    }
}

// The renderer can commit a document before the browser process has made
// it active for Page.getNavigationHistory. Either notification can arrive first.
enum PageLoad {
    Idle,
    Started,
    AwaitingActivation(String),
    Active(String),
}

// CDP notifications run independently of the action queue. In particular,
// redirects must be checked before Chrome follows them, even while idle.
fn on_event(
    event: &Value,
    port: u16,
    primary: Option<&Value>,
    commit: &watch::Sender<()>,
    loading: &watch::Sender<PageLoad>,
    reference: bool,
) -> Option<Value> {
    let p = &event["params"];
    match event["method"].as_str()? {
        "Fetch.requestPaused" => {
            let url = p["request"]["url"].as_str().unwrap_or_default();
            if !reference && local_url(url, port).is_ok() {
                Some(
                    json!({"method":"Fetch.continueRequest","params":{"requestId":p["requestId"]}}),
                )
            } else {
                Some(
                    json!({"method":"Fetch.failRequest","params":{"requestId":p["requestId"],"errorReason":"Aborted"}}),
                )
            }
        }
        // An MCP reload can leave the previous document visible for a long
        // time before frameNavigated. Only track the top-level target.
        "Page.frameStartedLoading" | "Page.frameStoppedLoading"
            if primary.is_some_and(|id| *id == p["frameId"]) =>
        {
            let _ = loading.send(if event["method"] == "Page.frameStartedLoading" {
                PageLoad::Started
            } else {
                // Also releases the history read if no target update was sent.
                PageLoad::Idle
            });
            None
        }
        "Target.targetInfoChanged"
            if p["targetInfo"]["type"] == "page"
                && primary.is_some_and(|id| *id == p["targetInfo"]["targetId"]) =>
        {
            // Target updates also announce title changes on the old page.
            // Match the committed URL (after redirects). CDP Frame.url omits the fragment.
            let url = p["targetInfo"]["url"].as_str()?.split('#').next()?;
            loading.send_if_modified(|state| match state {
                PageLoad::Idle => false,
                PageLoad::AwaitingActivation(expected) if expected != url => false,
                _ => {
                    *state = PageLoad::Active(url.to_owned());
                    true
                }
            });
            None
        }
        "Page.frameNavigated" if p["frame"]["parentId"].is_null() => {
            // Gate the next read before waking observers of the old document.
            let url = p["frame"]["url"].as_str().unwrap_or_default();
            loading.send_if_modified(|state| match state {
                PageLoad::Idle => false,
                PageLoad::Active(active) if active == url => false,
                _ => {
                    *state = PageLoad::AwaitingActivation(url.to_owned());
                    true
                }
            });
            let _ = commit.send(());
            None
        }
        "Page.navigatedWithinDocument" if primary.is_some_and(|id| *id == p["frameId"]) => {
            let _ = commit.send(());
            None
        }
        "Page.javascriptDialogOpening" => Some(json!({
            "method":"Page.handleJavaScriptDialog","params":{"accept":false},
            "sessionId":event["sessionId"]
        })),
        "Target.targetCreated"
            if p["targetInfo"]["type"] == "page"
                && primary.is_some_and(|id| *id != p["targetInfo"]["targetId"]) =>
        {
            Some(
                json!({"method":"Target.closeTarget","params":{"targetId":p["targetInfo"]["targetId"]}}),
            )
        }
        _ => None,
    }
}

// Page-controlled text (e.g. an iframe name) can contain half of an emoji.
// Chrome forwards that UTF-16 as an unpaired \uD83D escape, which serde_json
// rejects. Replace it so a site cannot make the worker close the browser.
fn parse_message(raw: &str) -> Option<Value> {
    if let Ok(msg) = serde_json::from_str(raw) {
        return Some(msg);
    }
    let unit = |s: &str| {
        let hex = s.strip_prefix("\\u")?.get(..4)?;
        u16::from_str_radix(hex, 16).ok()
    };
    let mut fixed = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('\\') {
        fixed.push_str(&rest[..at]);
        rest = &rest[at..];
        let len = match unit(rest) {
            Some(0xD800..=0xDBFF)
                if matches!(rest.get(6..).and_then(unit), Some(0xDC00..=0xDFFF)) =>
            {
                12
            }
            Some(0xD800..=0xDFFF) => {
                fixed.push_str("\\uFFFD");
                rest = &rest[6..];
                continue;
            }
            // Consume both characters so an escaped backslash can't start a new escape.
            _ => 2,
        };
        fixed.push_str(rest.get(..len)?);
        rest = &rest[len..];
    }
    fixed.push_str(rest);
    serde_json::from_str(&fixed).ok()
}

type Request = (Value, oneshot::Sender<Value>);

// Chrome can leave a screenshot unanswered when a navigation replaces the
// renderer. Drop only the read future. The worker matches late replies by ID.
async fn read_current_frame(
    mut committed: watch::Receiver<()>,
    read: impl std::future::Future<Output = AppResult<BrowserFrame>>,
) -> AppResult<Option<BrowserFrame>> {
    committed.borrow_and_update();
    tokio::select! {
        biased;
        change = committed.changed() => {
            change.map_err(|_| disconnected())?;
            Ok(None)
        }
        result = read => {
            // The navigation and the reply may become ready in the same poll.
            if committed.has_changed().map_err(|_| disconnected())? {
                Ok(None)
            } else {
                result.map(Some)
            }
        }
    }
}

pub struct Browser {
    port: u16,
    chrome: Arc<Mutex<Option<Chrome>>>,
    requests: mpsc::Sender<Request>,
    committed: watch::Receiver<()>,
    loading: watch::Receiver<PageLoad>,
    session: String,
    worker: JoinHandle<()>,
    diagnostics: Arc<Mutex<diagnostics::Diagnostics>>,
}

impl Drop for Browser {
    fn drop(&mut self) {
        self.worker.abort();
        // Do not depend on an async task being polled after application exit.
        self.chrome.lock().take();
    }
}

impl Browser {
    pub fn port(&self) -> u16 {
        self.port
    }

    pub async fn open(url: &str, width: u32, height: u32) -> AppResult<Self> {
        local_url(url, 0)?;
        viewport(width, height)?;
        timeout(
            Duration::from_secs(15),
            Self::launch(Some(url), width, height),
        )
        .await
        .map_err(|_| invalid("O Chrome demorou a abrir o preview. Confira o servidor local."))?
    }

    // None creates an offline renderer on about:blank. Never expose that
    // browser to the shared preview or Chrome DevTools MCP.
    async fn launch(url: Option<&str>, width: u32, height: u32) -> AppResult<Self> {
        let reference = url.is_none();
        let (chrome, port, endpoint) = Chrome::start().await?;
        // A lossless 4K frame can exceed the normal 16 MiB frame size.
        let config = WebSocketConfig::default()
            .max_frame_size(Some(48 << 20))
            .max_message_size(Some(48 << 20));
        let (mut socket, _) = connect_async_with_config(&endpoint, Some(config), true)
            .await
            .map_err(|_| disconnected())?;
        // Leave a slot for restoration if cancellation races a queued CDP request.
        let (requests, mut rx) = mpsc::channel::<Request>(2);
        let (commit, committed) = watch::channel(());
        let (loading_tx, loading) = watch::channel(PageLoad::Idle);
        // Service Fetch continuously. Links, redirects and MCP-driven navigation
        // must work even when the app has paused screenshot polling.
        let chrome = Arc::new(Mutex::new(Some(chrome)));
        let child = chrome.clone();
        let diagnostics = Arc::new(Mutex::new(diagnostics::Diagnostics::default()));
        let log = diagnostics.clone();
        let worker = tokio::spawn(async move {
            let mut id = 0u64;
            let mut pending = None;
            let mut primary_page = None;
            loop {
                id += 1;
                let mut outbound = tokio::select! {
                    request = rx.recv() => {
                        let Some((body, reply)) = request else { break };
                        if body["method"] == "Target.attachToTarget" {
                            primary_page = Some(body["params"]["targetId"].clone());
                        }
                        // All foreground commands require &mut self, so at most one
                        // request is pending. A timed-out receiver can be replaced.
                        pending = Some((id, reply));
                        body
                    }
                    incoming = socket.next() => {
                        let raw = match incoming {
                            Some(Ok(Message::Text(raw))) => raw,
                            Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                            _ => break,
                        };
                        let Some(msg) = parse_message(&raw) else { break };
                        if let Some(response_id) = msg["id"].as_u64() {
                            if pending.as_ref().is_some_and(|(n, _)| *n == response_id) {
                                if let Some((_, reply)) = pending.take() {
                                    let _ = reply.send(msg);
                                }
                            }
                            continue;
                        }
                        if !reference { log.lock().observe(&msg, port); }
                        let Some(next) = on_event(&msg, port, primary_page.as_ref(), &commit, &loading_tx, reference) else { continue };
                        next
                    }
                };
                outbound["id"] = json!(id);
                if socket
                    .send(Message::text(outbound.to_string()))
                    .await
                    .is_err()
                {
                    break;
                }
            }
            // Losing the guard connection must also close the browser.
            child.lock().take();
        });
        let mut browser = Self {
            chrome,
            port,
            requests,
            committed,
            loading,
            session: String::new(),
            worker,
            diagnostics,
        };
        // Chrome may publish DevToolsActivePort before creating its first tab.
        let target_id = loop {
            let targets = browser.call("Target.getTargets", json!({})).await?;
            if let Some(page) = targets["targetInfos"].as_array().and_then(|list| {
                list.iter()
                    .find(|t| t["type"] == "page" && t["url"] == "about:blank")
            }) {
                break page["targetId"].clone();
            }
            sleep(Duration::from_millis(40)).await;
        };
        browser
            .call("Browser.setDownloadBehavior", json!({"behavior":"deny"}))
            .await?;
        // Intercept at browser level, including redirects and new pages. Other
        // assets (e.g. fonts) may load normally, except from reserved ports.
        let patterns = if reference {
            json!([{"urlPattern":"*"}])
        } else {
            json!([
                {"resourceType":"Document"},
                {"urlPattern":"*://*:1420/*"},
                {"urlPattern":format!("*://*:{port}/*")}
            ])
        };
        browser
            .call("Fetch.enable", json!({"patterns":patterns}))
            .await?;
        let attached = browser
            .call(
                "Target.attachToTarget",
                json!({
                    "targetId":target_id,"flatten":true
                }),
            )
            .await?;
        browser
            .call("Target.setDiscoverTargets", json!({"discover":true}))
            .await?;
        browser.session = attached["sessionId"]
            .as_str()
            .ok_or_else(disconnected)?
            .to_owned();
        browser.call("Page.enable", json!({})).await?;
        browser.resize(width, height).await?;
        if let Some(url) = url {
            for domain in ["Runtime.enable", "Log.enable", "Console.enable"] {
                browser.call(domain, json!({})).await?;
            }
            browser.navigate(url).await?;
        }
        Ok(browser)
    }

    async fn call(&mut self, method: &str, params: Value) -> AppResult<Value> {
        let mut req = json!({"method":method,"params":params});
        if !self.session.is_empty() {
            req["sessionId"] = json!(self.session);
        }
        let (tx, rx) = oneshot::channel();
        self.requests
            .send((req, tx))
            .await
            .map_err(|_| disconnected())?;
        let mut response = rx.await.map_err(|_| disconnected())?;
        if response["error"].is_object() {
            if method == "Page.getNavigationHistory" {
                return Err(invalid(
                    "Não foi possível consultar o histórico do Chrome. Tente novamente.",
                ));
            }
            return Err(invalid(
                "O Chrome não concluiu a ação. Recarregue a página.",
            ));
        }
        Ok(response["result"].take())
    }

    async fn navigation_history(&mut self) -> AppResult<Value> {
        // A separate receiver keeps loaded_capture's change detector intact.
        self.loading
            .clone()
            .wait_for(|state| !matches!(state, PageLoad::AwaitingActivation(_)))
            .await
            .map_err(|_| disconnected())?;
        self.call("Page.getNavigationHistory", json!({})).await
    }

    async fn navigate(&mut self, url: &str) -> AppResult<()> {
        let url = local_url(url, self.port)?;
        self.committed.borrow_and_update();
        let result = self
            .call("Page.navigate", json!({"url":url.as_str()}))
            .await?;
        if result["errorText"].is_string() {
            return Err(invalid("Não foi possível abrir a página. Confira o servidor e os redirecionamentos locais."));
        }
        self.committed.changed().await.map_err(|_| disconnected())
    }

    async fn resize(&mut self, width: u32, height: u32) -> AppResult<()> {
        viewport(width, height)?;
        self.call(
            "Emulation.setDeviceMetricsOverride",
            json!({
                "width":width, "height":height, "deviceScaleFactor":1, "mobile":false
            }),
        )
        .await?;
        Ok(())
    }

    pub async fn action(&mut self, action: BrowserAction) -> AppResult<BrowserFrame> {
        timeout(Duration::from_secs(10), self.apply(action))
            .await
            .map_err(|_| invalid("O Chrome demorou a responder. Confira o servidor local."))?
    }

    // Keep this wait out of interactive polling. Read from an isolated world
    // so the site cannot replace the APIs used to decide readiness.
    async fn wait_for_paint(&mut self, reference: bool) -> AppResult<i64> {
        let tree = self.call("Page.getFrameTree", json!({})).await?;
        let frame = &tree["frameTree"]["frame"];
        let url = frame["url"].as_str().ok_or_else(disconnected)?;
        if reference {
            if url != "about:blank" {
                return Err(invalid("A referência do Canvas foi interrompida."));
            }
        } else {
            local_url(url, self.port)?;
        }
        let world = self
            .call(
                "Page.createIsolatedWorld",
                json!({
                    "frameId":frame["id"], "worldName":"figmify-visual-comparison"
                }),
            )
            .await?;
        const PAINT: &str = r#"(async () => {
            if (document.readyState !== 'complete') {
                await new Promise(resolve => addEventListener('load', resolve, {once:true}));
            }
            const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
            await frame();
            const images = Array.from(document.images).filter(img => img.complete ||
                img.loading !== 'lazy' || img.getBoundingClientRect().top < innerHeight);
            const reference = location.href === 'about:blank';
            if (reference) {
                // DomSvgRenderer paints embedded image assets as CSS backgrounds.
                for (const el of document.querySelectorAll('[style*="url("]')) {
                    const match = /^url\("(data:image\/[^"]+)"\)$/.exec(el.style.backgroundImage);
                    if (!match) continue;
                    const img = new Image();
                    img.src = match[1];
                    images.push(img);
                }
            }
            const decoded = await Promise.allSettled(images.map(img => img.decode()));
            if (reference && decoded.some(r => r.status === 'rejected')) return false;
            await document.fonts.ready;
            await frame();
            await frame();
            return true;
        })()"#;
        let ready = self
            .call(
                "Runtime.evaluate",
                json!({
                    "expression":PAINT, "contextId":world["executionContextId"],
                    "awaitPromise":true, "returnByValue":true
                }),
            )
            .await?;
        if ready["result"]["value"] != true {
            return Err(invalid(
                "Não foi possível aguardar o carregamento de imagens e fontes para a comparação.",
            ));
        }
        world["executionContextId"]
            .as_i64()
            .ok_or_else(disconnected)
    }

    // Saved PNGs and terminal-edit detection use the unmodified viewport.
    pub async fn preview_capture(&mut self) -> AppResult<BrowserFrame> {
        self.loaded_capture(false).await
    }

    pub async fn comparison_capture(&mut self) -> AppResult<BrowserFrame> {
        self.loaded_capture(true).await
    }

    async fn loaded_capture(&mut self, compare: bool) -> AppResult<BrowserFrame> {
        timeout(Duration::from_secs(8), async {
            loop {
                self.loading
                    .wait_for(|state| matches!(state, PageLoad::Idle))
                    .await
                    .map_err(|_| disconnected())?;
                let result = read_current_frame(self.committed.clone(), async {
                    let context = self.wait_for_paint(false).await?;
                    if compare {
                        self.stable_capture(context).await
                    } else {
                        self.capture(true).await
                    }
                })
                .await;
                // A load can start before Chrome commits the new document.
                if self.loading.has_changed().map_err(|_| disconnected())? {
                    continue;
                }
                if let Some(frame) = result? {
                    return Ok(frame);
                }
            }
        })
        .await
        .map_err(|_| {
            invalid("A página não terminou de carregar para comparar. Confira o servidor local.")
        })?
    }

    async fn apply(&mut self, action: BrowserAction) -> AppResult<BrowserFrame> {
        use BrowserAction::*;
        let lossless = matches!(action, Capture);
        self.committed.borrow_and_update();
        match action {
            FreezePicker { enabled } => self.freeze_picker(enabled).await?,
            Diagnostics { include, clear } => {
                let mut log = self.diagnostics.lock();
                log.include = include;
                if clear { log.clear(); }
            }
            Frame | Capture => {}
            Reload => {
                self.call("Page.reload", json!({})).await?;
                self.committed.changed().await.map_err(|_| disconnected())?;
            }
            Back | Forward => {
                let history = self.navigation_history().await?;
                let (back, forward) = neighbors(&history, self.port);
                if let Some(id) = if matches!(action, Back) {
                    back
                } else {
                    forward
                } {
                    self.call("Page.navigateToHistoryEntry", json!({"entryId":id}))
                        .await?;
                    self.committed.changed().await.map_err(|_| disconnected())?;
                }
            }
            Navigate { url } => self.navigate(&url).await?,
            Resize { width, height } => self.resize(width, height).await?,
            Mouse {
                event,
                x,
                y,
                delta_x,
                delta_y,
                buttons,
                click_count,
            } => {
                if !matches!(
                    event.as_str(),
                    "mouseMoved" | "mousePressed" | "mouseReleased" | "mouseWheel"
                ) {
                    return Err(invalid("Evento de mouse inválido."));
                }
                self.call("Input.dispatchMouseEvent", json!({
                    "type":event, "x":x, "y":y, "deltaX":delta_x, "deltaY":delta_y,
                    "buttons":buttons, "clickCount":click_count,
                    "button":if matches!(event.as_str(),"mousePressed"|"mouseReleased") || buttons & 1 != 0 { "left" } else { "none" }
                })).await?;
            }
            Key {
                event,
                key,
                code,
                modifiers,
                key_code,
                text,
            } => {
                if !matches!(event.as_str(), "keyDown" | "keyUp")
                    || key.len() + code.len() + text.len() > 1024
                {
                    return Err(invalid("Evento de teclado inválido."));
                }
                self.call(
                    "Input.dispatchKeyEvent",
                    json!({
                        "type":event,"key":key,"code":code,"modifiers":modifiers,
                        "windowsVirtualKeyCode":key_code,"text":text
                    }),
                )
                .await?;
            }
            Insert { text } => {
                if text.len() > 64 * 1024 {
                    return Err(invalid("Cole até 64 KiB por vez."));
                }
                self.call("Input.insertText", json!({"text":text})).await?;
            }
        }
        // Never replay the action. A new document needs a fresh read and
        // doesn't consume the retry budget for failed reads.
        let mut retries = 0;
        loop {
            match read_current_frame(self.committed.clone(), self.capture(lossless)).await {
                Ok(Some(frame)) => return Ok(frame),
                Ok(None) => continue,
                Err(error) if retries == 3 => return Err(error),
                Err(_) => {
                    retries += 1;
                    sleep(Duration::from_millis(35)).await;
                }
            }
        }
    }

    async fn capture(&mut self, lossless: bool) -> AppResult<BrowserFrame> {
        let history = self.navigation_history().await?;
        let index = history["currentIndex"].as_u64().ok_or_else(disconnected)? as usize;
        let url = local_url(
            history["entries"][index]["url"]
                .as_str()
                .unwrap_or_default(),
            self.port,
        )?;
        let (back, forward) = neighbors(&history, self.port);
        let metrics = self.call("Page.getLayoutMetrics", json!({})).await?;
        let size = &metrics["cssVisualViewport"];
        let width = size["clientWidth"].as_f64().unwrap_or_default().round() as u32;
        let height = size["clientHeight"].as_f64().unwrap_or_default().round() as u32;
        viewport(width, height)?;
        let image = self.screenshot(lossless).await?;
        Ok(BrowserFrame {
            url: url.into(),
            image,
            width,
            height,
            can_back: back.is_some(),
            can_forward: forward.is_some(),
            diagnostics: self.diagnostics.lock().since(0),
        })
    }

    async fn screenshot(&mut self, lossless: bool) -> AppResult<String> {
        // Use lossless pixels for overlays/diffs, compressed frames for interaction.
        let (format, options) = if lossless {
            ("png", json!({"format":"png","captureBeyondViewport":false}))
        } else {
            (
                "jpeg",
                json!({"format":"jpeg","quality":90,"captureBeyondViewport":false}),
            )
        };
        let capture = self.call("Page.captureScreenshot", options).await?;
        let data = capture["data"].as_str().ok_or_else(disconnected)?;
        Ok(format!("data:image/{format};base64,{data}"))
    }
}

fn neighbors(history: &Value, port: u16) -> (Option<u64>, Option<u64>) {
    let Some(index) = history["currentIndex"].as_u64() else {
        return (None, None);
    };
    let entry = |i: u64| {
        let item = &history["entries"][i as usize];
        local_url(item["url"].as_str()?, port).ok()?;
        item["id"].as_u64()
    };
    (
        index.checked_sub(1).and_then(entry),
        index.checked_add(1).and_then(entry),
    )
}

pub(crate) mod capture;
pub(crate) mod code_browser;
mod comparison;
pub(crate) mod inspect;
mod diagnostics;
pub(crate) mod viewports;
pub(crate) mod visual_diff;
pub(crate) mod visual_review;

#[cfg(test)]
mod tests;
