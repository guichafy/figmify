// What a person meets when they open a big template from the Figma Community.
import { test, expect, origin, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (container, name) => container.getByRole("button", { name, exact: true });
const tools = (page) => page.getByRole("navigation", { name: "Ferramentas de Canvas & IR" });

// Runs in the page.
function installTemplate() {
  const base = {
    docId: "template", nodeType: "FRAME", x: 0, y: 0, width: 400, height: 300, rotation: 0, opacity: 1, visible: true, cornerRadius: 0, cornerRadii: null,
    fills: [], strokes: [], strokeWeight: 0, effects: [], children: [], boundVariables: {}, variantProperties: {}, autoLayout: null, text: null,
    instanceRef: null, isComponentSet: false, interactions: [],
  };
  const layer = (id, name, extra = {}) => ({ ...base, id, name, ...extra });
  const text = (id, characters, fontFamily) => layer(id, characters, { nodeType: "TEXT", width: 200, height: 20,
    text: { characters, fontFamily, fontStyle: "Regular", fontWeight: 400, fontSize: 14, lineHeight: 20, letterSpacing: null, textAlign: "LEFT", styledSegments: [] } });
  const page = (id, name, children = []) => layer(id, name, { nodeType: "CANVAS", children });
  window.prototypeDocument = {
    id: "template", name: "Template.fig", role: "screen", filePath: "/tmp/Template.fig", images: {}, components: [], variables: [], variableCollections: [], nodeCount: 9,
    pages: [
      page("first", "Início", [layer("home", "Painel", { children: [text("title", "Vendas do mês", "Fonte Que Não Existe"), text("note", "Atualizado hoje", "Fonte Que Não Existe")] })]),
      page("second", "Outras", [layer("details", "Detalhes", { children: [text("other", "Resumo", "Outra Fonte Ausente"), text("generic", "Total", "System UI")] })]),
    ],
  };
}

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTemplate);
  await page.addInitScript(installTauri);
  await page.goto(origin);
  await button(page, "Abrir projeto").click();
  await button(page, "Criar tela em branco").click();
  await page.getByRole("tab", { name: /^Layers/ }).click();
});

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

test("the missing fonts are listed, reach the agent and lead to a text that uses them", async ({ page }) => {
  await expect.poll(() => page.evaluate(() => window.missingFonts)).toEqual(["Fonte Que Não Existe", "Outra Fonte Ausente"]);
  await button(tools(page), "2 fontes ausentes").click();
  const dialog = page.getByRole("dialog", { name: "Fontes que faltam neste computador" });
  await expect(dialog.getByRole("listitem").first()).toContainText("2 textos · no lugar: fonte do sistema");
  await dialog.getByRole("button", { name: /Outra Fonte Ausente/ }).click();
  await expect(dialog).toBeHidden();
  const inspector = page.getByRole("complementary", { name: "Inspetor de propriedades" });
  await expect(inspector).toContainText("Outra Fonte Ausente não está neste computador. O Canvas usa a fonte do sistema.");
  await expect(inspector.getByRole("combobox", { name: "Família tipográfica" })).toHaveValue("Outra Fonte Ausente");
});
