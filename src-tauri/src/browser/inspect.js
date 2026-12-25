(function inspectElementAt(x, y, requestedDepth) {
  const start = document.elementFromPoint(x, y);
  if (!start || start === document.documentElement) return null;

  let el = start;
  let depth = 0;
  const maxDepth = Math.max(0, Math.min(32, Number(requestedDepth) || 0));
  while (depth < maxDepth && el.parentElement && el.parentElement !== document.documentElement) {
    el = el.parentElement;
    depth += 1;
  }

  const hasParent = Boolean(el.parentElement && el.parentElement !== document.documentElement);
  const tag = (el.tagName || "div").toLowerCase();
  const rawId = typeof el.id === "string" ? el.id.trim() : "";
  const id = rawId && rawId.length <= 80 ? rawId : null;

  const classes = [];
  if (el.classList && typeof el.classList.length === "number") {
    for (let i = 0; i < el.classList.length && classes.length < 12; i++) {
      const cls = String(el.classList[i] || "").trim();
      if (cls && cls.length <= 80) classes.push(cls);
    }
  }

  const escapeIdent = (value) =>
    typeof CSS !== "undefined" && typeof CSS.escape === "function"
      ? CSS.escape(value)
      : value.replace(/[^a-zA-Z0-9_-]/g, "\\$&");

  const attrString = (node, name, maxLen = 120) => {
    const val = node.getAttribute?.(name);
    if (typeof val !== "string") return null;
    const cleaned = val.replace(/\s+/g, " ").trim();
    return cleaned ? cleaned.slice(0, maxLen) : null;
  };

  const role = attrString(el, "role", 40);
  const ariaLabel = attrString(el, "aria-label", 120);
  const testId = attrString(el, "data-testid", 80) || attrString(el, "data-test-id", 80);

  function buildSegment(node) {
    const t = (node.tagName || "div").toLowerCase();
    const nid = typeof node.id === "string" ? node.id.trim() : "";
    if (nid && nid.length <= 64) {
      return `${t}#${escapeIdent(nid)}`;
    }
    const tid = attrString(node, "data-testid", 64);
    if (tid) {
      return `${t}[data-testid="${tid.replace(/"/g, '\\"')}"]`;
    }
    const segClasses = [];
    if (node.classList) {
      for (let i = 0; i < node.classList.length && segClasses.length < 2; i++) {
        const cls = String(node.classList[i] || "").trim();
        if (cls && cls.length <= 40 && !cls.includes("[") && !cls.includes(":")) {
          segClasses.push("." + escapeIdent(cls));
        }
      }
      if (!segClasses.length && node.classList.length > 0) {
        const first = String(node.classList[0] || "").trim();
        if (first && first.length <= 40) segClasses.push("." + escapeIdent(first));
      }
    }
    let nth = "";
    if (node.parentElement && !segClasses.length) {
      let sameTag = 0;
      let index = 0;
      for (const sibling of node.parentElement.children) {
        if (sibling.tagName === node.tagName) {
          sameTag += 1;
          if (sibling === node) index = sameTag;
        }
      }
      if (sameTag > 1) nth = `:nth-of-type(${index})`;
    }
    return t + segClasses.join("") + nth;
  }

  const segments = [];
  let cursor = el;
  for (let steps = 0; cursor && cursor !== document.documentElement && steps < 4; steps++) {
    const seg = buildSegment(cursor);
    segments.unshift(seg);
    if (seg.includes("#") || seg.includes("data-testid") || cursor === document.body) break;
    cursor = cursor.parentElement;
  }
  const selector = segments.join(" > ").slice(0, 240);

  const isSensitiveControl = (node) => {
    let curr = node;
    while (curr && curr !== document.documentElement) {
      const t = (curr.tagName || "").toLowerCase();
      if (t === "input" || t === "textarea" || t === "select" || curr.isContentEditable) {
        return true;
      }
      curr = curr.parentElement;
    }
    return false;
  };

  // `innerText` also repeats what was typed in the fields inside the element.
  const containsEditable = Boolean(
    el.querySelector("textarea, select, [contenteditable]:not([contenteditable='false' i])"),
  );

  let textPreview = null;
  if (!isSensitiveControl(el) && !containsEditable) {
    const rawText = typeof el.innerText === "string" ? el.innerText : el.textContent || "";
    const collapsed = rawText.replace(/\s+/g, " ").trim();
    if (collapsed) textPreview = collapsed.slice(0, 120);
  }

  function extractComponentName(type) {
    if (!type) return null;
    let name = null;
    if (typeof type === "function") {
      name = type.displayName || type.name || null;
    } else if (typeof type === "object") {
      name =
        type.displayName ||
        type.render?.displayName ||
        type.render?.name ||
        type.type?.displayName ||
        type.type?.name ||
        null;
    }
    if (typeof name !== "string") return null;
    const trimmed = name.trim();
    if (
      !trimmed ||
      !/^[A-Z]/.test(trimmed) ||
      ["Fragment", "Suspense", "StrictMode", "Profiler", "Provider", "Consumer", "Context"].includes(trimmed)
    ) {
      return null;
    }
    return trimmed.slice(0, 80);
  }

  function formatDebugSource(source) {
    if (!source || typeof source.fileName !== "string") return null;
    const file = source.fileName.trim();
    if (!file) return null;
    const line = typeof source.lineNumber === "number" && source.lineNumber > 0 ? `:${source.lineNumber}` : "";
    return `${file}${line}`.slice(0, 260);
  }

  const componentStack = [];
  let sourceLocation = null;
  let fiberHost = el;
  let fiber = null;
  for (let hops = 0; fiberHost && fiberHost !== document.documentElement && hops < 6; hops++) {
    const key = Object.keys(fiberHost).find(
      (k) => k.startsWith("__reactFiber$") || k.startsWith("__reactInternalInstance$"),
    );
    if (key) {
      fiber = fiberHost[key];
      break;
    }
    fiberHost = fiberHost.parentElement;
  }

  for (let hops = 0; fiber && hops < 40; hops++, fiber = fiber.return) {
    if (!sourceLocation) {
      sourceLocation = formatDebugSource(fiber._debugSource) || formatDebugSource(fiber._debugOwner?._debugSource);
    }
    const name = extractComponentName(fiber.type);
    if (name && componentStack[componentStack.length - 1] !== name) {
      componentStack.push(name);
      if (componentStack.length >= 6) break;
    }
  }

  const rect = el.getBoundingClientRect();
  const computed = window.getComputedStyle(el);
  const firstFont = computed.fontFamily
    ? computed.fontFamily.split(",")[0].trim().replace(/^['"]|['"]$/g, "").slice(0, 60)
    : null;
  const bg = computed.backgroundColor;
  const backgroundColor = bg && bg !== "rgba(0, 0, 0, 0)" && bg !== "transparent" ? bg : null;

  return {
    tag,
    id,
    classes,
    selector,
    role,
    ariaLabel,
    testId,
    textPreview,
    componentName: componentStack[0] || null,
    componentStack,
    sourceLocation,
    rect: {
      x: Number.isFinite(rect.x) ? rect.x : 0,
      y: Number.isFinite(rect.y) ? rect.y : 0,
      width: Number.isFinite(rect.width) ? rect.width : 0,
      height: Number.isFinite(rect.height) ? rect.height : 0,
    },
    styles: {
      display: computed.display || null,
      position: computed.position || null,
      color: computed.color || null,
      backgroundColor,
      fontFamily: firstFont || null,
      fontSize: computed.fontSize || null,
      fontWeight: computed.fontWeight || null,
      lineHeight: computed.lineHeight || null,
      padding: computed.padding || null,
      margin: computed.margin || null,
      gap: computed.gap || null,
      borderRadius: computed.borderRadius || null,
    },
    ancestorDepth: depth,
    hasParent,
    pageUrl: "",
  };
})
