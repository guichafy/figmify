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

test("Skia tiles keep rotated layers and children of rotated frames across tile edges", async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.addInitScript(() => {
    const fill = (r, g, b) => [{ paintType: "SOLID", color: { r, g, b, a: 1 }, opacity: 1, visible: true }];
    const base = {
      docId: "tiles", nodeType: "RECTANGLE", name: "Item", visible: true, opacity: 1, x: 0, y: 0,
      width: 420, height: 24, strokes: [], effects: [], children: [], boundVariables: {}, variantProperties: {}, fills: [],
    };
    const screen = {
      ...base, id: "screen", nodeType: "FRAME", width: 520, height: 500, fills: fill(1, 1, 1), clipsContent: true,
      children: [
        ...Array.from({ length: 252 }, (_, i) => ({ ...base, id: "filler" + i, x: i, width: 1 })),
        { ...base, id: "red", x: 500, y: 50, rotation: 90, fills: fill(1, 0, 0) },
        { ...base, id: "parent", nodeType: "FRAME", x: 220, y: 50, rotation: 90,
          children: [{ ...base, id: "blue", fills: fill(0, 0, 1) }] },
      ],
    };
    window.prototypeDocument = {
      id: "tiles", name: "Rotação.fig", role: "screen", filePath: null, images: {}, components: [],
      variables: [], variableCollections: [], nodeCount: 257, pages: [
        { ...base, id: "page", nodeType: "CANVAS", width: 0, height: 0, children: [screen] },
      ],
    };
  });
  await page.goto(origin);
  await page.getByRole("button", { name: "Abrir projeto", exact: true }).click();
  await page.getByRole("button", { name: "Criar tela em branco" }).click();
  const canvas = page.getByRole("region", { name: /Canvas editor/ });
  const engine = canvas.getByTitle(/Alternar engine|alternar para DOM/);
  await engine.click();
  const clip = await canvas.locator('[data-fig-layer="screen"]').boundingBox();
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
