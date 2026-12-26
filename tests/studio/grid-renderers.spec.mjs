import { test, expect, origin, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (page, name) => page.getByRole("button", { name, exact: true });

// Matches the geometry in grid_geometry_and_native_anchors_survive_archive_edits.
// Both engines must consume those same computed boxes without applying a second layout.
function installGrid() {
  const fill = (r, g, b) => [{ paintType: "SOLID", color: { r, g, b, a: 1 }, opacity: 1, visible: true }];
  const base = {
    docId: "app", nodeType: "RECTANGLE", x: 0, y: 0, width: 400, height: 200, rotation: 0, opacity: 1, visible: true, cornerRadius: 0, cornerRadii: null,
    strokes: [], strokeWeight: 0, effects: [], children: [], boundVariables: {}, variantProperties: {}, autoLayout: null, text: null,
  };
  const screen = {
    ...base, id: "screen", nodeType: "FRAME", name: "Grade", fills: fill(1, 1, 1), clipsContent: true,
    autoLayout: { mode: "GRID", spacing: 0, paddingLeft: 0, paddingTop: 0, paddingRight: 0, paddingBottom: 0, primarySizing: "FIXED", counterSizing: "FIXED", primaryAlign: "MIN", counterAlign: "MIN", wrap: false },
    grid: { columns: [{ id: "2:1", kind: "FIXED", value: 80 }, { id: "2:2", kind: "FLEX", value: 1 }, { id: "2:3", kind: "FLEX", value: 2 }],
      rows: [{ id: "2:4", kind: "HUG", value: 1 }, { id: "2:5", kind: "FIXED", value: 60 }], columnGap: 10, rowGap: 7, columnSpan: 1, rowSpan: 1 },
    children: [
      { ...base, id: "a", name: "Início", width: 80, height: 33, fills: fill(1, 0, 0) },
      { ...base, id: "b", name: "Fim", x: 90, y: 40, width: 310, height: 60, fills: fill(0, 0, 1),
        grid: { rowAnchor: "2:5", columnAnchor: "2:2", columnSpan: 2, rowSpan: 1 } },
    ],
  };
  window.prototypeDocument = {
    id: "app", name: "Grade.fig", role: "screen", filePath: null, images: {}, components: [], variables: [], variableCollections: [],
    nodeCount: 4, pages: [{ ...base, id: "page", nodeType: "CANVAS", name: "Telas", fills: [], children: [screen] }],
  };
}

test("DOM/SVG and Skia agree on fixed, hug, fractional and spanning Grid boxes", async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.addInitScript(installGrid);
  await page.goto(origin);
  await button(page, "Abrir projeto").click();
  await button(page, "Criar tela em branco").click();
  const canvas = page.getByRole("region", { name: /Canvas editor/ });
  const engine = canvas.getByTitle(/Alternar engine|alternar para DOM/);
  await engine.click();
  const root = canvas.locator('[data-fig-layer="screen"]');
  const clip = await root.boundingBox();
  const pixels = async () => page.evaluate(async (png) => {
    const image = new Image();
    image.src = "data:image/png;base64," + png;
    await image.decode();
    const canvas = Object.assign(document.createElement("canvas"), { width: 400, height: 200 });
    const context = canvas.getContext("2d");
    context.drawImage(image, 0, 0, 400, 200);
    return [[40, 16], [85, 16], [40, 37], [85, 65], [94, 65], [210, 65], [380, 65], [280, 110]].map(([x, y]) =>
      [...context.getImageData(x, y, 1, 1).data].slice(0, 3).join(","));
  }, (await page.screenshot({ clip })).toString("base64"));
  const white = "255,255,255", blue = "0,0,255";
  const expected = ["255,0,0", white, white, white, blue, blue, blue, white];
  await expect.poll(pixels).toEqual(expected);
  await engine.click();
  await expect(root).toHaveCount(0);
  await expect.poll(pixels).toEqual(expected);
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});
