import { test, expect } from "@playwright/test";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { installTauri } from "./tauri.mjs";

const origin = "http://localhost:1420";
const dist = fileURLToPath(new URL("../../dist/", import.meta.url));
const button = (container, name) => container.getByRole("button", { name, exact: true });

// Runs in the page. Two files of the project: the first one has unsaved changes.
function installDocuments() {
  const frame = (docId) => ({
    docId, id: "1:1", nodeType: "FRAME", name: "Checkout", width: 400, height: 300, x: 0, y: 0, rotation: 0,
    opacity: 1, visible: true, fills: [], strokes: [], effects: [], children: [], boundVariables: {}, variantProperties: {},
  });
  const file = (id, name, filePath) => ({
    id, name, filePath, role: "screen", images: {}, components: {}, variableCollections: [], variables: [], nodeCount: 2,
    pages: [{ ...frame(id), id: "1:0", nodeType: "CANVAS", name: "Telas", children: [frame(id)] }],
  });
  window.projectDocuments = {
    documents: [file("a", "Editado.fig", "/projects/Loja/Editado.fig"), file("b", "Salvo.fig", "/projects/Loja/Salvo.fig")],
    history: { a: { dirty: true }, b: { dirty: false } },
  };
}

test.beforeEach(async ({ page }) => {
  await page.route("**/*", (route) => {
    const url = new URL(route.request().url());
    if (url.origin !== origin) return route.abort();
    return route.fulfill({ path: join(dist, url.pathname === "/" ? "index.html" : url.pathname) });
  });
  await page.addInitScript(installTauri);
});

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

async function openProject(page, { unsaved = true } = {}) {
  if (unsaved) await page.addInitScript(installDocuments);
  await page.goto(origin);
  await button(page, "Abrir projeto").click();
}

const closeWindow = (page) => page.evaluate(() => window.requestClose());
const answer = (page, accept) => page.evaluate((value) => { window.confirmAnswer = value; }, accept);
const asked = (page) => page.evaluate(() => window.confirmRequests);
const destroyed = (page) => page.evaluate(() => window.windowDestroyed);
const removed = (page) => page.evaluate(() => window.removedDocuments);
const opened = (page) => page.evaluate(() => window.openedFiles);

test("closing the window with unsaved files asks first", async ({ page }) => {
  await openProject(page);
  await expect(button(page, "Remover documento Editado.fig")).toBeVisible();

  await answer(page, false);
  await closeWindow(page);
  expect(await destroyed(page)).toBe(false);
  expect((await asked(page))[0].message).toContain("Editado.fig");
  expect((await asked(page))[0].message).not.toContain("Salvo.fig");

  await answer(page, true);
  await closeWindow(page);
  expect(await destroyed(page)).toBe(true);
});

test("closing the window with nothing to lose does not ask", async ({ page }) => {
  await openProject(page, { unsaved: false });
  await closeWindow(page);
  expect(await destroyed(page)).toBe(true);
  expect(await asked(page)).toEqual([]);
});

test("removing a file with unsaved changes asks first", async ({ page }) => {
  await openProject(page);
  await answer(page, false);
  await button(page, "Remover documento Editado.fig").click();
  await expect.poll(async () => (await asked(page)).length).toBe(1);
  expect(await removed(page)).toEqual([]);

  await answer(page, true);
  await button(page, "Remover documento Editado.fig").click();
  await expect.poll(() => removed(page)).toEqual(["a"]);
});

test("removing a saved file does not ask", async ({ page }) => {
  await openProject(page);
  await button(page, "Remover documento Salvo.fig").click();
  await expect.poll(() => removed(page)).toEqual(["b"]);
  expect(await asked(page)).toEqual([]);
});

test("reopening a file with unsaved changes asks first", async ({ page }) => {
  await openProject(page);
  await page.evaluate(() => { window.dialogPath = "/projects/Loja/Editado.fig"; });
  await answer(page, false);
  await button(page, "Abrir .fig").click();
  await expect.poll(async () => (await asked(page)).length).toBe(1);
  expect(await opened(page)).toEqual([]);

  await answer(page, true);
  await button(page, "Abrir .fig").click();
  await expect.poll(() => opened(page)).toEqual(["/projects/Loja/Editado.fig"]);
});
