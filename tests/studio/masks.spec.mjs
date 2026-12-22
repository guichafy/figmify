import { test, expect } from "@playwright/test";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { installTauri } from "./tauri.mjs";

const origin = "http://localhost:1420";
const dist = fileURLToPath(new URL("../../dist/", import.meta.url));
const button = (container, name) => container.getByRole("button", { name, exact: true });

// Runs in the page. The mask covers the left half of a red box and of a picture above a blue box.
function installMask() {
  const solid = (r, g, b, a = 1) => [{ paintType: "SOLID", color: { r, g, b, a }, opacity: 1, visible: true }];
  const base = {
    docId: "masks", nodeType: "RECTANGLE", x: 0, y: 0, rotation: 0, opacity: 1, visible: true, cornerRadius: 0, cornerRadii: null,
    strokes: [], strokeWeight: 0, effects: [], children: [], boundVariables: {}, variantProperties: {}, autoLayout: null, text: null, fills: [],
  };
  const canvas = Object.assign(document.createElement("canvas"), { width: 8, height: 8 });
  const ctx = canvas.getContext("2d");
  ctx.fillStyle = "#0f0";
  ctx.fillRect(0, 0, 8, 8);
  const screen = {
    ...base, id: "screen", nodeType: "FRAME", name: "Tela", width: 400, height: 300, fills: solid(1, 1, 1), clipsContent: true,
    children: [
      { ...base, id: "blue", name: "Fundo", y: 200, width: 400, height: 100, fills: solid(0, 0, 1),
        interactions: [{ id: "1", trigger: "ON_CLICK", action: "NAVIGATE", destinationId: "next", transition: "INSTANT_TRANSITION", durationMs: 300, easing: "OUT_CUBIC" }] },
      { ...base, id: "mask", name: "Máscara", isMask: true, width: 200, height: 300, fills: solid(0, 0, 0, 0.5) },
      { ...base, id: "red", name: "Vermelho", width: 400, height: 100, fills: solid(1, 0, 0) },
      { ...base, id: "photo", name: "Foto", y: 100, width: 400, height: 100, fills: [{ paintType: "IMAGE", imageHash: "green", imageScaleMode: "FILL", opacity: 1, visible: true }] },
    ],
  };
  window.prototypeDocument = {
    id: "masks", name: "Máscaras.fig", role: "screen", filePath: null, images: { green: canvas.toDataURL() }, components: [], variables: [], variableCollections: [],
    nodeCount: 6, pages: [{ ...base, id: "page", nodeType: "CANVAS", name: "Telas", width: 0, height: 0,
      children: [screen, { ...base, id: "next", nodeType: "FRAME", name: "Próxima", x: 500, width: 400, height: 300, fills: solid(1, 1, 1) }] }],
  };
}

// Half of the color over white where the mask is, only the background where it is not.
const EXPECTED = [[100, 50, "255,128,128"], [300, 50, "255,255,255"], [100, 150, "128,255,128"], [300, 150, "255,255,255"], [100, 250, "0,0,255"], [300, 250, "0,0,255"]];

const readPixels = (page, base64, points) => page.evaluate(async ({ base64, points }) => {
  const image = new Image();
  image.src = `data:image/png;base64,${base64}`;
  await image.decode();
  const canvas = Object.assign(document.createElement("canvas"), { width: image.width, height: image.height });
  const ctx = canvas.getContext("2d");
  ctx.drawImage(image, 0, 0);
  return points.map(([x, y]) => [...ctx.getImageData(Math.round(x * image.width), Math.round(y * image.height), 1, 1).data].slice(0, 3)
    .map((value) => (Math.abs(value - 128) <= 2 ? 128 : value)).join(","));
}, { base64, points });
const points = EXPECTED.map(([x, y]) => [x / 400, y / 300]);
const colors = EXPECTED.map(([, , color]) => color);

test.beforeEach(async ({ page }) => {
  await page.route("**/*", (route) => {
    const url = new URL(route.request().url());
    if (url.origin !== origin) return route.abort();
    return route.fulfill({ path: join(dist, url.pathname === "/" ? "index.html" : url.pathname) });
  });
  await page.addInitScript(installTauri);
  await page.addInitScript(installMask);
  await page.goto(origin);
  await button(page, "Abrir projeto").click();
  await button(page, "Criar tela em branco").click();
});

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

test("both Canvas engines cut the layers above a mask", async ({ page }) => {
  const canvas = page.getByRole("region", { name: /Canvas editor/ });
  const engine = canvas.getByTitle(/Alternar engine|alternar para DOM/);
  await engine.click();
  const clip = await canvas.locator('[data-fig-layer="screen"]').boundingBox();
  const shown = async () => readPixels(page, (await page.screenshot({ clip })).toString("base64"), points);
  await expect.poll(shown).toEqual(colors);
  await engine.click();
  await expect(canvas.locator('[data-fig-layer="screen"]')).toHaveCount(0);
  await expect.poll(shown).toEqual(colors);
});

test("the exported PNG respects the mask", async ({ page }) => {
  await page.getByRole("tab", { name: "Design" }).click();
  await button(page, "PNG @2x").click();
  await expect.poll(() => page.evaluate(() => window.exportedAssets.length)).toBe(1);
  const payload = await page.evaluate(() => window.exportedAssets[0].payload);
  expect(await readPixels(page, payload, points)).toEqual(colors);
});

test("a masked group does not take the clicks of the layers below it", async ({ page }) => {
  await page.getByRole("tab", { name: "Protótipo" }).click();
  await button(page, "Reproduzir").click();
  const player = page.getByRole("dialog", { name: "Reprodução do protótipo" });
  await expect(button(player, "Fundo. Ir para Próxima")).toBeVisible();
  const box = await player.locator('[data-fig-layer="blue"]').boundingBox();
  await page.mouse.click(box.x + box.width / 4, box.y + box.height / 2);
  await expect(player.getByRole("heading", { name: "Próxima" })).toBeVisible();
});
