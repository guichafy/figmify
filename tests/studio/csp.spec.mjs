import { test, expect, origin, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const pixel = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+jRZkAAAAASUVORK5CYII=";

function installDocument() {
  const frame = {
    docId: "a", id: "1:1", nodeType: "FRAME", name: "Checkout", width: 400, height: 300, x: 0, y: 0, rotation: 0,
    opacity: 1, visible: true, fills: [], strokes: [], effects: [], children: [], boundVariables: {}, variantProperties: {},
  };
  window.projectDocuments = {
    documents: [{
      id: "a", name: "Telas.fig", filePath: "/projects/Loja/Telas.fig", role: "screen", images: {}, components: {},
      variableCollections: [], variables: [], nodeCount: 2,
      pages: [{ ...frame, id: "1:0", nodeType: "CANVAS", name: "Telas", children: [frame] }],
    }],
    hiapp: {},
  };
}

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.addInitScript(installDocument);
});

test("refuses script injected into the page", async ({ page, violations }) => {
  await page.goto(origin);
  const ran = await page.evaluate(() => {
    const script = document.createElement("script");
    script.textContent = "window.injected = true";
    document.body.append(script);
    return Boolean(window.injected);
  });
  expect(ran).toBe(false);
  await expect.poll(() => violations.length).toBe(1);
  violations.length = 0;
});

test("draws the Canvas with CanvasKit", async ({ page }) => {
  await page.goto(origin);
  await page.getByRole("button", { name: "Abrir projeto", exact: true }).click();
  // A blocked WebAssembly module only downgrades the renderer, so ask which one drew.
  await expect(page.getByTitle(/Engine: skia-webgl/)).toBeAttached({ timeout: 15000 });
});

test("shows previews, embedded images and a local Vite app", async ({ page }) => {
  await page.goto(origin);
  await page.route("http://localhost:6006/**", (route) =>
    route.fulfill({ contentType: "text/html; charset=utf-8", body: "<p>Aplicação carregada</p>" }));
  await page.evaluate((image) => {
    const add = (tag, attributes) => document.body.appendChild(Object.assign(document.createElement(tag), attributes));
    // The same shape as the Code preview: a sandboxed document with inline styles and data URIs.
    add("iframe", { title: "preview", srcdoc: `<style>p{color:rgb(1, 2, 3)}</style><p style="margin-left:7px">Prévia</p><img src="${image}">` })
      .setAttribute("sandbox", "");
    add("iframe", { title: "app", src: "http://localhost:6006/" });
    add("img", { id: "data", src: image });
    add("img", { id: "blob", src: URL.createObjectURL(new Blob([Uint8Array.from(atob(image.split(",")[1]), (c) => c.charCodeAt(0))], { type: "image/png" })) });
  }, pixel);
  const preview = page.frameLocator('iframe[title="preview"]');
  await expect(preview.locator("p")).toHaveCSS("color", "rgb(1, 2, 3)");
  await expect(preview.locator("p")).toHaveCSS("margin-left", "7px");
  await expect(page.frameLocator('iframe[title="app"]').getByText("Aplicação carregada")).toBeVisible();
  for (const id of ["#data", "#blob"]) await expect.poll(() => page.locator(id).evaluate((i) => i.naturalWidth)).toBeGreaterThan(0);
});
