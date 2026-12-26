import { test, expect, origin, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (container, name) => container.getByRole("button", { name, exact: true });
const card = (page) => page.getByRole("region", { name: "Code Connect da camada" });

// Runs in the page. A screen with a linked instance, an unlinked one and a plain rectangle.
function installScreen() {
  const base = {
    docId: "app", nodeType: "FRAME", x: 0, y: 0, width: 100, height: 40, rotation: 0, opacity: 1, visible: true, cornerRadius: 0, cornerRadii: null,
    fills: [], strokes: [], strokeWeight: 0, effects: [], children: [], boundVariables: {}, variantProperties: {}, autoLayout: null, text: null,
    instanceRef: null, isComponentSet: false, interactions: [],
  };
  const instance = (id, name) => ({ ...base, id, name, nodeType: "INSTANCE",
    instanceRef: { symbolId: "x", componentName: name, overrides: {}, resolution: "unresolved_external", componentKey: null, sourceDocId: null } });
  window.prototypeDocument = {
    id: "app", name: "App.fig", role: "screen", filePath: null, images: {}, components: [], variables: [], variableCollections: [], nodeCount: 5,
    pages: [{ ...base, id: "page", nodeType: "CANVAS", name: "Telas", children: [
      { ...base, id: "home", name: "Início", width: 400, height: 300,
        children: [instance("linked", "Button/Primary"), instance("loose", "Date/Range"), { ...base, id: "box", name: "Fundo" }] },
    ] }],
  };
  window.codeConnectEntries = [{
    id: "button", figmaComponentKey: "", figmaNamePattern: "Button/*", componentName: "Button", importPath: "@/components/ui/button",
    exportType: "named", storybookId: "", propMappings: [], slots: [], notes: "", source: "manual",
  }];
}

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installScreen);
  await page.addInitScript(installTauri);
  await page.goto(origin);
  await button(page, "Abrir projeto").click();
  await button(page, "Criar tela em branco").click();
  await page.getByRole("tab", { name: /^Layers/ }).click();
  await page.getByRole("tab", { name: "Design", exact: true }).click();
});

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

const select = (page, name) => page.getByText(name, { exact: true }).first().click();

test("Design shows the linked component and there is no Inspect tab", async ({ page }) => {
  await expect(page.getByRole("tablist", { name: "Modo do inspetor" }).getByRole("tab"))
    .toHaveText(["Design", "Protótipo", "IR & Audit"]);
  await select(page, "Button/Primary");
  await expect(card(page)).toContainText("<Button />");
  await expect(card(page)).toContainText("@/components/ui/button");
  await expect(card(page)).not.toContainText("unresolved_external");
  await button(card(page), "Comparar lado a lado no Code Connect").click();
  await expect(page.getByLabel("Import Path")).toHaveValue("@/components/ui/button");
});

test("Design starts a mapping for an unlinked component and stays quiet on a plain layer", async ({ page }) => {
  await select(page, "Fundo");
  await expect(page.getByLabel("Nome da camada")).toHaveValue("Fundo");
  await expect(card(page)).toHaveCount(0);
  await select(page, "Date/Range");
  await button(card(page), "+ Mapear no Code Connect").click();
  await expect(page.getByRole("navigation", { name: "Ferramentas de Code" })
    .getByRole("button", { name: "Code Connect", exact: true })).toHaveAttribute("aria-current", "page");
  await expect(page.getByLabel("Componente React", { exact: true })).toHaveValue("");
  await expect(page.getByLabel("Nome ou padrão no Figma")).toHaveValue("Date/Range");
});
