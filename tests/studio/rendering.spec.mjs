import { test, expect, origin, readPixels, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (container, name) => container.getByRole("button", { name, exact: true });

// Runs in the page. Each cell of 100x100 has one case that the engines must draw alike.
function installCases() {
  const solid = (r, g, b, opacity = 1) => ({ paintType: "SOLID", color: { r, g, b, a: 1 }, opacity, visible: true });
  const gradient = (r, g, b, opacity) => ({ paintType: "GRADIENT_LINEAR", opacity, visible: true, gradientTransform: [1, 0, 0, 0, 1, 0],
    gradientStops: [0, 1].map((position) => ({ position, color: { r, g, b, a: 1 } })) });
  const photo = { paintType: "IMAGE", imageHash: "green", imageScaleMode: "FILL", opacity: 1, visible: true };
  const base = {
    docId: "cases", nodeType: "RECTANGLE", x: 0, y: 0, width: 100, height: 100, rotation: 0, opacity: 1, visible: true, cornerRadius: 0, cornerRadii: null,
    strokes: [], strokeWeight: 0, effects: [], children: [], boundVariables: {}, variantProperties: {}, autoLayout: null, text: null, fills: [],
  };
  const layer = (id, x, y, fields) => ({ ...base, id, name: id, x, y, ...fields });
  const canvas = Object.assign(document.createElement("canvas"), { width: 8, height: 8 });
  const ctx = canvas.getContext("2d");
  ctx.fillStyle = "#0f0";
  ctx.fillRect(0, 0, 8, 8);
  const text = { characters: "\u2588\u2588\u2588\u2588", fontFamily: "Inter", fontWeight: 400, fontSize: 60, lineHeight: 60, letterSpacing: 0, textAlign: "LEFT", styledSegments: [] };
  const screen = layer("screen", 0, 0, { nodeType: "FRAME", width: 400, height: 300, fills: [solid(1, 1, 1)], clipsContent: true, children: [
    layer("two colors", 0, 0, { fills: [solid(1, 0, 0), solid(0, 0, 1, 0.5)] }),
    layer("color and gradient", 100, 0, { fills: [solid(0, 0, 1), gradient(0, 1, 0, 0.5)] }),
    layer("photo and color", 200, 0, { fills: [photo, solid(1, 0, 0, 0.5)] }),
    layer("faded group", 300, 0, { nodeType: "FRAME", opacity: 0.5, children: [layer("inside", 0, 0, { fills: [solid(1, 0, 0)] })] }),
    layer("photo below", 0, 100, { fills: [photo] }),
    layer("card above", 0, 100, { width: 50, fills: [solid(1, 0, 0)] }),
    layer("text below", 100, 100, { nodeType: "TEXT", fills: [solid(0, 0, 0)], text }),
    layer("shape above", 100, 100, { fills: [solid(1, 1, 0)] }),
    layer("flipped", 200, 100, { nodeType: "FRAME", mirror: "HORIZONTAL", fills: [solid(0, 0, 1)], children: [
      layer("start", 0, 0, { width: 50, fills: [solid(1, 0, 0)] }),
    ] }),
    layer("ring", 300, 100, { nodeType: "ELLIPSE", fills: [solid(0, 0, 1)], arc: { start: 0, end: Math.PI, innerRadius: 0.5 } }),
    layer("two colors in a text", 0, 200, { nodeType: "TEXT", fills: [solid(1, 0, 0), solid(0, 0, 1, 0.5)], text }),
    layer("gradient in a text", 200, 200, { nodeType: "TEXT", fills: [solid(0, 0, 1), gradient(0, 1, 0, 0.5)], text }),
  ] });
  window.prototypeDocument = {
    id: "cases", name: "Casos.fig", role: "screen", filePath: null, images: { green: canvas.toDataURL() }, components: [], variables: [], variableCollections: [],
    nodeCount: 15, pages: [{ ...base, id: "page", nodeType: "CANVAS", name: "Telas", width: 0, height: 0, children: [screen] }],
  };
}

const EXPECTED = {
  "two colors": [50, 50, "128,0,128"],
  "color and gradient": [150, 50, "0,128,128"],
  "photo and color": [250, 50, "128,128,0"],
  "a group with opacity": [350, 50, "255,128,128"],
  "a card above a photo": [25, 150, "255,0,0"],
  "the photo beside the card": [75, 150, "0,255,0"],
  "a shape above a text": [130, 130, "255,255,0"],
  "the end of a mirrored frame": [275, 150, "255,0,0"],
  "the start of a mirrored frame": [225, 150, "0,0,255"],
  "the band of a half ring": [350, 187, "0,0,255"],
  "the hole of a half ring": [350, 160, "255,255,255"],
  "the open side of a half ring": [350, 112, "255,255,255"],
  "two colors in a text": [30, 230, "128,0,128"],
  "a gradient in a text": [230, 230, "0,128,128"],
};
const names = Object.keys(EXPECTED);
const points = names.map((name) => [EXPECTED[name][0] / 400, EXPECTED[name][1] / 300]);
const colors = Object.fromEntries(names.map((name) => [name, EXPECTED[name][2]]));
const read = async (page, base64, type) => {
  const found = await readPixels(page, base64, points, type);
  return Object.fromEntries(names.map((name, i) => [name, found[i]]));
};

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.addInitScript(installCases);
  await page.goto(origin);
  await button(page, "Abrir projeto").click();
  await button(page, "Criar tela em branco").click();
});

test("the Canvas engines and the exports draw paints, arcs and flips alike", async ({ page }) => {
  const canvas = page.getByRole("region", { name: /Canvas editor/ });
  const engine = canvas.getByTitle(/Alternar engine|alternar para DOM/);
  await engine.click();
  const clip = await canvas.locator('[data-fig-layer="screen"]').boundingBox();
  const shown = async () => read(page, (await page.screenshot({ clip })).toString("base64"));
  await expect.poll(shown, { message: "DOM" }).toEqual(colors);
  await engine.click();
  await expect(canvas.locator('[data-fig-layer="screen"]')).toHaveCount(0);
  await expect.poll(shown, { message: "Skia" }).toEqual(colors);
  // Without Skia, the second canvas would draw the shapes too.
  const shapesInTextLayer = await canvas.locator("canvas").nth(1).evaluate((element, box) => {
    const area = element.getBoundingClientRect(), scale = element.width / area.width;
    const at = (value, start) => Math.round((value - start) * scale);
    return element.getContext("2d").getImageData(at(box.x + box.width * 0.125, area.x), at(box.y + box.height / 6, area.y), 1, 1).data[3];
  }, clip);
  expect(shapesInTextLayer).toBe(0);

  await button(page, "PNG @2x").click();
  await expect.poll(() => page.evaluate(() => window.exportedAssets.length)).toBe(1);
  expect(await read(page, await page.evaluate(() => window.exportedAssets[0].payload))).toEqual(colors);
  await button(page, "SVG").click();
  await expect.poll(() => page.evaluate(() => window.exportedAssets.length)).toBe(2);
  const svg = await page.evaluate(() => window.exportedAssets[1].payload);
  expect(await read(page, svg.startsWith("<") ? Buffer.from(svg).toString("base64") : svg, "image/svg+xml")).toEqual(colors);
});
