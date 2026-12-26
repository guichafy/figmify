import assert from "node:assert/strict";
import test from "node:test";
import { figmaSelection, hasMissingImages } from "../src/lib/figmaClipboard.ts";
import { imageDrawRect, textRunsByLine } from "../src/lib/figmaGeometry.ts";

const transfer = (html, text) => ({
  getData: (type) => (type === "text/html" ? html : text),
});
const selection = '<span data-buffer="<!--(figma)YWJj(/figma)-->"></span>';

test("copying a page uses its top-level nodes in order and the owning document", async () => {
  const { pageClipboardSelection } = await import("../src/lib/figmaClipboard.ts");
  const page = { id: "page", children: [
    { id: "pix", children: [{ id: "label" }] },
    { id: "dashboard", children: [] },
    { id: "playground", children: [] },
  ] };
  const doc = { id: "source", pages: [{ id: "other", children: [] }, page] };
  assert.deepEqual(pageClipboardSelection(doc, "page"), {
    docId: "source", nodeIds: ["pix", "dashboard", "playground"],
  });
  assert.equal(pageClipboardSelection(doc, "other"), null);
  assert.equal(pageClipboardSelection(doc, "missing"), null);
});

test("paste prefers Figma HTML, then checks the plain-text representation", () => {
  assert.equal(figmaSelection(transfer(selection, "Frame")), selection);
  assert.equal(figmaSelection(transfer("", selection)), selection);
  assert.equal(figmaSelection(transfer("<p>Frame</p>", selection)), selection);
});

test("ordinary paste and incomplete markers stay with the focused control", () => {
  assert.equal(figmaSelection(transfer("<p>Frame</p>", "Frame")), null);
  assert.equal(figmaSelection(transfer("", "<!--(figma)")), null);
  assert.equal(figmaSelection(null), null);
});

test("a local paste never reports a new copy from Figma", async () => {
  const { clipboardSource } = await import("../src/lib/figmaClipboard.ts");
  const scene = fileKey => `<!--(figmeta)${btoa(JSON.stringify({ fileKey, dataType: "scene" }))}(/figmeta)-->${selection}`;
  assert.equal(clipboardSource(scene("figmify-31e036fd")), "Figmify");
  assert.equal(clipboardSource(scene("a2G9zuJ0LdKq3iD1nqQpvf")), "Figma");
  assert.equal(clipboardSource(scene("unknown")), null);
  assert.equal(clipboardSource(selection), null);
  assert.equal(clipboardSource("<!--(figmeta)???(/figmeta)-->"), null);
});

test("a missing nested image is flagged until its matching asset is available", () => {
  const image = { fills: [{ imageHash: "avatar" }], strokes: [], children: [] };
  const pages = [{ children: [image], fills: [], strokes: [] }];
  assert.equal(hasMissingImages({ pages, images: { unrelated: "uri" } }), true);
  assert.equal(hasMissingImages({ pages, images: { avatar: "uri" } }), false);
});

test("image fills without a usable reference report missing data", () => {
  const pages = [{ children: [], fills: [{ paintType: "IMAGE", imageHash: null }], strokes: [] }];
  assert.equal(hasMissingImages({ pages, images: {} }), true);
});

test("the count leaves out the images that no file can supply, as the backend does", async () => {
  const { missingImageCount, unlinkedImageCount } = await import("../src/lib/figmaClipboard.ts");
  const pages = [{ children: [], fills: [{ paintType: "IMAGE", imageHash: null }, { paintType: "IMAGE", imageHash: "a" }], strokes: [] }];
  assert.deepEqual([missingImageCount({ pages, images: {} }), unlinkedImageCount({ pages, images: {} })], [1, 1]);
});

test("the recovery prompt counts each missing original once across layers and strokes", async () => {
  const { missingImageCount } = await import("../src/lib/figmaClipboard.ts");
  const paint = imageHash => ({ paintType: "IMAGE", imageHash });
  const pages = [{ children: [{ fills: [paint("a")], strokes: [paint("b")], children: [] }],
    fills: [paint("a"), paint("loaded")], strokes: [] }];
  assert.equal(missingImageCount({ pages, images: { loaded: "present" } }), 2);
  assert.equal(missingImageCount({ pages, images: { loaded: "present", b: "linked" } }), 1);
  const internalSets = [{ children: [], fills: [paint("b"), paint("variant")], strokes: [] }];
  assert.equal(missingImageCount({ pages, internalSets, images: { loaded: "present" } }), 3);
  assert.equal(missingImageCount({ pages, internalSets, images: {
    loaded: "present", a: "ok", b: "ok", variant: "ok",
  } }), 0);
});

test("a pasted landscape photo covers a square avatar without stretching", () => {
  assert.deepEqual(imageDrawRect(160, 96, 48, 48, "FILL"), [-16, 0, 80, 48]);
  assert.deepEqual(imageDrawRect(96, 160, 48, 48, "FILL"), [0, -16, 48, 80]);
  assert.deepEqual(imageDrawRect(80, 80, 38, 38, "FILL"), [0, 0, 38, 38]);
});

test("FIT keeps the entire photo centered in the pasted frame", () => {
  assert.deepEqual(imageDrawRect(160, 96, 50, 50, "FIT"), [0, 10, 50, 30]);
  assert.deepEqual(imageDrawRect(96, 160, 50, 50, "FIT"), [10, 0, 30, 50]);
});

test("pasted gradient stops follow the Figma transform on a non-square card", async () => {
  const { linearGradientLine } = await import("../src/lib/figmaGeometry.ts");
  const [x1, y1, x2, y2] = linearGradientLine(350, 152, [0.85, 0.5, 0, -0.5, 0.85, 0]);
  const dx = x2 - x1, dy = y2 - y1;
  const position = (x, y) => ((x - x1) * dx + (y - y1) * dy) / (dx * dx + dy * dy);
  assert.ok(Math.abs(position(350, 0) - 0.85) < 1e-6);
  assert.ok(Math.abs(position(0, 152) - 0.5) < 1e-6);
  assert.ok(position(350, 152) > 1);
  assert.deepEqual(linearGradientLine(200, 60, [2, 0, -0.5, 0, 1, 0]), [50, 0, 150, 0]);
  assert.deepEqual(linearGradientLine(200, 60, [0, 0, 0, 0, 0, 0]), [0, 0, 200, 60]);
});

test("the greeting keeps its styled runs across Unicode characters and line breaks", () => {
  const highlight = { start: 5, end: 9, fontWeight: 700 };
  const lines = textRunsByLine({ characters: "Olá, 💡A\nBC", styledSegments: [highlight] });
  assert.deepEqual(lines, [
    [{ text: "Olá, " }, { text: "💡A", style: highlight }],
    [{ text: "B", style: highlight }, { text: "C" }],
  ]);
});

test("a text breaks inside its box and never squeezes the letters", async (t) => {
  const { createServer } = await import("vite");
  const vite = await createServer({
    configFile: false, server: { middlewareMode: true, hmr: false, watch: null },
    optimizeDeps: { noDiscovery: true }, appType: "custom",
  });
  t.after(() => vite.close());
  const { layoutText } = await vite.ssrLoadModule("/src/lib/textLayout.ts");
  const { exportNodeToSvg } = await vite.ssrLoadModule("/src/canvas/exporter.ts");
  // Each character is 10 px wide, or 20 px in bold.
  const measure = (text, font) => Array.from(text).length * (font.startsWith("700") ? 20 : 10);
  const base = { fontFamily: "Inter", fontWeight: 400, fontSize: 10, lineHeight: 12, textAlign: "LEFT", letterSpacing: null };
  const lines = (characters, width, extra) => layoutText({ ...base, characters, ...extra }, width, measure)
    .map((line) => line.runs.map((run) => run.text).join(""));
  assert.deepEqual(lines("uma frase curta", 100), ["uma frase ", "curta"]);
  assert.deepEqual(lines("uma frase curta", 100, { autoWidth: true }), ["uma frase curta"]);
  assert.deepEqual(lines("um\n\ndois tres", 50), ["um", "", "dois ", "tres"]);
  assert.deepEqual(lines("abcdefghij k", 40), ["abcd", "efgh", "ij k"]);
  assert.deepEqual(lines("bem-vindo 10-20", 60), ["bem-", "vindo ", "10-20"]);
  assert.deepEqual(lines("aaaa bbbb", 90, { letterSpacing: 2 }), ["aaaa ", "bbbb"]);
  const styled = layoutText({ ...base, characters: "ab cd ef", styledSegments: [{ start: 3, end: 5, fontWeight: 700 }] }, 70, measure);
  assert.deepEqual(styled.map((line) => line.runs.map((run) => [run.text, run.width])), [[["ab ", 30], ["cd", 40], [" ", 10]], [["ef", 20]]]);
  assert.equal(styled[0].width, 70);
  const svg = exportNodeToSvg({ id: "1", name: "T", nodeType: "TEXT", visible: true, x: 0, y: 0, width: 100, height: 24, opacity: 1,
    fills: [], strokes: [], children: [], text: { ...base, characters: "uma frase curta" } }, undefined, measure);
  assert.match(svg, />uma frase <\/tspan><tspan x="0" y="21\.6">curta</);
});

test("a pasted frame renders consistently in the canvas and SVG export", async (t) => {
  const { createServer } = await import("vite");
  const vite = await createServer({
    configFile: false, server: { middlewareMode: true, hmr: false, watch: null },
    optimizeDeps: { noDiscovery: true }, appType: "custom",
  });
  try {
    const { exportNodeToSvg } = await vite.ssrLoadModule("/src/canvas/exporter.ts");
    const photo = "data:image/png;base64,iVBORw0KGgo=";
    const avatar = {
      id: "1:42", name: "Avatar", nodeType: "ELLIPSE", visible: true,
      width: 38, height: 38, opacity: 1, children: [], strokes: [],
      fills: [{ visible: true, paintType: "IMAGE", imageHash: "photo", opacity: 0.625 }],
    };
    await t.test("the avatar uses its image as the elliptical fill", () => {
      const svg = exportNodeToSvg(avatar, { photo });
      assert.ok(svg.includes(photo));
      assert.match(svg, /<image [^>]*opacity="0.625"/);
      assert.match(svg, /<ellipse [^>]*fill="url\(#.+?\)"/);
    });
    await t.test("the baseline matches the editable text in the clipboard payload", async () => {
      const { drawText2D } = await vite.ssrLoadModule("/src/canvas/SkiaCanvasRenderer.tsx");
      const title = {
        ...avatar, nodeType: "TEXT", fills: [], width: 350, height: 20,
        text: { characters: "Últimas\nAções", fontFamily: "Inter", fontWeight: 600, fontSize: 12, lineHeight: 18 },
      };
      const baselines = [];
      const ctx = { measureText: () => ({ width: 35 }), fillText: (_, x, y) => baselines.push(y) };
      drawText2D(ctx, title, title.width);
      assert.equal(ctx.textBaseline, "alphabetic");
      assert.deepEqual(baselines.map(y => y.toFixed(2)), ["13.32", "31.32"]);
      const svg = exportNodeToSvg(title);
      for (const y of baselines) assert.ok(svg.includes(`y="${y}"`));
    });
    const stops = [0, 1].map(position => ({ position, color: { r: position, g: 0, b: 0, a: 1 } }));
    const card = (id, gradientTransform) => ({
      ...avatar, id, nodeType: "RECTANGLE", width: 200, height: 60, x: 0, y: 0,
      fills: [{ visible: true, paintType: "GRADIENT_LINEAR", opacity: 1, gradientTransform, gradientStops: stops }],
    });
    await t.test("rotated children use the translated Figma origin and keep screen blending", () => {
      const svg = exportNodeToSvg({
        ...avatar, nodeType: "FRAME", fills: [],
        children: [{ ...card("rotated"), x: 420, y: 130, rotation: 12, blendMode: "SCREEN" }],
      });
      assert.match(svg, /translate\(420 130\) rotate\(12\)/);
      assert.match(svg, /mix-blend-mode:screen/);
    });
    await t.test("the angular wheel starts on the positive x axis in both renderers", async () => {
      const { drawShape2D } = await vite.ssrLoadModule("/src/canvas/SkiaCanvasRenderer.tsx");
      const { paintToCssBackground } = await vite.ssrLoadModule("/src/canvas/DomSvgRenderer.tsx");
      const fills = [{ visible: true, paintType: "GRADIENT_ANGULAR", opacity: 1, gradientStops: stops }];
      const calls = [];
      drawShape2D({
        beginPath() {}, ellipse() {}, fill() {}, save() {}, restore() {},
        createConicGradient(...args) { calls.push(args); return { addColorStop() {} }; },
      }, { ...avatar, effects: [], fills }, 160, 160);
      assert.deepEqual(calls, [[0, 80, 80]]);
      assert.match(paintToCssBackground(fills[0], 160, 160).backgroundImage, /^conic-gradient\(from 90deg/);
    });
    await t.test("an empty detached field does not print its layer name as content", () => {
      const svg = exportNodeToSvg({ ...avatar, nodeType: "INSTANCE", name: "LaranjaInput", fills: [] });
      assert.doesNotMatch(svg, />LaranjaInput<\/text>/);
    });
    await t.test("the open trend line preserves rounded caps and joins", () => {
      const svg = exportNodeToSvg({
        ...avatar, nodeType: "VECTOR", fills: [], strokeWeight: 3,
        strokes: [{ visible: true, paintType: "SOLID", opacity: 1, color: stops[0].color }],
        vectorPaths: [{ data: "M 0 10 L 20 5 L 30 10", isStroke: true,
          windingRule: "nonzero", strokeCap: "ROUND", strokeJoin: "ROUND" }],
      });
      assert.match(svg, /stroke-linecap="round"/);
      assert.match(svg, /stroke-linejoin="round"/);
    });
    await t.test("rings, slices and open arcs have the same outline in every renderer", async () => {
      const { drawShape2D } = await vite.ssrLoadModule("/src/canvas/SkiaCanvasRenderer.tsx");
      const { DomSvgRenderer } = await vite.ssrLoadModule("/src/canvas/DomSvgRenderer.tsx");
      const { createElement } = await import("react");
      const { renderToStaticMarkup } = await import("react-dom/server");
      const color = { r: 0, g: 1, b: 0, a: 1 };
      const traced = [];
      globalThis.Path2D = class { constructor(data) { traced.push(data); } };
      const ctx = { save() {}, restore() {}, fill(_, rule) { assert.equal(rule, "evenodd"); }, stroke() {} };
      const arcs = {
        ring: [{ start: 0, end: Math.PI * 2, innerRadius: 0.8 }, /^M 100\.000 50\.000 .* Z M 90\.000 50\.000 .* Z$/],
        slice: [{ start: 0, end: Math.PI / 2, innerRadius: 0 }, /^M 100\.000 50\.000 .* 50\.000 100\.000 L 50\.000 50\.000 Z$/],
        open: [{ start: Math.PI, end: Math.PI * 1.5, innerRadius: 0.5 }, /^M 0\.000 50\.000 .* 50\.000 0\.000 L 50\.000 25\.000 .* 25\.000 50\.000 Z$/],
      };
      for (const [name, [arc, outline]] of Object.entries(arcs)) {
        const node = { ...avatar, name, arc, x: 0, y: 0, width: 100, height: 100, effects: [],
          fills: [{ visible: true, paintType: "SOLID", opacity: 1, color }] };
        const svg = exportNodeToSvg(node);
        const [, path] = /<path d="([^"]+)" fill-rule="evenodd" fill="rgba\(0, 255, 0, 1\)"/.exec(svg);
        assert.match(path, outline, name);
        assert.doesNotMatch(svg, /<ellipse/);
        drawShape2D(ctx, node, 100, 100);
        assert.equal(traced.at(-1), path);
        const dom = renderToStaticMarkup(createElement(DomSvgRenderer, { rootFrame: node, pan: { x: 0, y: 0 }, zoom: 1, optimisticRect: null, editingTextNodeId: null }));
        assert.ok(dom.includes(`d="${path}"`), name);
      }
    });
    await t.test("a mirrored layer stays inside its box in every renderer", async () => {
      const { buildFrameGeometryIndex, localPosition } = await vite.ssrLoadModule("/src/lib/figmaGeometry.ts");
      const { DomSvgRenderer } = await vite.ssrLoadModule("/src/canvas/DomSvgRenderer.tsx");
      const { createElement } = await import("react");
      const { renderToStaticMarkup } = await import("react-dom/server");
      const box = (id, x, y, width, height, extra = {}) => ({ ...avatar, id, name: id, x, y, width, height, fills: [], effects: [], children: [], ...extra });
      const group = box("group", 100, 50, 200, 100, { mirror: "HORIZONTAL", children: [box("start", 10, 20, 30, 40)] });
      const screen = box("screen", 0, 0, 400, 300, { children: [group, box("turned", 0, 200, 60, 40, { mirror: "VERTICAL", rotation: 30 })] });

      const svg = exportNodeToSvg(screen);
      assert.match(svg, /translate\(100 50\) translate\(200 0\) scale\(-1 1\)/);
      assert.match(svg, /translate\(0 200\) rotate\(30\) translate\(0 40\) scale\(1 -1\)/);
      const dom = renderToStaticMarkup(createElement(DomSvgRenderer, { rootFrame: screen, pan: { x: 0, y: 0 }, zoom: 1, optimisticRect: null, editingTextNodeId: null }));
      assert.match(dom, /transform:translate\(200px, 0px\) scale\(-1, 1\)/);
      assert.match(dom, /transform:rotate\(30deg\) translate\(0px, 40px\) scale\(1, -1\)/);
      // The exported layer itself keeps its flip.
      assert.match(exportNodeToSvg(group), /transform="translate\(200 0\) scale\(-1 1\)"/);

      // On the screen, the child that starts at the left is at the right end.
      const { boundsById } = buildFrameGeometryIndex(screen);
      const child = boundsById.get("start");
      assert.deepEqual([child.x, child.y], [260, 70]);
      const container = boundsById.get("group");
      assert.deepEqual(localPosition(container, child.x, child.y, child.width, child.height), { x: 10, y: 20 });
      assert.deepEqual(localPosition(container, child.x + 5, child.y + 5, child.width, child.height), { x: 5, y: 25 });
      assert.deepEqual(localPosition(boundsById.get("screen"), 105, 50, 200, 100), { x: 105, y: 50 });
    });
    await t.test("matching colors with different transforms keep distinct gradients", async () => {
      const cards = exportNodeToSvg({
        ...avatar, fills: [], nodeType: "FRAME",
        children: [card("a", [1, 0, 0, 0, 1, 0]), card("b", [0, 1, 0, -1, 0, 1])],
      });
      assert.equal(cards.match(/<linearGradient /g)?.length, 2);
      assert.match(cards, /x2="200" y2="0"/);
      assert.match(cards, /x2="0" y2="60"/);
      const { paintToCssBackground } = await vite.ssrLoadModule("/src/canvas/DomSvgRenderer.tsx");
      const css = paintToCssBackground(card("c", [2, 0, -0.5, 0, 1, 0]).fills[0], 200, 60);
      assert.match(css.backgroundImage, /90deg.*25\.000%.*75\.000%/);
    });
    await t.test("a mask cuts the layers above it, is not drawn and leaves the ones below alone", async () => {
      const layer = (id, fields) => ({ ...card(id), effects: [], ...fields });
      const group = layer("group", { nodeType: "FRAME", fills: [], children: [
        layer("below"), layer("mask", { isMask: true, x: 30, y: 10 }), layer("above"),
      ] });
      const svg = exportNodeToSvg(group);
      const [, id, mask] = /<mask id="([^"]+)"[^>]*>(.*?)<\/mask>/.exec(svg);
      assert.match(mask, /data-id="mask"/);
      const body = svg.slice(svg.indexOf("</defs>"));
      assert.doesNotMatch(body, /data-id="mask"/);
      assert.ok(body.indexOf('data-id="below"') < body.indexOf(`mask="url(#${id})"`));
      assert.ok(body.indexOf(`mask="url(#${id})"`) < body.indexOf('data-id="above"'));
      const hidden = exportNodeToSvg({ ...group, children: group.children.map((item) => ({ ...item, visible: item.id !== "mask" })) });
      assert.doesNotMatch(hidden, /<mask/);
    });
  } finally {
    await vite.close();
  }
});
