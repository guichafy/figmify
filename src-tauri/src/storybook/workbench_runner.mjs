import crypto from "node:crypto";
import fs from "node:fs";
import net from "node:net";
import { createRequire } from "node:module";
import path from "node:path";
import { pathToFileURL } from "node:url";

const manifestPath = process.argv[2];
if (!manifestPath) {
  console.error("Missing manifest path");
  process.exit(2);
}

function readManifest() {
  return JSON.parse(fs.readFileSync(manifestPath, "utf8"));
}

const initialManifest = readManifest();
const projectRoot = fs.realpathSync(initialManifest.projectRoot);
const repoRoot = fs.realpathSync(initialManifest.repoRoot);
const { token } = initialManifest;

function tokenMatches(candidate) {
  if (typeof candidate !== "string" || candidate.length !== token.length) {
    return false;
  }
  return crypto.timingSafeEqual(Buffer.from(candidate), Buffer.from(token));
}

function pickEphemeralPort() {
  return new Promise((resolve, reject) => {
    const probe = net.createServer();
    probe.unref();
    probe.on("error", reject);
    probe.listen(0, "127.0.0.1", () => {
      const addr = probe.address();
      const port = typeof addr === "object" && addr ? addr.port : 0;
      probe.close((err) => {
        if (err) reject(err);
        else resolve(port);
      });
    });
  });
}

async function loadVite(rootDir) {
  const req = createRequire(path.join(rootDir, "package.json"));
  try {
    const pkgPath = req.resolve("vite/package.json");
    const pkg = JSON.parse(fs.readFileSync(pkgPath, "utf8"));
    const dot = pkg.exports?.["."];
    const entry =
      (typeof dot === "object" ? dot.import || dot.default : dot) ||
      pkg.main ||
      "./dist/node/index.js";
    return await import(pathToFileURL(path.resolve(path.dirname(pkgPath), entry)).href);
  } catch {
    const resolved = req.resolve("vite");
    return await import(pathToFileURL(resolved).href);
  }
}

const INSPECTOR_URL = "/@figmify-workbench/inspector.js";
const INSPECTOR_ID = "\0figmify-workbench:inspector.js";

function buildInspectorSource(basePrefix) {
  const configJson = JSON.stringify({ basePrefix });
  return `// Figmify Live React Component Inspector (React DevTools-style Fiber overlay).
// Runs inside the real application without mutating repository files or leaking styles.

const CONFIG = ${configJson};
const TOKEN_STORAGE_KEY = "__figmify_workbench_token";

function readAndCleanToken() {
  const url = new URL(window.location.href);
  const fromQuery = url.searchParams.get("__figmify_token");
  if (fromQuery) {
    try {
      sessionStorage.setItem(TOKEN_STORAGE_KEY, fromQuery);
    } catch {
      // Ignore storage restrictions.
    }
    url.searchParams.delete("__figmify_token");
    try {
      window.history.replaceState(window.history.state, "", url.toString());
    } catch {
      // Ignore history restrictions.
    }
    return fromQuery;
  }
  try {
    return sessionStorage.getItem(TOKEN_STORAGE_KEY) || "";
  } catch {
    return "";
  }
}

const TOKEN = readAndCleanToken();

function isAllowedOrigin(origin) {
  return (
    origin === "tauri://localhost" ||
    origin === "http://tauri.localhost" ||
    origin === "https://tauri.localhost" ||
    /^https?:\\/\\/(localhost|127\\.0\\.0\\.1)(:\\d+)?$/i.test(origin)
  );
}

function notifyParent(payload) {
  try {
    if (window.parent && window.parent !== window) {
      window.parent.postMessage(payload, "*");
    }
  } catch {
    // Ignore cross-frame messaging errors.
  }
}

function getComponentMeta(fiber) {
  if (!fiber) return null;
  const t = fiber.type;
  if (!t || typeof t === "string") return null;
  let fn = null;
  if (typeof t === "function") {
    fn = t;
  } else if (typeof t === "object") {
    if (typeof t.render === "function") fn = t.render;
    else if (typeof t.type === "function") fn = t.type;
    else if (typeof t.type === "object" && typeof t.type?.render === "function") {
      fn = t.type.render;
    }
  }
  const name =
    t.displayName ||
    fn?.displayName ||
    fn?.name ||
    fiber.elementType?.displayName ||
    fiber.elementType?.name ||
    "";
  const sourceHint =
    fiber._debugSource?.fileName ||
    (typeof fiber._debugStack?.stack === "string" ? fiber._debugStack.stack : "");
  const isWrapper = fiber.tag === 11 || fiber.tag === 14 || fiber.tag === 15;
  if (name && /^[A-Z]/.test(name)) {
    return { name, sourceHint, isWrapper };
  }
  if (sourceHint && (fn || isWrapper)) {
    return { name: "", sourceHint, isWrapper };
  }
  return null;
}

function findRootFibers() {
  const roots = new Set();
  const inspectEl = (el) => {
    if (!el || typeof el !== "object") return;
    let keys;
    try {
      keys = Object.keys(el);
    } catch {
      return;
    }
    for (const key of keys) {
      if (key.startsWith("__reactContainer$")) {
        const fiber = el[key];
        const current = fiber?.stateNode?.current || fiber;
        if (current) roots.add(current);
      } else if (key.startsWith("__reactFiber$")) {
        let cur = el[key];
        while (cur && cur.return) cur = cur.return;
        const current = cur?.stateNode?.current || cur;
        if (current) roots.add(current);
      }
    }
    if (el._reactRootContainer?._internalRoot?.current) {
      roots.add(el._reactRootContainer._internalRoot.current);
    }
  };

  const primary = [
    document.getElementById("root"),
    document.getElementById("app"),
    document.getElementById("__next"),
    ...Array.from(document.body?.children || []),
  ].filter(Boolean);

  for (const el of primary) inspectEl(el);
  if (roots.size === 0 && document.body) {
    const all = document.body.querySelectorAll("*");
    const limit = Math.min(all.length, 300);
    for (let i = 0; i < limit; i++) {
      inspectEl(all[i]);
      if (roots.size > 0) break;
    }
  }
  return Array.from(roots);
}

function collectHostMetrics(componentFiber) {
  const rects = [];
  let primaryEl = null;
  let hostCount = 0;
  const stack = [componentFiber.child];

  while (stack.length > 0) {
    const f = stack.pop();
    if (!f) continue;
    if (f.sibling) stack.push(f.sibling);
    if (f.tag === 5 && f.stateNode instanceof Element) {
      hostCount++;
      const el = f.stateNode;
      const style = window.getComputedStyle(el);
      if (style.display !== "none" && style.visibility !== "hidden") {
        const r = el.getBoundingClientRect();
        if (r.width > 0 && r.height > 0) {
          rects.push(r);
          if (!primaryEl) primaryEl = el;
        }
      }
    } else if (f.tag === 6 && f.stateNode instanceof Text && f.stateNode.textContent?.trim()) {
      const range = document.createRange();
      range.selectNodeContents(f.stateNode);
      const r = range.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        rects.push(r);
        if (!primaryEl && f.stateNode.parentElement) {
          primaryEl = f.stateNode.parentElement;
        }
      }
    }
    if (f.child) stack.push(f.child);
  }

  if (rects.length === 0) {
    return { rect: null, primaryEl: null, hostCount };
  }

  let left = Infinity;
  let top = Infinity;
  let right = -Infinity;
  let bottom = -Infinity;
  for (const r of rects) {
    if (r.left < left) left = r.left;
    if (r.top < top) top = r.top;
    if (r.right > right) right = r.right;
    if (r.bottom > bottom) bottom = r.bottom;
  }
  return {
    rect: {
      left: Math.round(left),
      top: Math.round(top),
      width: Math.max(1, Math.round(right - left)),
      height: Math.max(1, Math.round(bottom - top)),
    },
    primaryEl,
    hostCount,
  };
}

function formatPropValue(value, depth = 0) {
  if (value === null) return "null";
  if (value === undefined) return "undefined";
  const kind = typeof value;
  if (kind === "string") {
    const trimmed = value.length > 80 ? value.slice(0, 77) + "…" : value;
    return JSON.stringify(trimmed);
  }
  if (kind === "number" || kind === "boolean") return String(value);
  if (kind === "function") return value.name ? \`fn \${value.name}()\` : "() => {}";
  if (kind === "symbol") return value.toString();
  if (Array.isArray(value)) {
    if (depth >= 1) return \`Array(\${value.length})\`;
    const preview = value.slice(0, 3).map((v) => formatPropValue(v, depth + 1)).join(", ");
    return value.length > 3 ? \`[\${preview}, … (\${value.length})]\` : \`[\${preview}]\`;
  }
  if (typeof value === "object") {
    if (value.$$typeof) {
      const elName =
        typeof value.type === "string"
          ? value.type
          : value.type?.displayName || value.type?.name || "Element";
      return \`<\${elName} />\`;
    }
    if (depth >= 1) return "{…}";
    const keys = Object.keys(value);
    if (keys.length === 0) return "{}";
    const preview = keys
      .slice(0, 4)
      .map((k) => \`\${k}: \${formatPropValue(value[k], depth + 1)}\`)
      .join(", ");
    return keys.length > 4 ? \`{ \${preview}, … }\` : \`{ \${preview} }\`;
  }
  return String(value);
}

function serializeRuntimeProps(fiber) {
  const raw = fiber?.memoizedProps;
  if (!raw || typeof raw !== "object") return [];
  const entries = [];
  for (const key of Object.keys(raw).slice(0, 24)) {
    if (key.startsWith("__")) continue;
    entries.push({
      name: key,
      value: formatPropValue(raw[key], 0),
    });
  }
  return entries;
}

function createOverlayRoot() {
  const existing = document.getElementById("__figmify-inspector-host");
  if (existing && existing.shadowRoot) {
    return existing.shadowRoot;
  }
  const host = document.createElement("div");
  host.id = "__figmify-inspector-host";
  host.style.cssText =
    "position:fixed;inset:0;pointer-events:none;z-index:2147483647;margin:0;padding:0;border:0;";
  const shadow = host.attachShadow({ mode: "open" });
  shadow.innerHTML = \`
    <style>
      :host { all: initial; }
      .layer {
        position: fixed;
        inset: 0;
        pointer-events: none;
        overflow: hidden;
        font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
      }
      .secondary-box {
        position: fixed;
        box-sizing: border-box;
        border: 1.5px dashed rgba(99, 102, 241, 0.55);
        background: rgba(99, 102, 241, 0.04);
        border-radius: 4px;
      }
      .active-box {
        position: fixed;
        box-sizing: border-box;
        border: 2px solid #4f46e5;
        background: rgba(99, 102, 241, 0.08);
        border-radius: 4px;
        transition: top 70ms ease-out, left 70ms ease-out, width 70ms ease-out, height 70ms ease-out;
      }
      .active-box.spotlight {
        box-shadow: 0 0 0 99999px rgba(15, 23, 42, 0.26);
        background: transparent;
      }
      .hover-box {
        position: fixed;
        box-sizing: border-box;
        border: 2px solid #059669;
        background: rgba(16, 185, 129, 0.12);
        border-radius: 4px;
      }
      .tag {
        position: fixed;
        display: inline-flex;
        align-items: center;
        gap: 6px;
        padding: 3px 8px;
        border-radius: 5px;
        background: #4f46e5;
        color: #ffffff;
        font-size: 11px;
        font-weight: 600;
        line-height: 1.25;
        white-space: nowrap;
        box-shadow: 0 4px 12px rgba(15, 23, 42, 0.28);
      }
      .tag.hover {
        background: #059669;
      }
      .tag .dim {
        opacity: 0.82;
        font-weight: 500;
      }
    </style>
    <div class="layer" id="layer"></div>
  \`;
  (document.documentElement || document.body).appendChild(host);
  return shadow;
}

const state = {
  components: [],
  byId: new Map(),
  byName: new Map(),
  selectedComponentId: "",
  selectedInstanceIndex: 0,
  highlight: true,
  spotlight: true,
  pickMode: false,
  hoverMatch: null,
  instancesByCompId: new Map(),
  mountedCounts: {},
};

let overlayShadow = null;
let rafId = 0;
let rescanTimer = 0;
let lastScrolledKey = "";

function indexManifest(components) {
  state.components = components || [];
  state.byId = new Map();
  state.byName = new Map();
  for (const comp of state.components) {
    state.byId.set(comp.id, comp);
    const list = state.byName.get(comp.name) || [];
    list.push(comp);
    state.byName.set(comp.name, list);
  }
}

function matchManifestComponent(meta) {
  if (meta.name) {
    const candidates = state.byName.get(meta.name);
    if (candidates && candidates.length > 0) {
      if (candidates.length === 1) return candidates[0];
      if (meta.sourceHint) {
        const normalizedHint = meta.sourceHint.replace(/\\\\/g, "/");
        const byFile = candidates.find(
          (c) =>
            normalizedHint.includes(c.filePath) ||
            normalizedHint.includes(c.modulePath),
        );
        if (byFile) return byFile;
      }
      return candidates[0];
    }
  }
  if (meta.sourceHint) {
    const normalizedHint = meta.sourceHint.replace(/\\\\/g, "/");
    const byFile = state.components.filter(
      (c) =>
        normalizedHint.includes(c.filePath) ||
        normalizedHint.includes(c.modulePath),
    );
    if (byFile.length === 1) return byFile[0];
  }
  return null;
}

function scanMountedComponents() {
  const roots = findRootFibers();
  const instancesByCompId = new Map();
  const counts = {};
  for (const comp of state.components) {
    instancesByCompId.set(comp.id, []);
    counts[comp.id] = 0;
  }

  for (const root of roots) {
    // Deduplicate Memo/ForwardRef wrapper fibers from their immediate inner function fiber.
    const stack = [{ fiber: root, wrapperMatchId: null }];
    while (stack.length > 0) {
      const { fiber, wrapperMatchId } = stack.pop();
      if (!fiber) continue;
      if (fiber.sibling) {
        stack.push({ fiber: fiber.sibling, wrapperMatchId });
      }
      const meta = getComponentMeta(fiber);
      let nextWrapperMatchId = null;
      if (meta) {
        const matched = matchManifestComponent(meta);
        if (matched && matched.id !== wrapperMatchId) {
          const list = instancesByCompId.get(matched.id);
          if (list) {
            list.push({
              componentId: matched.id,
              name: matched.name,
              fiber,
            });
            counts[matched.id] = list.length;
          }
          if (meta.isWrapper) {
            nextWrapperMatchId = matched.id;
          }
        }
      }
      if (fiber.child) {
        stack.push({ fiber: fiber.child, wrapperMatchId: nextWrapperMatchId });
      }
    }
  }

  state.instancesByCompId = instancesByCompId;
  state.mountedCounts = counts;
}

function placeTag(rect, text, extra, isHover) {
  const tag = document.createElement("div");
  tag.className = isHover ? "tag hover" : "tag";
  const label = document.createElement("span");
  label.textContent = text;
  tag.appendChild(label);
  if (extra) {
    const dim = document.createElement("span");
    dim.className = "dim";
    dim.textContent = extra;
    tag.appendChild(dim);
  }
  const top = rect.top >= 28 ? rect.top - 24 : Math.max(6, rect.top + 6);
  const left = Math.max(6, Math.min(window.innerWidth - 220, rect.left));
  tag.style.top = top + "px";
  tag.style.left = left + "px";
  return tag;
}

function renderOverlayAndNotify(shouldScroll) {
  if (!overlayShadow) overlayShadow = createOverlayRoot();
  const layer = overlayShadow.getElementById("layer");
  if (!layer) return;
  layer.innerHTML = "";

  const compId = state.selectedComponentId;
  const instances = compId ? state.instancesByCompId.get(compId) || [] : [];
  const count = instances.length;
  const safeIndex = count > 0 ? Math.max(0, Math.min(state.selectedInstanceIndex, count - 1)) : 0;
  const active = count > 0 ? instances[safeIndex] : null;

  let activeMetrics = active ? collectHostMetrics(active.fiber) : null;

  const scrollKey = compId + ":" + safeIndex;
  if (
    shouldScroll &&
    activeMetrics?.primaryEl &&
    activeMetrics.rect &&
    scrollKey !== lastScrolledKey
  ) {
    lastScrolledKey = scrollKey;
    const isFullPage =
      active.name === "App" || activeMetrics.rect.height >= window.innerHeight * 0.85;
    if (active.name === "App") {
      window.scrollTo({ top: 0, left: 0, behavior: "instant" });
    } else {
      activeMetrics.primaryEl.scrollIntoView({
        block: isFullPage ? "start" : "center",
        inline: "nearest",
        behavior: "instant",
      });
    }
    activeMetrics = collectHostMetrics(active.fiber);
  }

  if (state.highlight && count > 0) {
    for (let i = 0; i < instances.length; i++) {
      if (i === safeIndex) continue;
      const metrics = collectHostMetrics(instances[i].fiber);
      if (!metrics.rect) continue;
      const box = document.createElement("div");
      box.className = "secondary-box";
      box.style.left = metrics.rect.left + "px";
      box.style.top = metrics.rect.top + "px";
      box.style.width = metrics.rect.width + "px";
      box.style.height = metrics.rect.height + "px";
      layer.appendChild(box);
    }

    if (activeMetrics?.rect) {
      const r = activeMetrics.rect;
      const box = document.createElement("div");
      box.className = state.spotlight ? "active-box spotlight" : "active-box";
      box.style.left = r.left + "px";
      box.style.top = r.top + "px";
      box.style.width = r.width + "px";
      box.style.height = r.height + "px";
      layer.appendChild(box);

      const dims = \`\${r.width}×\${r.height}\${count > 1 ? \` · #\${safeIndex + 1}/\${count}\` : ""}\`;
      layer.appendChild(placeTag(r, \`<\${active.name} />\`, dims, false));
    }
  }

  if (state.pickMode && state.hoverMatch?.rect) {
    const r = state.hoverMatch.rect;
    const box = document.createElement("div");
    box.className = "hover-box";
    box.style.left = r.left + "px";
    box.style.top = r.top + "px";
    box.style.width = r.width + "px";
    box.style.height = r.height + "px";
    layer.appendChild(box);
    layer.appendChild(
      placeTag(r, \`<\${state.hoverMatch.name} />\`, "clique para selecionar", true),
    );
  }

  notifyParent({
    type: "figmify:inspector-state",
    componentId: compId,
    instanceIndex: safeIndex,
    instanceCount: count,
    rect: activeMetrics?.rect || null,
    viewportWidth: window.innerWidth,
    viewportHeight: window.innerHeight,
    runtimeProps: active ? serializeRuntimeProps(active.fiber) : [],
    mountedCounts: state.mountedCounts,
    currentPath: window.location.pathname + window.location.search + window.location.hash,
  });
}

function scheduleOverlayOnly() {
  if (rafId) return;
  rafId = window.requestAnimationFrame(() => {
    rafId = 0;
    renderOverlayAndNotify(false);
  });
}

function scheduleRescan(shouldScroll = false) {
  if (rescanTimer) window.clearTimeout(rescanTimer);
  rescanTimer = window.setTimeout(() => {
    rescanTimer = 0;
    scanMountedComponents();
    renderOverlayAndNotify(shouldScroll);
  }, 80);
}

function findComponentFromDomElement(startEl) {
  let el = startEl;
  while (el && el !== document.documentElement) {
    const fiberKey = Object.keys(el).find((k) => k.startsWith("__reactFiber$"));
    if (fiberKey) {
      let fiber = el[fiberKey];
      while (fiber) {
        const meta = getComponentMeta(fiber);
        if (meta) {
          const matched = matchManifestComponent(meta);
          if (matched) {
            const list = state.instancesByCompId.get(matched.id) || [];
            let idx = list.findIndex((item) => item.fiber === fiber);
            if (idx < 0) {
              scanMountedComponents();
              const fresh = state.instancesByCompId.get(matched.id) || [];
              idx = fresh.findIndex((item) => item.fiber === fiber);
            }
            const metrics = collectHostMetrics(fiber);
            return {
              componentId: matched.id,
              name: matched.name,
              instanceIndex: Math.max(0, idx),
              rect: metrics.rect,
            };
          }
        }
        fiber = fiber.return;
      }
      break;
    }
    el = el.parentElement;
  }
  return null;
}

function onPickMove(event) {
  if (!state.pickMode) return;
  const target = document.elementFromPoint(event.clientX, event.clientY);
  state.hoverMatch = target ? findComponentFromDomElement(target) : null;
  scheduleOverlayOnly();
}

function onPickClick(event) {
  if (!state.pickMode) return;
  event.preventDefault();
  event.stopPropagation();
  const target = document.elementFromPoint(event.clientX, event.clientY);
  const picked = target ? findComponentFromDomElement(target) : state.hoverMatch;
  state.pickMode = false;
  state.hoverMatch = null;
  document.documentElement.style.cursor = "";
  if (picked) {
    state.selectedComponentId = picked.componentId;
    state.selectedInstanceIndex = picked.instanceIndex;
    lastScrolledKey = picked.componentId + ":" + picked.instanceIndex;
    notifyParent({
      type: "figmify:inspector-pick",
      componentId: picked.componentId,
      instanceIndex: picked.instanceIndex,
    });
  }
  renderOverlayAndNotify(false);
}

async function fetchManifest() {
  if (!TOKEN) return;
  try {
    const res = await fetch(
      CONFIG.basePrefix +
        "/__figmify_workbench/manifest.json?token=" +
        encodeURIComponent(TOKEN),
      { cache: "no-store" },
    );
    if (!res.ok) return;
    const data = await res.json();
    indexManifest(data.components || []);
    scanMountedComponents();
    renderOverlayAndNotify(true);
  } catch {
    // Ignore transient reload errors.
  }
}

window.addEventListener("message", (event) => {
  if (!TOKEN || !isAllowedOrigin(event.origin)) return;
  const data = event.data;
  if (!data || data.token !== TOKEN) return;

  if (data.type === "figmify:inspector-update") {
    const changedSelection =
      (typeof data.componentId === "string" && data.componentId !== state.selectedComponentId) ||
      (typeof data.instanceIndex === "number" && data.instanceIndex !== state.selectedInstanceIndex);
    if (typeof data.componentId === "string") state.selectedComponentId = data.componentId;
    if (typeof data.instanceIndex === "number") state.selectedInstanceIndex = data.instanceIndex;
    if (typeof data.highlight === "boolean") state.highlight = data.highlight;
    if (typeof data.spotlight === "boolean") state.spotlight = data.spotlight;
    if (typeof data.pickMode === "boolean") {
      state.pickMode = data.pickMode;
      if (!data.pickMode) state.hoverMatch = null;
      document.documentElement.style.cursor = data.pickMode ? "crosshair" : "";
    }
    if (changedSelection) lastScrolledKey = "";
    scanMountedComponents();
    renderOverlayAndNotify(changedSelection);
  } else if (data.type === "figmify:inspector-rescan") {
    lastScrolledKey = "";
    void fetchManifest();
  }
});

window.addEventListener("scroll", scheduleOverlayOnly, true);
window.addEventListener("resize", scheduleOverlayOnly);
document.addEventListener("mousemove", onPickMove, true);
document.addEventListener("click", onPickClick, true);

const observer = new MutationObserver((mutations) => {
  const relevant = mutations.some((m) => m.target?.id !== "__figmify-inspector-host");
  if (relevant) scheduleRescan(false);
});

function boot() {
  if (document.body) {
    observer.observe(document.body, { childList: true, subtree: true, attributes: true });
  }
  void fetchManifest();
  // Re-scan briefly after initial mount in case React renders asynchronously.
  setTimeout(() => scheduleRescan(true), 180);
  setTimeout(() => scheduleRescan(false), 600);
  setTimeout(() => scheduleRescan(false), 1400);
  notifyParent({ type: "figmify:inspector-ready" });
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", boot, { once: true });
} else {
  boot();
}
`;
}

function figmifyInspectorPlugin() {
  let basePrefix = "";
  return {
    name: "figmify-workbench-inspector",
    enforce: "pre",
    configResolved(config) {
      const raw = config.base || "/";
      basePrefix = raw === "/" ? "" : raw.replace(/\/+$/, "");
    },
    resolveId(id) {
      const clean = id.split("?")[0];
      if (clean === INSPECTOR_URL || clean === INSPECTOR_ID || clean.endsWith(INSPECTOR_URL)) {
        return INSPECTOR_ID;
      }
      return null;
    },
    load(id) {
      if (id === INSPECTOR_ID) {
        return buildInspectorSource(basePrefix);
      }
      return null;
    },
    transformIndexHtml() {
      return [
        {
          tag: "script",
          attrs: { type: "module", src: `${basePrefix}${INSPECTOR_URL}` },
          injectTo: "body",
        },
      ];
    },
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        try {
          const url = new URL(req.url || "/", "http://127.0.0.1");
          const manifestRoute = `${basePrefix}/__figmify_workbench/manifest.json`;
          if (url.pathname === manifestRoute) {
            if (!tokenMatches(url.searchParams.get("token"))) {
              res.statusCode = 403;
              res.end("Forbidden");
              return;
            }
            const current = readManifest();
            res.statusCode = 200;
            res.setHeader("Content-Type", "application/json; charset=utf-8");
            res.setHeader("Cache-Control", "no-store");
            res.end(
              JSON.stringify({
                base: basePrefix || "/",
                components: current.components || [],
              }),
            );
            return;
          }
        } catch (err) {
          next(err);
          return;
        }
        // Allow framing the local preview server inside Figmify's WebView.
        const origWriteHead = res.writeHead.bind(res);
        res.writeHead = (...args) => {
          res.removeHeader("X-Frame-Options");
          return origWriteHead(...args);
        };
        next();
      });
    },
  };
}

const vite = await loadVite(projectRoot);
let previewPort = await pickEphemeralPort();
if (previewPort === 1420 || previewPort === 0) {
  previewPort = await pickEphemeralPort();
}
const serverConfig = {
  host: "127.0.0.1",
  port: previewPort,
  strictPort: false,
  open: false,
};
if (repoRoot !== projectRoot) {
  serverConfig.fs = { allow: [projectRoot, repoRoot] };
}
const server = await vite.createServer({
  root: projectRoot,
  clearScreen: false,
  server: serverConfig,
  plugins: [figmifyInspectorPlugin()],
});

await server.listen();
const address = server.httpServer?.address();
const port = typeof address === "object" && address ? address.port : 0;
const base = server.config.base || "/";
console.log(`FIGMIFY_WORKBENCH_READY ${JSON.stringify({ port, base })}`);

const shutdown = async () => {
  try {
    await server.close();
  } finally {
    process.exit(0);
  }
};
process.on("SIGTERM", shutdown);
process.on("SIGINT", shutdown);
