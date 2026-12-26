import { join } from "node:path";
import { test, expect, origin, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (container, name) => container.getByRole("button", { name, exact: true });

// Runs in the page. Both files repeat the same layer ids, as two real .fig files may.
function installDocuments() {
  const node = (docId, id, nodeType, name, children = [], extra = {}) => ({
    docId, id, nodeType, name, x: 0, y: 0, width: 100, height: 40, rotation: 0, opacity: 1, visible: true,
    cornerRadius: 0, fills: [], strokes: [], effects: [], children, boundVariables: {}, variantProperties: {}, ...extra,
  });
  const page = (docId, id, name, children) => node(docId, id, "CANVAS", name, children);
  const file = (id, name, role, pages) => ({
    id, name, filePath: `/projects/Loja/${name}`, role, images: {}, components: {},
    variableCollections: [], variables: [], nodeCount: 20, pages,
  });
  const solid = [{ paintType: "SOLID", visible: true, opacity: 1, color: { r: 0.8, g: 0.8, b: 0.8, a: 1 } }];

  const filler = Array.from({ length: 40 }, (_, i) =>
    node("a", `9:${i}`, "RECTANGLE", `Linha ${i + 1}`, [], { x: 0, y: 200, width: 4, height: 4, fills: solid }));
  const form = node("a", "1:2", "FRAME", "Form", [
    node("a", "1:3", "RECTANGLE", "Entrar", [], { x: 10, y: 10, width: 120, height: 60, fills: solid }),
  ], { x: 20, y: 20, width: 200, height: 100, fills: solid });
  const login = node("a", "1:1", "FRAME", "Login", [...filler, form], { width: 400, height: 300, fills: solid });

  const variant = node("b", "1:2", "FRAME", "variant=default", [
    node("b", "1:3", "TEXT", "Label", [], { locked: true }),
    node("b", "1:4", "RECTANGLE", "Spinner", [], { visible: false }),
  ]);
  window.projectDocuments = {
    documents: [
      file("a", "Telas.fig", "screen", [page("a", "0:1", "Capa", []), page("a", "0:2", "Telas", [login])]),
      file("b", "Biblioteca.ds.fig", "design_system", [
        page("b", "0:1", "Componentes", [
          node("b", "1:1", "FRAME", "Button", [variant]),
          node("b", "2:1", "FRAME", "Badge", [node("b", "2:2", "RECTANGLE", "Dot")]),
        ]),
        page("b", "0:2", "Ícones", [node("b", "3:1", "FRAME", "plus"), node("b", "3:2", "FRAME", "search")]),
      ]),
    ],
  };
}

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.addInitScript(installDocuments);
  await page.goto(origin);
  await button(page, "Abrir projeto").click();
  await page.getByRole("tab", { name: "Layers" }).click();
});

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

const sidebar = (page) => page.getByRole("complementary", { name: /Arquivos Figma/ });
const pages = (page) => sidebar(page).getByRole("region", { name: "Páginas" });
const layers = (page) => sidebar(page).getByRole("region", { name: "Camadas" });
const pageRow = (page, name) => pages(page).getByRole("button", { name: new RegExp(`^${name}\\b`) });
const row = (page, name) => layers(page).getByRole("button", { name, exact: true });

// The DOM engine exposes each drawn layer, which Skia paints into a single bitmap.
const useDomCanvas = (page) =>
  page.getByRole("region", { name: /Canvas editor/ }).getByTitle(/Alternar engine|alternar para DOM/).click();
const drawn = (page, id) => page.locator(`[data-fig-layer="${id}"]`).first();

async function review(page, view) {
  const dir = process.env.FIGMIFY_STUDIO_SCREENSHOTS;
  if (!dir) return;
  const shot = (theme) => page.screenshot({
    path: join(dir, `layers-${page.viewportSize().width}-${view}-${theme}.png`), animations: "disabled",
  });
  await shot("light");
  await button(page, "Ativar modo escuro").click();
  await shot("dark");
  await button(page, "Ativar modo claro").click();
}

test("lists the pages of every file and shows the layers of one page at a time", async ({ page }) => {
  await expect(pages(page).getByRole("button", { name: /^(Capa|Telas|Componentes|Ícones)\b/ }))
    .toHaveText(["Telas1", "Componentes2", "Ícones2"]);
  await button(pages(page), "Mostrar 1 página vazia").click();
  await expect(pages(page).getByRole("button", { name: /^(Capa|Telas|Componentes|Ícones)\b/ }))
    .toHaveText(["Capa0", "Telas1", "Componentes2", "Ícones2"]);
  await button(pages(page), "Ocultar 1 página vazia").click();
  await expect(pageRow(page, "Capa")).toHaveCount(0);
  await expect(pageRow(page, "Telas")).toHaveAttribute("aria-current", "page");
  await expect(row(page, "Login")).toHaveAttribute("aria-current", "true");

  await useDomCanvas(page);
  await pageRow(page, "Ícones").click();
  await expect(pageRow(page, "Ícones")).toHaveAttribute("aria-current", "page");
  await expect(pageRow(page, "Telas")).not.toHaveAttribute("aria-current", "page");
  await expect(row(page, "plus")).toHaveAttribute("aria-current", "true");
  await expect(row(page, "Login")).toHaveCount(0);
  await expect(drawn(page, "3:1")).toBeAttached();
  await review(page, "icons");
});

test("a project opens on a screen instead of the cover and later on the last screen", async ({ page }) => {
  await page.addInitScript(() => {
    const [screens] = window.projectDocuments.documents;
    const [cover, app] = screens.pages;
    const [login] = app.children;
    const screen = (id, name) => ({ ...login, id, name, children: [], width: 1440, height: 900 });
    cover.children = [screen("8:1", "Cover")];
    app.children = [login, screen("8:2", "Painel"), screen("8:3", "Perfil")];
  });
  const reopen = async () => {
    await page.reload();
    await button(page, "Abrir projeto").click();
    await page.getByRole("tab", { name: "Layers" }).click();
  };
  await page.evaluate(() => localStorage.removeItem("figmify.last-screens"));
  await reopen();
  await expect(row(page, "Painel")).toHaveAttribute("aria-current", "true");
  await row(page, "Perfil").click();
  await expect(row(page, "Perfil")).toHaveAttribute("aria-current", "true");
  // Looking up a component of the library does not replace the screen.
  await pageRow(page, "Componentes").click();
  await expect(row(page, "Button")).toHaveAttribute("aria-current", "true");
  await reopen();
  await expect(row(page, "Perfil")).toHaveAttribute("aria-current", "true");
});

test("shows an empty page without changing the canvas", async ({ page }) => {
  await useDomCanvas(page);
  await button(pages(page), "Mostrar 1 página vazia").click();
  await pageRow(page, "Capa").click();
  await expect(pageRow(page, "Capa")).toHaveAttribute("aria-current", "page");
  await expect(layers(page)).toContainText("Esta página não tem camadas");
  await expect(drawn(page, "1:2")).toBeAttached();
  await pageRow(page, "Telas").click();
  await expect(row(page, "Login")).toBeVisible();
});

test("starts collapsed, opens the only item of a page and keeps each file apart", async ({ page }) => {
  // The only item of the page shows its first level, and nothing deeper.
  await expect(row(page, "Form")).toHaveCount(1);
  await expect(row(page, "Entrar")).toHaveCount(0);
  await button(layers(page), "Expandir Form").click();
  await expect(row(page, "Entrar")).toBeVisible();

  await pageRow(page, "Componentes").click();
  await expect(row(page, "Button")).toBeVisible();
  await expect(row(page, "variant=default")).toHaveCount(0);
  await button(layers(page), "Expandir Button").click();
  // "variant=default" has the id that "Form" has in the other file.
  await expect(row(page, "Label")).toHaveCount(0);
  await button(layers(page), "Expandir variant=default").click();
  await expect(row(page, "Label")).toBeVisible();
  await review(page, "components");

  await button(layers(page), "Recolher todas as camadas").click();
  await expect(row(page, "variant=default")).toHaveCount(0);
  await expect(row(page, "Dot")).toHaveCount(0);
});

test("keeps lock and visibility icons only for the state that is set", async ({ page }) => {
  await pageRow(page, "Componentes").click();
  await button(layers(page), "Expandir Button").click();
  await button(layers(page), "Expandir variant=default").click();
  await page.mouse.move(0, 0);
  const item = (name) =>
    layers(page).getByRole("listitem").filter({ has: page.getByRole("button", { name, exact: true }) }).last();
  await expect(item("Label").getByRole("button", { name: "Desbloquear camada" })).toHaveCSS("opacity", "1");
  await expect(item("Label").getByRole("button", { name: "Ocultar camada" })).toHaveCSS("opacity", "0");
  await expect(item("Spinner").getByRole("button", { name: "Mostrar camada" })).toHaveCSS("opacity", "1");
  await expect(item("Spinner").getByRole("button", { name: "Bloquear camada" })).toHaveCSS("opacity", "0");
});

test("reveals a selection made on the canvas and respects a later collapse", async ({ page }) => {
  await useDomCanvas(page);
  await button(layers(page), "Recolher todas as camadas").click();
  await expect(row(page, "Form")).toHaveCount(0);

  await drawn(page, "1:3").click({ modifiers: ["Meta"], force: true });
  await expect(row(page, "Entrar")).toHaveAttribute("aria-current", "true");
  await expect(row(page, "Entrar")).toBeInViewport();

  await button(layers(page), "Recolher todas as camadas").click();
  await page.getByRole("tab", { name: "Chat" }).click();
  await page.getByRole("tab", { name: "Layers" }).click();
  await expect(row(page, "Login")).toBeVisible();
  await expect(row(page, "Form")).toHaveCount(0);
});

test("searches every page and file, grouped by page", async ({ page }) => {
  const filter = sidebar(page).getByRole("searchbox");
  await filter.fill("l");
  await expect(pages(page)).toHaveCount(0);
  await expect(layers(page).getByRole("heading"))
    .toHaveText(["Telas.fig · Telas", "Biblioteca.ds.fig · Componentes", "Biblioteca.ds.fig · Ícones"]);

  await filter.fill("label");
  await expect(layers(page).getByRole("heading")).toHaveText(["Biblioteca.ds.fig · Componentes"]);
  await row(page, "Label").click();
  await filter.fill("");
  await expect(pageRow(page, "Componentes")).toHaveAttribute("aria-current", "page");
  await expect(row(page, "Label")).toHaveAttribute("aria-current", "true");

  await filter.fill("inexistente");
  await expect(layers(page)).toContainText("Nenhuma camada encontrada");
});

test("fits the tabs in one line and resizes the layers sidebar apart from the chat", async ({ page }) => {
  const tabs = sidebar(page).getByRole("tablist", { name: "Painel esquerdo" }).getByRole("tab");
  await expect(tabs).toHaveText(["Chat", "Layers", "Assets"]);
  for (const tab of await tabs.all()) expect((await tab.boundingBox()).height).toBeLessThan(30);

  const width = async () => Math.round((await sidebar(page).boundingBox()).width);
  const divider = sidebar(page).getByRole("separator", { name: "Largura da sidebar do Canvas" });
  expect(await width()).toBe(280);
  await divider.press("ArrowRight");
  expect(await width()).toBe(296);
  await divider.press("Home");
  expect(await width()).toBe(240);
  for (const tab of await tabs.all()) expect((await tab.boundingBox()).height).toBeLessThan(30);
  await review(page, "narrow");

  await page.getByRole("tab", { name: "Chat" }).click();
  expect(await width()).toBeGreaterThanOrEqual(350);
  await page.getByRole("tab", { name: "Assets" }).click();
  expect(await width()).toBe(240);
  await divider.press("Enter");
  expect(await width()).toBe(280);
});

test("scrolls to the layer picked in the search once the filter is cleared", async ({ page }) => {
  const filter = sidebar(page).getByRole("searchbox");
  await filter.fill("entrar");
  await row(page, "Entrar").click();
  await filter.fill("");
  await expect(row(page, "Entrar")).toHaveAttribute("aria-current", "true");
  await expect(row(page, "Entrar")).toBeInViewport();
});

test("keeps the active page in view in the page list", async ({ page }) => {
  await page.setViewportSize({ width: 1100, height: 500 });
  const filter = sidebar(page).getByRole("searchbox");
  await filter.fill("plus");
  await row(page, "plus").click();
  await filter.fill("");
  await expect(pageRow(page, "Ícones")).toHaveAttribute("aria-current", "page");
  await expect(pageRow(page, "Ícones")).toBeInViewport({ ratio: 1 });
});

test("opens the page of the selected layer when it is picked again after an empty page", async ({ page }) => {
  await button(pages(page), "Mostrar 1 página vazia").click();
  await pageRow(page, "Capa").click();
  const filter = sidebar(page).getByRole("searchbox");
  await filter.fill("login");
  await row(page, "Login").click();
  await filter.fill("");
  await expect(pageRow(page, "Telas")).toHaveAttribute("aria-current", "page");
  await expect(row(page, "Login")).toBeVisible();
});

test("reveals the selected layer again when it is picked in the search", async ({ page }) => {
  await button(layers(page), "Expandir Form").click();
  await row(page, "Entrar").click();
  await button(layers(page), "Recolher todas as camadas").click();
  const filter = sidebar(page).getByRole("searchbox");
  await filter.fill("entrar");
  await row(page, "Entrar").click();
  await filter.fill("");
  await expect(row(page, "Entrar")).toBeInViewport();
});

test("copies the listed page and reorders layers by dragging", async ({ page }) => {
  // The IPC mock implements neither command; record what the panel asks for and never answer.
  await page.evaluate(() => {
    const tauri = window.__TAURI_INTERNALS__;
    const invoke = tauri.invoke;
    window.panelRequests = [];
    tauri.invoke = (name, args, ...rest) => {
      if (name !== "export_figma_clipboard" && name !== "dispatch_editor_ops") return invoke(name, args, ...rest);
      window.panelRequests.push(args.req ? args.req.ops[0] : args);
      return new Promise(() => {});
    };
  });
  const asked = () => page.evaluate(() => window.panelRequests.at(-1));

  // Filtering keeps the dragged row and its new parent on screen together.
  const filter = sidebar(page).getByRole("searchbox");
  await filter.fill("entrar");
  await row(page, "Entrar").dragTo(row(page, "Login"));
  await expect.poll(asked).toMatchObject({ op: "reparent_node", nodeId: "1:3", newParentId: "1:1" });

  await filter.fill("");
  await pageRow(page, "Componentes").click();
  await button(layers(page), "Copiar página Componentes de Biblioteca.ds.fig para o Figma").click();
  await expect.poll(asked).toEqual({ docId: "b", nodeIds: ["1:1", "2:1"] });
});
