import { test, expect, origin, serveApp } from "./app.mjs";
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
