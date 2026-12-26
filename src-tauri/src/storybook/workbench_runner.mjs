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

const ISOLATED_HTML = "/__figmify_workbench/isolated.html";
const ISOLATED_URL = "/@figmify-workbench/isolated.js";
const ISOLATED_ID = "\0figmify-workbench:isolated.js";
const INSPECTOR_URL = "/@figmify-workbench/inspector.js";
const INSPECTOR_ID = "\0figmify-workbench:inspector.js";

// Serialized into the inspector module. Only return unambiguous opaque sRGB colors.
function readComponentColors(root, plan) {
  if (!root) return null;
  const ctx = readComponentColors.ctx ??= document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  if (!ctx) return null;
  // The inspector polls for theme changes. Cache literal conversions, never the variable
  // lookup itself, so large palettes do not cause hundreds of canvas readbacks per poll.
  const cache = readComponentColors.cache ??= new Map();
  function hex(value) {
    if (cache.has(value)) return cache.get(value);
    if (!value || !CSS.supports("color", value) ||
        /^(?:currentcolor|inherit|initial|unset|revert|var\()/i.test(value)) return null;
    ctx.clearRect(0, 0, 1, 1);
    ctx.fillStyle = value;
    ctx.fillRect(0, 0, 1, 1);
    const [r, g, b, a] = ctx.getImageData(0, 0, 1, 1).data;
    if (a !== 255) return null;
    const result = "#" + [r, g, b].map((v) => v.toString(16).padStart(2, "0")).join("").toUpperCase();
    if (cache.size >= 512) cache.clear();
    if (!/light-dark|currentcolor/i.test(value)) cache.set(value, result);
    return result;
  }
  function composited(style) {
    return style.opacity !== "1" || style.filter !== "none" || style.mixBlendMode !== "normal";
  }
  for (let parent = root; parent; parent = parent.parentElement) {
    if (composited(getComputedStyle(parent))) return null;
  }
  const style = getComputedStyle(root);
  const borders = style.borderImageSource !== "none" ? [] : ["Top", "Bottom", "Left", "Right"]
    .filter((side) => parseFloat(style["border" + side + "Width"]) > 0)
    .map((side) => style["border" + side + "Color"]);
  const textColors = new Set();
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let text;
  while ((text = walker.nextNode())) {
    if (!text.textContent.trim()) continue;
    const el = text.parentElement;
    if (!el || !el.getClientRects().length) continue;
    const textStyle = getComputedStyle(el);
    if (textStyle.visibility !== "visible") continue;
    let opaque = true;
    for (let parent = el; parent && parent !== root; parent = parent.parentElement) {
      if (composited(getComputedStyle(parent))) opaque = false;
    }
    textColors.add(opaque ? hex(textStyle.webkitTextFillColor || textStyle.color) : null);
    if (textColors.size > 1) break;
  }
  const colors = {
    background: style.backgroundImage === "none" ? hex(style.backgroundColor) : null,
    text: textColors.size === 1 ? [...textColors][0] : null,
    border: new Set(borders).size === 1 ? hex(borders[0]) : null,
  };
  if (!plan) return { colors };

  // Only report validated colors and indexes into the host's plan. Do not expose
  // arbitrary component props, CSS values or the page's stylesheet contents.
  const variables = {};
  for (const name of plan.tokens) {
    const value = hex(style.getPropertyValue(name).trim());
    if (value) variables[name] = value;
  }
  const props = root[Object.keys(root).find((key) => key.startsWith("__reactProps$"))];
  const resolve = (value) => {
    const ref = /^var\((--[\w-]+)\)$/.exec(value);
    return ref ? hex(style.getPropertyValue(ref[1]).trim()) : hex(value);
  };
  const matches = [];
  plan.edits.forEach(({ property, channel, tag, before }, index) => {
    const current = colors[channel];
    if (!current || !props || tag !== root.localName) return;
    if (channel === "text" && hex(style.color) !== current) return;
    if (property === "className") {
      if (!root.classList.contains(before) || !String(props.className || "").split(/\s+/).includes(before)) return;
      const utility = before.slice(before.indexOf("-") + 1);
      const value = utility.startsWith("[") ? resolve(utility.slice(1, -1).replace(/^color:/, ""))
        : hex(style.getPropertyValue("--color-" + utility).trim());
      if (value === current) matches.push(index);
    } else {
      const raw = props.style?.[property];
      const literal = property === "border" ? raw?.split?.(" ").at(-1) : raw;
      if (literal === before && resolve(before) === current) matches.push(index);
    }
  });
  return { colors, evidence: { revision: plan.revision, variables, matches } };
}

// Serialized alongside the color reader. Never change the app's DOM to measure a token.
function readComponentMetrics(root, plan) {
  const style = getComputedStyle(root);
  const rem = parseFloat(getComputedStyle(document.documentElement).fontSize);
  const em = parseFloat(style.fontSize);
  const parentSize = root.parentElement ? parseFloat(getComputedStyle(root.parentElement).fontSize) : rem;
  const textKeys = ["fontFamily", "fontSize", "fontWeight", "lineHeight", "letterSpacing"];
  const values = {};
  const tokens = {};
  const matches = [];
  function normalize(kind, raw) {
    const value = String(raw ?? "").trim();
    if (kind === "fontFamily") {
      const first = value.split(",")[0].trim().replace(/^(['"])(.*)\1$/, "$2");
      return /^[\p{L}0-9 _-]{1,100}$/u.test(first) && !/^(inherit|initial|unset|revert)$/i.test(first) ? first : null;
    }
    if (kind === "fontWeight") {
      if (value === "normal") return "400";
      if (value === "bold") return "700";
      return /^\d+(?:\.\d+)?$/.test(value) && +value >= 1 && +value <= 1000 ? String(+value) : null;
    }
    if (value === "normal" && ["rowGap", "columnGap", "letterSpacing"].includes(kind)) return "0px";
    const parsed = /^(-?(?:\d+\.?\d*|\.\d+))(px|em|rem|%)?$/.exec(value);
    if (!parsed) return null;
    let amount = Number(parsed[1]);
    if (amount < 0 && kind !== "letterSpacing") return null;
    const base = kind === "fontSize" ? parentSize : em;
    switch (parsed[2]) {
      case "px": break;
      case "rem": amount *= rem; break;
      case "em": amount *= base; break;
      case "%":
        if (kind !== "fontSize" && kind !== "lineHeight") return null;
        amount *= base / 100;
        break;
      default:
        if (kind === "lineHeight") amount *= em;
        else if (amount !== 0) return null;
    }
    return Number.isFinite(amount) ? Number(amount.toFixed(3)) + "px" : null;
  }

  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const labels = new Set();
  let text;
  while ((text = walker.nextNode())) {
    const el = text.parentElement;
    if (!text.textContent.trim() || !el || !el.getClientRects().length || labels.has(el)) continue;
    const computed = getComputedStyle(el);
    if (computed.visibility !== "visible") continue;
    let hidden = false;
    for (let node = el; node && node !== root; node = node.parentElement) {
      if (getComputedStyle(node).opacity === "0") hidden = true;
    }
    if (hidden) continue;
    labels.add(el);
    for (const key of textKeys) {
      const actual = normalize(key, computed[key]);
      values[key] = labels.size === 1 || actual === values[key] ? actual : null;
    }
  }
  for (const side of ["Top", "Right", "Bottom", "Left"]) {
    const key = "padding" + side;
    values[key] = normalize(key, style[key]);
  }
  for (const corner of ["TopLeft", "TopRight", "BottomRight", "BottomLeft"]) {
    const key = "border" + corner + "Radius";
    values[key] = normalize(key, style[key]);
  }
  // A computed gap alone does not imply that two items occupy that axis.
  if (/flex|grid/.test(style.display) && !style.justifyContent.startsWith("space-")) {
    const items = [];
    for (const child of root.childNodes) {
      if (child.nodeType === Node.TEXT_NODE && child.textContent.trim()) {
        const range = document.createRange();
        range.selectNodeContents(child);
        items.push(range.getBoundingClientRect());
      } else if (child.nodeType === Node.ELEMENT_NODE) {
        const css = getComputedStyle(child);
        if (css.visibility !== "visible" || css.opacity === "0" || /^(absolute|fixed)$/.test(css.position)) continue;
        if (child.getClientRects().length) items.push(child.getBoundingClientRect());
      }
      if (items.length === 2) break;
    }
    if (items.length === 2) {
      const [a, b] = items;
      if (a.right <= b.left || b.right <= a.left) values.columnGap = normalize("columnGap", style.columnGap);
      if (a.bottom <= b.top || b.bottom <= a.top) values.rowGap = normalize("rowGap", style.rowGap);
    }
  }
  if (!plan) return { values, tokens, matches };

  // Changes to font size also rescale em lengths and proportional line heights in the same batch.
  const fontRelative = [];
  for (const [name, kind] of Object.entries(plan.metricTokens || {})) {
    const raw = style.getPropertyValue(name).trim();
    const resolved = normalize(kind, raw);
    if (!resolved) continue;
    tokens[name] = resolved;
    if (kind !== "fontSize" && parseFloat(resolved) &&
        (/\dem$/.test(raw) || (kind === "lineHeight" && /[\d%]$/.test(raw)))) {
      fontRelative.push(name);
    }
  }
  const props = root[Object.keys(root).find((key) => key.startsWith("__reactProps$"))];
  function classValue(metric, before) {
    const part = before.slice(metric.prefix.length + 1);
    if (part.startsWith("[")) return part.slice(1, -1).replace(/^(length|number|family-name):/, "");
    if (metric.kind === "spacing" && /^\d+(\.\d+)?$/.test(part)) {
      const unit = normalize("spacing", style.getPropertyValue("--spacing"));
      return unit && parseFloat(unit) * Number(part) + "px";
    }
    const prefix = { spacing: "spacing", radius: "radius", fontWeight: "font-weight", fontSize: "text",
      fontFamily: "font", lineHeight: "leading", letterSpacing: "tracking" }[metric.kind];
    return style.getPropertyValue("--" + prefix + "-" + part);
  }
  plan.edits.forEach(({ metric, property, tag, before }, index) => {
    if (!metric || !props || tag !== root.localName) return;
    let literal;
    if (metric.prefix) {
      if (!root.classList.contains(before) || !String(props.className || "").split(/\s+/).includes(before)) return;
      literal = classValue(metric, before);
    } else {
      const raw = props.style?.[property];
      if (metric.numeric !== (typeof raw === "number")) return;
      const part = metric.kind === "fontFamily" ? raw : String(raw).trim().split(/\s+/)[metric.slot];
      if (String(part) !== before) return;
      literal = metric.numeric && !["fontWeight", "lineHeight"].includes(metric.kind) ? before + "px" : before;
    }
    const ref = /^var\((--[\w-]+)\)$/.exec(literal);
    const expected = normalize(metric.kind, ref ? style.getPropertyValue(ref[1]) : literal);
    if (expected && metric.affects.some((key) => values[key] === expected) && metric.affects.every((key) =>
      (values[key] === expected || (key.endsWith("Gap") && values[key] === undefined)) &&
      normalize(key, style[key]) === expected)) matches.push(index);
  });
  return { values, tokens, matches, fontRelative };
}

function readComponentStyles(root, plan) {
  const color = readComponentColors(root, plan);
  const metrics = readComponentMetrics(root, plan);
  return {
    colors: color?.colors,
    metrics: metrics.values,
    evidence: plan && {
      revision: plan.revision,
      variables: color?.evidence?.variables || {},
      metrics: metrics.tokens,
      fontRelative: metrics.fontRelative,
      matches: [...(color?.evidence?.matches || []), ...metrics.matches],
    },
  };
}

// These functions run in the disposable Vite document. Copy styles, never the
// application DOM, React roots, event handlers or entry point.
async function copyProjectTheme() {
  const source = window.parent.document;
  const pending = [];
  for (const sheet of [...source.styleSheets, ...(source.adoptedStyleSheets || [])]) {
    if (sheet.disabled) continue;
    const node = document.createElement(sheet.href ? "link" : "style");
    node.media = sheet.media.mediaText;
    if (sheet.href) {
      node.rel = "stylesheet";
      node.href = sheet.href;
      pending.push(new Promise((resolve, reject) => {
        node.onload = resolve;
        node.onerror = reject;
      }));
    } else {
      // CSS-in-JS libraries may use insertRule without any text nodes.
      node.textContent = Array.from(sheet.cssRules, (rule) => rule.cssText).join("\n");
    }
    document.head.append(node);
  }
  function theme(from, to) {
    for (const attr of from.attributes) {
      if (/^(class|id|dir|lang|data-.*(theme|mode|scheme).*|data-(dark|light))$/.test(attr.name)) {
        to.setAttribute(attr.name, attr.value);
      }
    }
    for (const name of from.style) {
      if (/^(--|font|color|line-height|letter-spacing)/.test(name)) {
        to.style.setProperty(name, from.style.getPropertyValue(name), from.style.getPropertyPriority(name));
      }
    }
  }
  theme(source.documentElement, document.documentElement);
  theme(source.body, document.body);
  const app = source.querySelector("#root, #app, #__next, [data-reactroot]");
  let mount = document.body;
  if (app) {
    const shells = [app];
    // A single theme wrapper around the app is common with CSS variable providers.
    let child = app.firstElementChild;
    while (child && !child.nextElementSibling && child.matches("div, main, section") && shells.length < 5) {
      shells.push(child);
      child = child.firstElementChild;
    }
    for (const wrapper of shells) {
      const next = document.createElement(wrapper.localName);
      theme(wrapper, next);
      mount.append(next);
      mount = next;
    }
  } else {
    mount = document.body.appendChild(document.createElement("div"));
  }
  await Promise.all(pending);
  return mount;
}

function collectHostMetrics(componentFiber) {
  const rects = [];
  let primaryEl = null;
  let hostCount = 0;
  let singleRoot = true;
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
          else if (!primaryEl.contains(el)) singleRoot = false;
        }
      }
    } else if (f.tag === 6 && f.stateNode instanceof Text && f.stateNode.textContent?.trim()) {
      const range = document.createRange();
      range.selectNodeContents(f.stateNode);
      const r = range.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        rects.push(r);
        if (!primaryEl || !primaryEl.contains(f.stateNode)) singleRoot = false;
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
    singleRoot,
    hostCount,
  };
}

// Only the report needs context diagnostics. These measurements never become
// edit evidence: visible insets can include centering, borders or free space.
function readLinkedStyles(root, plan) {
  const result = readComponentStyles(root, plan);
  const css = getComputedStyle(root);
  const inherited = [];
  if (root.parentElement) {
    const parent = getComputedStyle(root.parentElement);
    for (const key of ["fontSize", "fontFamily", "lineHeight", "fontWeight", "letterSpacing"]) {
      if (css[key] === parent[key] && !root.style[key] && result.metrics[key] === css[key]) inherited.push(key);
    }
  }
  const insets = {};
  if (css.display.includes("flex") && css.transform === "none") {
    const row = css.flexDirection.startsWith("row");
    const vertical = (row ? css.alignItems : css.justifyContent) === "center";
    const horizontal = (row ? css.justifyContent : css.alignItems) === "center";
    const items = [];
    for (const child of root.childNodes) {
      if (child.nodeType === Node.TEXT_NODE && child.textContent.trim()) {
        const range = document.createRange();
        range.selectNodeContents(child);
        const rects = range.getClientRects();
        if (rects.length !== 1 || !css.lineHeight.endsWith("px")) return { ...result, inherited, insets };
        const rect = rects[0];
        const center = (rect.top + rect.bottom) / 2;
        const half = parseFloat(css.lineHeight) / 2;
        items.push({ top: center - half, bottom: center + half, left: rect.left, right: rect.right });
      } else if (child.nodeType === Node.ELEMENT_NODE) {
        const style = getComputedStyle(child);
        if (style.visibility !== "visible" || style.opacity === "0" || /^(absolute|fixed)$/.test(style.position)) continue;
        if (child.getClientRects().length) items.push(child.getBoundingClientRect());
      }
    }
    if (items.length) {
      const rect = root.getBoundingClientRect();
      if (vertical) {
        insets.paddingTop = Math.min(...items.map((item) => item.top)) - rect.top;
        insets.paddingBottom = rect.bottom - Math.max(...items.map((item) => item.bottom));
      }
      if (horizontal) {
        insets.paddingLeft = Math.min(...items.map((item) => item.left)) - rect.left;
        insets.paddingRight = rect.right - Math.max(...items.map((item) => item.right));
      }
    }
  }
  return { ...result, inherited, insets };
}

// Only the copy receives the draft, never the inspected page or a shared stylesheet.
function applyThemePreview(mount, { mode, values }) {
  if (mode !== "dark" && mode !== "light") throw new Error();
  const colors = /^--(?:background|foreground|(?:card|popover|primary|secondary|muted|accent|destructive)(?:-foreground)?|border|input|ring|chart-[1-5]|sidebar(?:-(?:foreground|(?:primary|accent)(?:-foreground)?|border|ring))?)$/;
  for (const [name, value] of Object.entries(values)) {
    if (typeof value !== "string" || !(
      (colors.test(name) && /^#[\da-f]{6}(?:[\da-f]{2})?$/i.test(value)) ||
      (name === "--radius" && /^\d+(?:\.\d+)?(?:rem|px)$/.test(value)) ||
      (name === "--font-sans" && /^(?:Inter|JetBrains Mono|Arial|Georgia|system-ui)$/.test(value)) ||
      (/^--shadow-(sm|md|lg)$/.test(name) && /^(?:none|0 \d+px \d+px rgb\(0 0 0 \/ 18%\))$/.test(value))
    )) throw new Error();
  }
  for (let el = mount; el; el = el.parentElement) {
    if (el === document.documentElement || el.matches(".dark, .light")) {
      el.classList.toggle("dark", mode === "dark");
      el.classList.toggle("light", mode === "light");
    }
    if (el.hasAttribute("data-theme")) el.setAttribute("data-theme", mode);
    for (const [name, value] of Object.entries(values)) el.style.setProperty(name, value);
  }
  document.documentElement.style.colorScheme = mode;
  document.documentElement.style.backgroundColor = "var(--background)";
}

// A compound component draws nothing useful by itself. Compose the shadcn ones from the exports of
// the project's own module, and return the part that the Figma component represents.
function composeExample(React, job, parts, ref) {
  const h = React.createElement;
  const { name, props, content = {} } = job;
  const Root = parts[job.exportName];
  const text = (key, fallback) => typeof content[key] === "string" && content[key] ? content[key] : fallback;
  const has = (...suffixes) => suffixes.every((suffix) => parts[name + suffix]);
  const part = (suffix, attrs, ...children) => h(parts[name + suffix], attrs, ...children);
  if (name === "Select" && has("Trigger", "Value")) {
    return h(Root, props, part("Trigger", { ref },
      part("Value", { placeholder: text("placeholder", "Selecione uma opção") })));
  }
  if (name === "Tabs" && has("List", "Trigger")) {
    return h(Root, { defaultValue: "first", ...props, ref }, part("List", null,
      ["first", "second", "third"].map((value, i) =>
        part("Trigger", { key: value, value }, text("tab" + (i + 1), "Aba " + (i + 1))))));
  }
  if (name === "Avatar" && has("Fallback")) {
    return h(Root, { ...props, ref }, part("Fallback", null, text("fallback", "AB")));
  }
  if (name === "Alert" && has("Title", "Description")) {
    return h(Root, { variant: props.variant, ref }, part("Title", null, text("title", "Atenção")),
      part("Description", null, text("description", props.children || "Revise os detalhes.")));
  }
  if (name === "Table" && has("Header", "Body", "Row", "Head", "Cell")) {
    const columns = [1, 2, 3].map((i) => text("header" + i, "Coluna " + i));
    return h(Root, { ...props, ref },
      part("Header", null, part("Row", null, columns.map((label, i) => part("Head", { key: i }, label)))),
      part("Body", null, part("Row", null, columns.map((_, i) => part("Cell", { key: i }, "Item")))));
  }
  // Overlays exist only while open, which is also how the Figma component draws them.
  if (name === "Dialog" && has("Content", "Title", "Description")) {
    return h(Root, { ...props, open: true }, part("Content", { ref },
      part("Title", null, text("title", "Título")), part("Description", null, text("description", "Descrição"))));
  }
  if (name === "DropdownMenu" && has("Trigger", "Content", "Item")) {
    return h(Root, { ...props, open: true }, part("Trigger", null, "Menu"), part("Content", { ref },
      [1, 2, 3].map((i) => part("Item", { key: i }, text("item" + i, "Item " + i)))));
  }
  if (name === "Tooltip" && has("Provider", "Trigger", "Content")) {
    return part("Provider", null, h(Root, { ...props, open: true }, part("Trigger", null, "Passe o mouse"),
      part("Content", { ref, side: content.side }, text("text", "Dica"))));
  }
  return null;
}

async function renderIsolated(job, React, createRoot) {
  let mount, Component, parts;
  const providers = [];
  async function load(entry) {
    const module = await import(/* @vite-ignore */ entry.path);
    const value = module[entry.exportName];
    if (!value) throw new Error();
    return value;
  }
  // Dialogs and menus focus themselves. This disposable document must never take the focus of Figmify.
  HTMLElement.prototype.focus = () => {};
  try {
    mount = await copyProjectTheme();
    if (job.themeOverrides) applyThemePreview(mount, job.themeOverrides);
    parts = await import(/* @vite-ignore */ job.path);
    Component = parts[job.exportName];
    if (!Component) throw new Error();
    if (job.keep) {
      // Draw it at the width that the Figma layer has, away from the edges of the document.
      const box = document.createElement("div");
      box.style.margin = "48px";
      if (job.width > 0) box.style.width = job.width + "px";
      // A vertical line takes its height from the parent, as `h-full` and `self-stretch` do.
      if (job.props.orientation === "vertical" && job.height > 0) {
        Object.assign(box.style, { display: "flex", height: job.height + "px" });
      }
      mount = mount.appendChild(box);
    }
  } catch {
    return { issue: "load" };
  }
  try {
    for (const entry of job.providers) providers.push(await load(entry));
  } catch {
    return { issue: "provider" };
  }
  return new Promise((resolve) => {
    const fail = () => resolve({ issue: providers.length ? "context" : "render" });
    class Boundary extends React.Component {
      state = { failed: false };
      static getDerivedStateFromError() { return { failed: true }; }
      componentDidCatch() { fail(); }
      render() { return this.state.failed ? null : this.props.children; }
    }
    // A provider can render wrappers, siblings or a loading state. Locate the
    // target in the committed tree without inserting a DOM node around it.
    class Target extends React.Component {
      part = React.createRef();
      componentDidMount() {
        setTimeout(async () => {
          try {
            mount.getBoundingClientRect();
            await document.fonts.ready;
            // An inline element ignores its width and height. Pages usually place such a component in
            // a flex parent, so give it one before measuring.
            if (Array.from(mount.children).some((child) => getComputedStyle(child).display === "inline")) {
              Object.assign(mount.style, { display: "flex", alignItems: "flex-start" });
            }
            const stack = [root._internalRoot?.current];
            const targets = [];
            while (stack.length) {
              const fiber = stack.pop();
              if (!fiber) continue;
              if (fiber.type === Target) targets.push(fiber);
              else if (fiber.child) stack.push(fiber.child);
              if (fiber.sibling) stack.push(fiber.sibling);
            }
            let element = this.part.current;
            if (!(element instanceof Element)) {
              const host = targets.length === 1 && collectHostMetrics(targets[0]);
              element = host?.singleRoot && host.rect ? host.primaryEl : null;
            }
            if (!element) resolve({ issue: "root" });
            else if (!job.keep) resolve(readLinkedStyles(element, job.plan));
            else resolve({ read(plan) {
              const { left, top, width, height } = element.getBoundingClientRect();
              return { ...readComponentStyles(element, plan), rect: { left: Math.round(left),
                top: Math.round(top), width: Math.round(width), height: Math.round(height) } };
            } });
          } catch {
            fail();
          }
        }, 50);
      }
      render() {
        return composeExample(React, job, parts, this.part) ?? React.createElement(Component, job.props);
      }
    }
    const root = createRoot(mount, { onCaughtError: fail, onUncaughtError: fail });
    job.unmount = () => root.unmount();
    const tree = providers.reduceRight((children, Provider, index) =>
      React.createElement(Provider, job.providers[index].props, children), React.createElement(Target));
    root.render(React.createElement(Boundary, null, tree));
  });
}

function buildIsolatedSource() {
  return `
import React from "react";
import { createRoot } from "react-dom/client";
${readComponentColors.toString()}
${readComponentMetrics.toString()}
${readComponentStyles.toString()}
${readLinkedStyles.toString()}
${collectHostMetrics.toString()}
${copyProjectTheme.toString()}
${applyThemePreview.toString()}
${composeExample.toString()}
${renderIsolated.toString()}
const job = window.frameElement?.figmifyJob;
if (job) renderIsolated(job, React, createRoot).then(job.finish, () => job.finish({ issue: "render" }));
`;
}

// Runs in the inspected page. Only the authenticated manifest supplies module
// paths. No props or project paths are interpolated into the HTML or JS source.
function moduleEntry(component) {
  const path = CONFIG.basePrefix + component.modulePath.split("/").map(encodeURIComponent).join("/").replace("/%40fs/", "/@fs/");
  return { path, name: component.name, exportName: component.exportType === "default" ? "default" : component.name };
}

function measureIsolated(shell, component, query, plan, providers, signal) {
  return new Promise((resolve) => {
    const frame = document.createElement("iframe");
    frame.tabIndex = -1;
    frame.inert = true;
    frame.style.cssText = "position:fixed;inset:0;opacity:0;pointer-events:none;border:0";
    frame.width = window.innerWidth;
    frame.height = window.innerHeight;
    const cancel = () => finish({ issue: providers.length ? "providerTimeout" : "timeout" });
    const timer = setTimeout(cancel, 5000);
    signal.addEventListener("abort", cancel, { once: true });
    function finish(result) {
      if (!frame.figmifyJob) return;
      clearTimeout(timer);
      signal.removeEventListener("abort", cancel);
      const { unmount } = frame.figmifyJob;
      delete frame.figmifyJob;
      try { unmount?.(); } catch { /* Discard the document even if an effect cleanup throws. */ }
      frame.remove();
      resolve(result);
    }
    frame.figmifyJob = {
      ...moduleEntry(component), providers,
      props: query.props, plan, finish,
    };
    frame.srcdoc = shell;
    overlayShadow.append(frame);
  });
}

function resolveProviders(components, context) {
  return (context?.providers ?? []).map(({ componentId, key, props }) => {
    const item = components.get(componentId);
    if (!item?.modulePath?.endsWith(".tsx") || JSON.stringify([item.filePath, item.name, item.exportType]) !== key) return null;
    return { ...moduleEntry(item), props };
  });
}

// The variant shown in Code Connect, when the app has no instance that looks like it. The document
// stays mounted until the selection or the theme of the app changes.
let preview = null;
let sourceRevision = 0;
let sourceTimer = 0;

// The box of a preview also keeps clicks away from the app underneath.
function dropPreviewBox(box) {
  try { box?.firstChild?.figmifyJob?.unmount?.(); } catch { /* The document is discarded anyway. */ }
  box?.remove();
}

function clearPreview() {
  if (!preview) return;
  const { box, previous, timer } = preview;
  preview = null;
  clearTimeout(timer);
  dropPreviewBox(previous);
  dropPreviewBox(box);
}

function themeSignature() {
  return JSON.stringify([
    [document.documentElement, document.body].map((el) =>
      Array.from(el.attributes, (attr) => attr.name + "=" + attr.value).filter((value) => !value.startsWith("style=cursor"))),
    document.styleSheets.length, document.adoptedStyleSheets?.length,
  ]);
}

function syncPreview(component) {
  const selection = JSON.stringify([component.id, state.isolate, state.themeOverrides?.revision]);
  const key = JSON.stringify([selection, themeSignature(), sourceRevision]);
  if (preview?.key === key) return preview;
  // While the same variant mounts again, the drawing it already has stays visible.
  let previous = null;
  if (preview?.selection === selection) {
    previous = preview.previous ?? (preview.result ? preview.box : null);
    if (previous === preview.box) preview.box = null;
    else preview.previous = null;
  }
  clearPreview();
  const current = preview = { key, selection, box: null, previous, result: null, timer: 0 };
  const done = (result) => {
    if (preview !== current || current.result) return;
    clearTimeout(current.timer);
    current.result = result;
    dropPreviewBox(current.previous);
    current.previous = null;
    if (current.box) current.box.style.opacity = "";
    renderOverlayAndNotify(false);
  };
  const components = new Map(state.components.map((item) => [item.id, item]));
  const providers = resolveProviders(components, state.isolate.context);
  if (providers.includes(null)) {
    current.result = { issue: "provider" };
    return current;
  }
  void (async () => {
    try {
      const response = await fetch(CONFIG.basePrefix + CONFIG.isolatedHtml, {
        headers: { "X-Figmify-Token": TOKEN }, cache: "no-store", redirect: "error",
      });
      if (!response.ok) throw new Error();
      const shell = await response.text();
      if (preview !== current) return;
      const box = current.box = document.createElement("div");
      box.style.cssText = "position:absolute;inset:0;pointer-events:auto";
      if (current.previous) box.style.opacity = "0";
      const frame = document.createElement("iframe");
      frame.title = "Prévia isolada";
      frame.tabIndex = -1;
      frame.inert = true;
      const background = getComputedStyle(document.body).backgroundColor;
      frame.style.cssText = "position:absolute;inset:0;width:100%;height:100%;border:0;pointer-events:none";
      frame.style.background = background && background !== "rgba(0, 0, 0, 0)" ? background : "#fff";
      frame.figmifyJob = {
        ...moduleEntry(component), providers, keep: true,
        themeOverrides: state.themeOverrides,
        props: state.isolate.props, content: state.isolate.content, width: state.isolate.width, height: state.isolate.height, finish: done,
      };
      current.timer = setTimeout(() => done({ issue: providers.length ? "providerTimeout" : "timeout" }), 8000);
      frame.srcdoc = shell;
      box.append(frame);
      overlayShadow.append(box);
    } catch {
      done({ issue: "load" });
    }
  })();
  return current;
}

async function measureLinks(data) {
  activeScan?.controller.abort();
  const controller = new AbortController();
  const { signal } = controller;
  activeScan = { controller, requestId: data.requestId };
  scanMountedComponents();
  const components = new Map(state.components.map((item) => [item.id, item]));
  const providers = resolveProviders(components, data.context);
  const queue = [];
  // Read mounted instances in one React commit before starting any imports.
  const results = data.queries.map(({ componentId, comparison, unwritten }, index) => {
    const instances = data.context?.isolated ? [] : state.instancesByCompId.get(componentId) || [];
    const candidates = [];
    for (const item of instances) {
      if (!matchesAppearance(item, comparison, unwritten)) continue;
      const host = collectHostMetrics(item.fiber);
      if (!host.rect) continue;
      if (!host.singleRoot || !host.primaryEl) return { issue: "root" };
      candidates.push({ item, element: host.primaryEl });
    }
    if (candidates.length) {
      // With several instances, prefer an exact label/prop match. Never infer a
      // style from DOM order when the remaining instances disagree.
      const props = data.queries[index].props;
      const exact = candidates.length > 1 && props ? candidates.filter(({ item }) =>
        Object.entries(props).every(([key, value]) => item.fiber.memoizedProps?.[key] === value)) : [];
      const matches = exact.length ? exact : candidates;
      const read = (entry) => readLinkedStyles(entry.element, data.plans[componentId]);
      const first = read(matches[0]);
      if (matches.length > 1) {
        const signature = JSON.stringify(first);
        if (matches.slice(1).some((entry) => JSON.stringify(read(entry)) !== signature)) return { issue: "instances" };
      }
      return first;
    }
    if (providers.includes(null)) return { isolated: true, issue: "provider" };
    const comp = components.get(componentId);
    if (!comp?.modulePath?.endsWith(".tsx")) return { issue: "missing" };
    if (!data.queries[index].props) return { issue: "props" };
    queue.push(index);
    return { isolated: true, issue: "load" };
  });
  if (queue.length) {
    let done = results.length - queue.length;
    const progress = () => notifyParent({ type: "figmify:linked-progress", requestId: data.requestId, done });
    progress();
    try {
      const response = await fetch(CONFIG.basePrefix + CONFIG.isolatedHtml, {
        headers: { "X-Figmify-Token": TOKEN }, cache: "no-store", redirect: "error", signal,
      });
      if (!response.ok) throw new Error();
      const shell = await response.text();
      let cursor = 0;
      async function worker() {
        while (!signal.aborted && cursor < queue.length) {
          const index = queue[cursor++];
          const query = data.queries[index];
          const component = components.get(query.componentId);
          try {
            const reading = await measureIsolated(shell, component, query, data.plans[component.id], providers, signal);
            results[index] = { ...reading, isolated: true };
          } catch { /* Keep the individual load issue and continue. */ }
          done++;
          if (!signal.aborted && done < results.length) progress();
        }
      }
      await Promise.all(Array.from({ length: Math.min(queue.length, 3) }, worker));
    } catch { /* Retain mounted readings even when the shell is unavailable. */ }
  }
  if (signal.aborted) return;
  activeScan = null;
  notifyParent({ type: "figmify:linked-results", requestId: data.requestId, results });
}

function buildInspectorSource(basePrefix) {
  const configJson = JSON.stringify({ basePrefix, isolatedHtml: ISOLATED_HTML });
  return `// Figmify Live React Component Inspector (React DevTools-style Fiber overlay).
// Runs inside the real application without mutating repository files or leaking styles.

const CONFIG = ${configJson};
${readComponentColors.toString()}
${readComponentMetrics.toString()}
${readComponentStyles.toString()}
${readLinkedStyles.toString()}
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
  const isWrapper = fiber.tag === 11 || fiber.tag === 14 || fiber.tag === 15;
  if (name && /^[A-Z]/.test(name)) return { name, isWrapper };
  return fn || isWrapper ? { name: "", isWrapper } : null;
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

${collectHostMetrics.toString()}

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
  byName: new Map(),
  byExport: new Map(),
  selectedComponentId: "",
  selectedInstanceIndex: 0,
  comparison: null,
  isolate: null,
  requestId: 0,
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
let lastActiveIndex = 0;

function exportKey(comp) {
  return JSON.stringify([comp.filePath, comp.name, comp.exportType]);
}

function indexManifest(components) {
  state.manifestLoaded = true;
  state.components = components || [];
  state.byName = new Map();
  state.byExport = new Map();
  for (const comp of state.components) {
    state.byExport.set(exportKey(comp), comp);
    const list = state.byName.get(comp.name) || [];
    list.push(comp);
    state.byName.set(comp.name, list);
  }
}

function matchExactExport(fiber) {
  const registry = globalThis[Symbol.for("figmify.vite.exports")];
  return state.byExport.get(registry?.get(fiber.elementType) || registry?.get(fiber.type));
}

// React only tells which file created an element, not which one defines its component. So a
// component without a registered export is matched by name, never by file. The name is no proof
// once that export is loaded: libraries have components with the names that projects also use.
function matchManifestComponent(fiber, meta) {
  const exact = matchExactExport(fiber);
  if (exact) return exact;
  const loaded = globalThis[Symbol.for("figmify.vite.loaded")];
  return state.byName.get(meta.name)?.find((comp) => !loaded?.has(exportKey(comp))) || null;
}

function scanMountedComponents() {
  const roots = findRootFibers();
  state.roots = roots;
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
      const meta = state.comparison ? null : getComponentMeta(fiber);
      let nextWrapperMatchId = null;
      if (meta || state.comparison) {
        // Code Connect needs the exact export, even with duplicate display names.
        const matched = state.comparison ? matchExactExport(fiber) : matchManifestComponent(fiber, meta);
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
          if (meta?.isWrapper) {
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

function matchesAppearance(instance, props, unwritten) {
  return Object.entries(props || {}).every(([name, value]) => {
    const prop = instance.fiber.memoizedProps?.[name];
    if (prop != null) return String(prop) === value;
    // defaultChecked, or a click in the app, turns a control on without a checked prop.
    if (name === "checked") {
      const element = collectHostMetrics(instance.fiber).primaryEl;
      const drawn = element?.getAttribute("aria-checked")
        ?? (element?.type === "checkbox" || element?.type === "radio" ? String(element.checked) : null);
      if (drawn != null) return drawn === value;
    }
    // Code usually leaves the default look unwritten. The link says which value that is.
    const declared = unwritten?.[name];
    return declared != null ? value === declared
      : value === "false" || value === "default" || name === "orientation" && value === "horizontal";
  });
}

${moduleEntry.toString()}
${measureIsolated.toString()}
${resolveProviders.toString()}
let preview = null;
let sourceRevision = 0;
let sourceTimer = 0;
${dropPreviewBox.toString()}
${clearPreview.toString()}
${themeSignature.toString()}
${syncPreview.toString()}
let activeScan;
${measureLinks.toString()}

function renderOverlayAndNotify(shouldScroll) {
  if (!overlayShadow) overlayShadow = createOverlayRoot();
  const layer = overlayShadow.getElementById("layer");
  if (!layer) return;
  layer.innerHTML = "";

  const compId = state.selectedComponentId;
  const instances = compId ? state.instancesByCompId.get(compId) || [] : [];
  const count = instances.length;
  const matches = (instance) => matchesAppearance(instance, state.comparison, state.unwritten);
  const component = state.components.find((item) => item.id === compId);
  // A theme request must never fall back to inspecting or scrolling a live instance.
  if (state.themeOverrides && (!state.isolate || !component?.modulePath?.endsWith(".tsx") ||
      exportKey(component) !== state.themeOverrides.componentKey)) {
    clearPreview();
    if (state.manifestLoaded) notifyParent({
      type: "figmify:inspector-state", componentId: compId, isolated: true, issue: "load",
      requestId: state.requestId, themeRevision: state.themeOverrides.revision,
    });
    return;
  }
  // An instance picked by the person wins. Otherwise a mounted instance that looks like the variant.
  if (state.themeOverrides || (state.comparison && state.isolate && state.selectedInstanceIndex < 0 && component?.modulePath?.endsWith(".tsx") &&
      !instances.some((item) => matches(item) && collectHostMetrics(item.fiber).rect))) {
    const { result, previous } = syncPreview(component);
    // Keep the last reading until the new drawing can be measured.
    if (!result && previous) return;
    const reading = result?.read?.(state.stylePlan);
    notifyParent({
      type: "figmify:inspector-state",
      componentId: compId,
      instanceIndex: 0,
      instanceCount: count,
      isolated: true,
      themeRevision: state.themeOverrides?.revision,
      issue: result?.issue,
      rect: reading?.rect || null,
      viewportWidth: window.innerWidth,
      viewportHeight: window.innerHeight,
      requestId: state.requestId,
      propsMatch: !!reading,
      colors: reading?.colors,
      metrics: reading?.metrics,
      evidence: reading?.evidence,
      runtimeProps: [],
      mountedCounts: state.mountedCounts,
      currentPath: window.location.pathname + window.location.search + window.location.hash,
    });
    return;
  }
  clearPreview();
  let requested = state.selectedInstanceIndex;
  if (requested < 0) {
    requested = instances.findIndex((item) => matches(item) && collectHostMetrics(item.fiber).rect);
    if (requested < 0) requested = instances.findIndex(matches);
  }
  const safeIndex = count > 0 ? Math.max(0, Math.min(requested, count - 1)) : 0;
  lastActiveIndex = safeIndex;
  const active = count > 0 ? instances[safeIndex] : null;

  let activeMetrics = active ? collectHostMetrics(active.fiber) : null;

  const scrollKey = compId + ":" + safeIndex;
  if (!activeMetrics?.rect) lastScrolledKey = "";
  if (
    (shouldScroll || state.comparison) &&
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

  const measured = state.comparison && activeMetrics?.singleRoot
    ? readComponentStyles(activeMetrics.primaryEl, state.stylePlan) : null;
  notifyParent({
    type: "figmify:inspector-state",
    componentId: compId,
    instanceIndex: safeIndex,
    instanceCount: count,
    rect: activeMetrics?.rect || null,
    viewportWidth: window.innerWidth,
    viewportHeight: window.innerHeight,
    requestId: state.requestId,
    propsMatch: !!active && matches(active),
    colors: measured?.colors,
    metrics: measured?.metrics,
    evidence: measured?.evidence,
    runtimeProps: active && !state.comparison ? serializeRuntimeProps(active.fiber) : [],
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
  if (rescanTimer) return;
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
          const matched = matchManifestComponent(fiber, meta);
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

let manifestRequest = 0;
async function fetchManifest() {
  if (!TOKEN) return;
  const id = ++manifestRequest;
  try {
    const res = await fetch(
      CONFIG.basePrefix +
        "/__figmify_workbench/manifest.json?token=" +
        encodeURIComponent(TOKEN),
      { cache: "no-store" },
    );
    if (!res.ok) return;
    const data = await res.json();
    if (id !== manifestRequest) return;
    indexManifest(data.components || []);
    scanMountedComponents();
    renderOverlayAndNotify(true);
  } catch {
    // Ignore transient reload errors.
  }
}

window.addEventListener("message", (event) => {
  if (event.source !== window.parent || !TOKEN || !isAllowedOrigin(event.origin)) return;
  const data = event.data;
  if (!data || data.token !== TOKEN) return;

  if (data.type === "figmify:measure-links" && state.comparison && Array.isArray(data.queries)) {
    void measureLinks(data);
  } else if (data.type === "figmify:cancel-links" && activeScan?.requestId === data.requestId) {
    activeScan?.controller.abort();
  } else if (data.type === "figmify:inspector-update") {
    state.comparison = data.comparison || null;
    state.unwritten = data.unwritten || null;
    state.isolate = data.isolate || null;
    state.themeOverrides = data.themeOverrides || null;
    state.stylePlan = data.stylePlan || null;
    state.requestId = data.requestId;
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
    clearPreview();
    void fetchManifest();
  }
});

// A hot update reaches the app but not the document of the isolated preview.
import.meta.hot?.on("figmify:source-changed", () => {
  clearTimeout(sourceTimer);
  sourceTimer = setTimeout(() => {
    sourceRevision++;
    scheduleOverlayOnly();
  }, 150);
});

window.addEventListener("scroll", scheduleOverlayOnly, true);
window.addEventListener("pagehide", () => { if (state.themeOverrides) clearPreview(); });
window.addEventListener("resize", scheduleOverlayOnly);
document.addEventListener("mousemove", onPickMove, true);
document.addEventListener("click", onPickClick, true);

const observer = new MutationObserver((mutations) => {
  const relevant = mutations.some((m) => m.target?.id !== "__figmify-inspector-host");
  if (relevant) scheduleRescan(false);
});

function boot() {
  observer.observe(document.documentElement, {
    childList: true, subtree: true, attributes: true, characterData: true,
  });
  // Style sheets, media queries and CSS transitions can change styles without a DOM mutation.
  let lastStyles = "";
  setInterval(() => {
    if (!state.comparison || document.hidden) return;
    // React can commit a prop change without touching a single DOM attribute.
    for (const root of state.roots || []) {
      if (root.stateNode?.current && root.stateNode.current !== root) {
        scheduleRescan(false);
        return;
      }
    }
    let signature;
    if (preview) {
      // Hot updates and theme switches reach the isolated document without touching the page.
      signature = JSON.stringify([preview.result?.read?.(state.stylePlan), themeSignature()]);
    } else {
      const instances = state.instancesByCompId.get(state.selectedComponentId);
      if (!instances?.length) return;
      const entry = instances[lastActiveIndex];
      const metrics = entry && collectHostMetrics(entry.fiber);
      const styles = metrics?.singleRoot ? readComponentStyles(metrics.primaryEl, state.stylePlan) : null;
      signature = JSON.stringify([styles, metrics?.rect]);
    }
    if (signature !== lastStyles) {
      lastStyles = signature;
      scheduleOverlayOnly();
    }
  }, 400);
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
  let manifestTime;
  const byFile = new Map();
  function exportsForFile(filePath) {
    // The desktop app atomically refreshes the allowlist when the catalog changes.
    const mtime = fs.statSync(manifestPath).mtimeMs;
    if (mtime !== manifestTime) {
      byFile.clear();
      for (const entry of readManifest().components) {
        if (!/^[A-Z][A-Za-z0-9_]*$/.test(entry.name)) continue;
        if (!byFile.has(entry.filePath)) byFile.set(entry.filePath, []);
        byFile.get(entry.filePath).push(entry);
      }
      manifestTime = mtime;
    }
    return byFile.get(filePath);
  }

  return {
    name: "figmify-workbench-inspector",
    enforce: "pre",
    configResolved(config) {
      const raw = config.base || "/";
      basePrefix = raw === "/" ? "" : raw.replace(/\/+$/, "");
    },
    // Register exact export identities for the main page without eagerly loading lazy routes.
    transform(code, id) {
      if (!id.endsWith(".tsx")) return null;
      const rel = path.relative(repoRoot, id).split(path.sep).join("/");
      const components = exportsForFile(rel);
      if (!components) return null;
      const registrations = components.map(({ name, filePath, exportType }) => {
        const key = JSON.stringify([filePath, name, exportType]);
        return `if (typeof ${name} === "function" || (typeof ${name} === "object" && ${name})) {
          (globalThis[Symbol.for("figmify.vite.exports")] ??= new WeakMap()).set(${name}, ${JSON.stringify(key)});
          (globalThis[Symbol.for("figmify.vite.loaded")] ??= new Set()).add(${JSON.stringify(key)});
        }`;
      });
      return { code: code + "\n;" + registrations.join("\n"), map: null };
    },
    resolveId(id) {
      const clean = id.split("?")[0];
      if (clean === ISOLATED_URL || clean === ISOLATED_ID) return ISOLATED_ID;
      if (clean === INSPECTOR_URL || clean === INSPECTOR_ID || clean.endsWith(INSPECTOR_URL)) {
        return INSPECTOR_ID;
      }
      return null;
    },
    load(id) {
      if (id === ISOLATED_ID) return buildIsolatedSource();
      if (id === INSPECTOR_ID) {
        return buildInspectorSource(basePrefix);
      }
      return null;
    },
    transformIndexHtml(_html, ctx) {
      if (ctx.path.endsWith(ISOLATED_HTML)) return [];
      return [
        {
          tag: "script",
          attrs: { type: "module", src: `${basePrefix}${INSPECTOR_URL}` },
          injectTo: "body",
        },
      ];
    },
    configureServer(server) {
      server.watcher.on("change", (file) => {
        if (/\.(?:[cm]?[jt]sx?|css|json)$/.test(file)) {
          server.ws.send({ type: "custom", event: "figmify:source-changed" });
        }
      });
      server.middlewares.use(async (req, res, next) => {
        try {
          const url = new URL(req.url || "/", "http://127.0.0.1");
          if (url.pathname === basePrefix + ISOLATED_HTML) {
            if (!tokenMatches(req.headers["x-figmify-token"])) {
              res.statusCode = 403;
              res.end("Forbidden");
              return;
            }
            // Let the project's Vite plugins install their own React Refresh preamble.
            const html = await server.transformIndexHtml(ISOLATED_HTML,
              `<!doctype html><html><head></head><body><script type="module" src="${ISOLATED_URL}"></script></body></html>`);
            res.setHeader("Content-Type", "text/html; charset=utf-8");
            res.setHeader("Cache-Control", "no-store");
            res.end(html);
            return;
          }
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

let server;
const shutdown = async () => {
  // An open connection or a plugin of the project may keep Vite from closing.
  setTimeout(() => process.exit(0), 2000).unref();
  try {
    await server?.close();
  } finally {
    process.exit(0);
  }
};
process.on("SIGTERM", shutdown);
process.on("SIGINT", shutdown);
// Figmify holds the other end of the input. The system closes it even when Figmify crashes, which
// would leave this server running with nobody to stop it.
process.stdin.on("close", shutdown).on("error", () => {}).resume();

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
// Code Connect and the report mount components that the app may not import yet. Vite must prepare
// their packages at startup: optimizing one in the middle of the session leaves two copies of React.
// Only installed, declared packages are listed, so one broken component cannot stop the others.
function componentPackages() {
  let declared = {};
  try {
    const pkg = JSON.parse(fs.readFileSync(path.join(projectRoot, "package.json"), "utf8"));
    declared = { ...pkg.devDependencies, ...pkg.peerDependencies, ...pkg.dependencies };
  } catch {
    return [];
  }
  const found = new Set();
  for (const { modulePath = "" } of readManifest().components || []) {
    let source;
    try {
      source = fs.readFileSync(path.join(projectRoot, modulePath), "utf8");
    } catch {
      continue;
    }
    for (const [, typeOnly, specifier] of source.matchAll(/^\s*(?:import|export)\s+(type\s)?[^"';]*?\bfrom\s*["']([^"']+)["']/gm)) {
      const name = specifier.split("/").slice(0, specifier.startsWith("@") ? 2 : 1).join("/");
      if (!typeOnly && Object.hasOwn(declared, name) && !/^(workspace|file|link):/.test(declared[name]) &&
          !/\.(css|scss|sass|less|svg|png|jpe?g|webp)$/.test(specifier) &&
          [projectRoot, repoRoot].some((root) => fs.existsSync(path.join(root, "node_modules", name)))) {
        found.add(specifier);
      }
    }
  }
  return [...found];
}

server = await vite.createServer({
  root: projectRoot,
  optimizeDeps: { include: componentPackages() },
  clearScreen: false,
  server: serverConfig,
  plugins: [figmifyInspectorPlugin()],
});

await server.listen();
const address = server.httpServer?.address();
const port = typeof address === "object" && address ? address.port : 0;
const base = server.config.base || "/";
console.log(`FIGMIFY_WORKBENCH_READY ${JSON.stringify({ port, base })}`);
