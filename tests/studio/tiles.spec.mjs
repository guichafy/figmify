import { test, expect, origin, readPixels, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

function scene() {
  const base = {
    docId: "tiles", nodeType: "RECTANGLE", name: "Item", visible: true, opacity: 1, x: 0, y: 0,
    width: 16, height: 16, strokes: [], effects: [], children: [], boundVariables: {}, variantProperties: {},
    fills: [{ paintType: "SOLID", color: { r: 0, g: 1, b: 0, a: 1 }, opacity: 1, visible: true }],
  };
  const screen = {
    ...base, id: "screen", nodeType: "FRAME", width: 2000, height: 2000, fills: [],
    children: Array.from({ length: 100 }, (_, row) => ({
      ...base, id: "row" + row, y: row * 20, width: 2000, nodeType: "FRAME", fills: [],
      children: Array.from({ length: 100 }, (_, col) => ({ ...base, id: row + "-" + col, x: col * 20 })),
    })),
  };
  window.prototypeDocument = {
    id: "tiles", name: "Grade.fig", role: "screen", filePath: null, images: {}, components: [],
    variables: [], variableCollections: [], nodeCount: 10102, pages: [
      { ...base, id: "page", nodeType: "CANVAS", width: 0, height: 0, children: [screen] },
    ],
  };
}

const rgb = (r, g, b) => ({ r, g, b, a: 1 });
const fill = (r, g, b) => [{ paintType: "SOLID", color: rgb(r, g, b), opacity: 1, visible: true }];

async function openTiledFrame(page, width, height, layers) {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.addInitScript(({ width, height, layers, background }) => {
    const base = {
      docId: "tiles", nodeType: "RECTANGLE", name: "Item", visible: true, opacity: 1, x: 0, y: 0,
      width: 1, height: 1, strokes: [], effects: [], children: [], boundVariables: {}, variantProperties: {}, fills: [],
    };
    let remaining = 255;
    const layer = (item) => {
      remaining--;
      return { ...base, ...item, children: (item.children ?? []).map(layer) };
    };
    const children = layers.map(layer);
    const screen = {
      ...base, id: "screen", nodeType: "FRAME", width, height, fills: background, clipsContent: true,
      children: [...children, ...Array.from({ length: remaining }, (_, i) => ({ ...base, id: "filler" + i, x: i }))],
    };
    window.prototypeDocument = {
      id: "tiles", name: "Rotação.fig", role: "screen", filePath: null, images: {}, components: [],
      variables: [], variableCollections: [], nodeCount: 257, pages: [
        { ...base, id: "page", nodeType: "CANVAS", width: 0, height: 0, children: [screen] },
      ],
    };
  }, { width, height, layers, background: fill(1, 1, 1) });
  await page.goto(origin);
  await page.getByRole("button", { name: "Abrir projeto", exact: true }).click();
  await page.getByRole("button", { name: "Criar tela em branco" }).click();
  const canvas = page.getByRole("region", { name: /Canvas editor/ });
  const engine = canvas.getByTitle(/Alternar engine|alternar para DOM/);
  await engine.click();
  return { canvas, engine, root: canvas.locator('[data-fig-layer="screen"]') };
}

test("Skia tiles keep rotated layers and children of rotated frames across tile edges", async ({ page }) => {
  const bar = { width: 420, height: 24 };
  const { canvas, engine, root } = await openTiledFrame(page, 520, 500, [
    { ...bar, id: "red", x: 500, y: 50, rotation: 90, fills: fill(1, 0, 0) },
    { ...bar, id: "parent", nodeType: "FRAME", x: 220, y: 50, rotation: 90,
      children: [{ ...bar, id: "blue", fills: fill(0, 0, 1) }] },
  ]);
  const clip = await root.boundingBox();
  const points = [488, 208].flatMap((x) => [150, 250, 265, 350, 450].map((y) => [x / 520, y / 500]));
  const pixels = async () => readPixels(page, (await page.screenshot({ clip })).toString("base64"), points);
  const expected = [...Array(5).fill("255,0,0"), ...Array(5).fill("0,0,255")];
  await expect.poll(pixels).toEqual(expected);
  await engine.click();
  await expect(canvas.locator("canvas[data-tiles]")).toHaveAttribute("data-tile-state", "ready", { timeout: 15000 });
  await expect.poll(pixels).toEqual(expected);
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

test("Skia keeps shadows and thick strokes whose layers fall outside the tile margin", async ({ page }) => {
  const bar = { width: 160, height: 24, fills: fill(0, 0, 0) };
  const shadow = (offsetX, offsetY, color) => [{ effectType: "DROP_SHADOW", visible: true, radius: 0, spread: 0, offsetX, offsetY, color }];
  const { canvas, engine, root } = await openTiledFrame(page, 860, 460, [
    { id: "stroke", x: 396, y: 125, width: 24, height: 200, strokeWeight: 260, strokes: fill(0, 1, 0) },
    { ...bar, id: "red", x: 420, y: 50, rotation: 90, effects: shadow(0, -140, rgb(1, 0, 0)) },
    { ...bar, id: "parent", nodeType: "FRAME", x: 420, y: 245, rotation: 90,
      children: [{ ...bar, id: "blue", effects: shadow(0, -140, rgb(0, 0, 1)) }] },
    { ...bar, id: "upright", x: 396, y: 214, width: 24, effects: shadow(140, 0, rgb(1, 0, 1)) },
  ]);
  await page.keyboard.press("Shift+0");
  await expect.poll(async () => (await root.boundingBox())?.width).toBe(860);
  const clip = await root.boundingBox();
  await engine.click();
  await expect(canvas.locator("canvas[data-tiles]")).toHaveAttribute("data-tile-state", "ready", { timeout: 15000 });
  const points = [[548, 130], [548, 320], [548, 226], [525, 180]].map(([x, y]) => [x / 860, y / 460]);
  const pixels = async () => readPixels(page, (await page.screenshot({ clip })).toString("base64"), points);
  await expect.poll(pixels).toEqual(["255,0,0", "0,0,255", "255,0,255", "0,255,0"]);
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

test("tiles pan and zoom a 10k scene without re-rasterizing during the gesture", async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.addInitScript(scene);
  await page.goto(origin);
  await page.getByRole("button", { name: "Abrir projeto", exact: true }).click();
  await page.getByRole("button", { name: "Criar tela em branco" }).click();
  const canvas = page.locator("canvas[data-tiles]");
  await expect(canvas).toHaveAttribute("data-tile-state", "ready", { timeout: 15000 });
  const results = await canvas.evaluate(async (element) => {
    const frame = () => new Promise((done) => requestAnimationFrame(done));
    const bounds = element.getBoundingClientRect();
    const timings = [];
    const states = [];
    for (let i = 0; i < 40; i++) {
      const now = performance.now();
      element.dispatchEvent(new WheelEvent("wheel", { bubbles: true, cancelable: true, ctrlKey: i >= 10,
        clientX: bounds.left + 150, clientY: bounds.top + 180, deltaX: 3, deltaY: i >= 10 ? -2 : 2 }));
      await frame();
      timings.push(performance.now() - now);
      states.push([element.dataset.tileState, Number(element.dataset.rasterized)]);
    }
    timings.sort((a, b) => a - b);
    return { medianMs: timings[20], p95Ms: timings[37], states, cached: Number(element.dataset.tiles) };
  });
  expect(results.states.some(([state]) => state === "zoom")).toBe(true);
  expect(results.states.every(([state, raster]) => state !== "zoom" || raster === 0)).toBe(true);
  expect(results.cached).toBeLessThanOrEqual(192);
  await expect(canvas).toHaveAttribute("data-tile-state", "ready", { timeout: 15000 });
  console.log(`Skia 10k: median ${results.medianMs.toFixed(1)} ms, p95 ${results.p95Ms.toFixed(1)} ms, ${results.cached} tiles`);
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});
