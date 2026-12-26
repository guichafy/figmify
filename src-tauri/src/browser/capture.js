// Isolated CDP world. Only measured geometry, visible text, paths and typed
// color values leave the page. Never serialize markup, URLs or control values.
(() => {
  const html = document.documentElement;
  const pixel = document.createElement("canvas").getContext("2d", { willReadFrequently: true });
  const palette = new Map();
  function color(css) {
    if (!css || css.length > 128 || !CSS.supports("color", css) || css.includes("var(")) return null;
    if (palette.has(css)) return palette.get(css);
    pixel.clearRect(0, 0, 1, 1);
    pixel.fillStyle = css;
    pixel.fillRect(0, 0, 1, 1);
    const [r, g, b, a] = pixel.getImageData(0, 0, 1, 1).data;
    const hex = "#" + [r,g,b,a].map(n => n.toString(16).padStart(2, "0")).join("");
    palette.set(css, hex);
    return hex;
  }
  const px = value => Math.min(100000, Math.max(-100000, parseFloat(value) || 0));
  const visible = r => r.width > 0 && r.height > 0 && r.right > 0 && r.bottom > 0 && r.x < innerWidth && r.y < innerHeight;
  const box = (r, parent) => ({ x: px(r.x - parent.x), y: px(r.y - parent.y), width: px(r.width), height: px(r.height) });
  const align = { center: "CENTER", end: "MAX", "flex-end": "MAX", "space-between": "SPACE_BETWEEN" };
  function layout(style, node, bounds) {
    if (!style.display.endsWith("flex")) return null;
    // Reflowing only the visible siblings would move them back to the start of
    // a clipped row or column. Keep the measured offsets in that container.
    if (bounds.left < 0 || bounds.top < 0 || bounds.right > innerWidth || bounds.bottom > innerHeight ||
        node.scrollLeft || node.scrollTop) return null;
    const column = style.flexDirection.startsWith("column");
    return {
      mode: column ? "VERTICAL" : "HORIZONTAL",
      spacing: px(column ? style.rowGap : style.columnGap),
      paddingTop: px(style.paddingTop), paddingBottom: px(style.paddingBottom),
      paddingLeft: px(style.paddingLeft), paddingRight: px(style.paddingRight),
      primaryAlign: align[style.justifyContent] || "MIN", counterAlign: align[style.alignItems] || "MIN",
      primarySizing: "FIXED", counterSizing: "FIXED", wrap: style.flexWrap !== "nowrap",
    };
  }
  let count = 1, truncated = false;
  function add(parent, child) {
    if (count >= 128) { truncated = true; return false; }
    count++;
    parent.children.push(child);
    return true;
  }
  function vector(node, bounds, parent) {
    for (const el of node.querySelectorAll("path,rect,circle,ellipse,line,polyline,polygon")) {
      if (count >= 128) { truncated = true; break; }
      const style = getComputedStyle(el), matrix = el.getScreenCTM();
      if (!matrix || style.display === "none" || style.visibility === "hidden") continue;
      const length = el.getTotalLength();
      if (!length) continue;
      const steps = Math.max(8, Math.min(256, Math.ceil(length)));
      let data = "";
      for (let i = 0; i <= steps; i++) {
        const point = el.getPointAtLength(length * i / steps).matrixTransform(matrix);
        data += (i ? "L" : "M") + (point.x - bounds.x).toFixed(2) + " " + (point.y - bounds.y).toFixed(2);
      }
      add(parent, { name: el.localName, nodeType: "VECTOR", ...box(bounds, bounds),
        fill: color(style.fill), stroke: color(style.stroke), strokeWeight: px(style.strokeWidth),
        path: { data, windingRule: style.fillRule, isStroke: style.fill === "none", strokeCap: ({ round: "ROUND", square: "SQUARE" })[style.strokeLinecap] || "NONE", strokeJoin: ({ round: "ROUND", bevel: "BEVEL" })[style.strokeLinejoin] || "MITER" },
      });
    }
  }
  function visit(node, parent, bounds, depth) {
    if (depth > 30 || count >= 128) { truncated = true; return; }
    if (node.nodeType === Node.TEXT_NODE) {
      const value = node.data.replace(/\s+/g, " ").trim().slice(0, 2048);
      if (!value) return;
      const range = document.createRange();
      range.selectNodeContents(node);
      const r = range.getBoundingClientRect();
      if (!visible(r)) return;
      const s = getComputedStyle(node.parentElement || node.parentNode.host);
      add(parent, { nodeType: "TEXT", name: value.slice(0, 40), ...box(r, bounds), fill: color(s.color),
        text: { characters: value, fontFamily: s.fontFamily.split(",")[0].replace(/["']/g, "").trim().slice(0, 80),
          fontSize: px(s.fontSize), fontWeight: Math.round(px(s.fontWeight)), fontStyle: px(s.fontWeight) >= 700 ? "Bold" : s.fontStyle === "italic" ? "Italic" : "Regular",
          lineHeight: px(s.lineHeight) || null, letterSpacing: px(s.letterSpacing), textAlign: ({ center: "CENTER", right: "RIGHT", end: "RIGHT", justify: "JUSTIFIED" })[s.textAlign] || "LEFT" },
      });
      return;
    }
    if (node.nodeType !== Node.ELEMENT_NODE || node.matches("script,style,noscript,template,iframe,object,vite-error-overlay,#__figmify-inspector-host")) return;
    const s = getComputedStyle(node);
    if (s.display === "none" || s.visibility === "hidden" || +s.opacity === 0) return;
    const r = node.getBoundingClientRect();
    const sensitive = node.matches("input,textarea,select,option") || node.isContentEditable;
    if (!visible(r)) {
      if (!sensitive && (s.display === "contents" || s.overflow === "visible")) descend(node, parent, bounds, depth);
      return;
    }
    const entry = { nodeType: "FRAME", name: node.localName, ...box(r,bounds),
      fill: color(s.backgroundColor), radius: Math.min(px(s.borderTopLeftRadius), r.width / 2, r.height / 2),
      opacity: +s.opacity, stroke: color(s.borderTopColor), strokeWeight: px(s.borderTopWidth),
      autoLayout: layout(s, node, r), clip: s.overflow !== "visible", absolute: ["fixed","absolute"].includes(s.position), children: [] };
    if (!add(parent, entry) || sensitive) return;
    if (node.localName === "svg") vector(node, r, entry);
    else descend(node.shadowRoot || node, entry, r, depth);
  }
  function descend(node, parent, bounds, depth) {
    for (const child of node.childNodes) {
      if (count >= 128) { truncated = true; break; }
      visit(child, parent, bounds, depth + 1);
    }
  }
  const root = { nodeType: "FRAME", name: "Captura local", x: 0, y: 0, width: innerWidth, height: innerHeight,
    fill: color(getComputedStyle(html).backgroundColor), clip: true, children: [] };
  if (!root.fill || root.fill.endsWith("00")) root.fill = "#ffffffff";
  visit(document.body, root, root, 0);

  function tokens() {
    const styles = getComputedStyle(html);
    const values = new Map();
    for (const name of styles) {
      if (!/^--[a-zA-Z][\w-]{0,62}$/.test(name) || /secret|token|key|password|auth|cookie/i.test(name)) continue;
      const value = color(styles.getPropertyValue(name).trim());
      if (value) values.set(name, value);
      if (values.size === 128) break;
    }
    return values;
  }
  const original = html.getAttribute("class");
  const dark = html.classList.contains("dark");
  const active = tokens();
  let other;
  try {
    html.classList.toggle("dark", !dark);
    other = tokens();
  } finally {
    if (original === null) html.removeAttribute("class");
    else html.setAttribute("class", original);
  }
  const updates = [];
  for (const name of new Set([...active.keys(), ...other.keys()])) {
    if (updates.length === 128) break;
    const current = active.get(name) ?? other.get(name), alternate = other.get(name) ?? current;
    updates.push({ variableName: "color/" + name.slice(2), collectionName: "CSS local", valueType: "COLOR",
      modeValues: dark ? { dark: current, light: alternate } : { light: current, dark: alternate } });
  }
  return { root, updates, truncated, dark };
})()
