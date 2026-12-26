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
  const photo = (imageHash, visible = true) => ({ paintType: "IMAGE", imageHash, imageScaleMode: "FILL", opacity: 1, visible });
  const page = (id, name, children = []) => layer(id, name, { nodeType: "CANVAS", children });
  window.prototypeDocument = {
    id: "template", name: "Template.fig", role: "screen", filePath: "/tmp/Template.fig", images: { kept: "data:image/gif;base64,R0lGODlhAQABAAAAACw=" }, components: [], variables: [], variableCollections: [], nodeCount: 15,
    internalSets: [layer("set", "Cartão", { fills: [photo("library")] })],
    pages: [
      page("first", "Início", [layer("home", "Painel", { children: [text("title", "Vendas do mês", "Fonte Que Não Existe"), text("note", "Atualizado hoje", "Fonte Que Não Existe")] })]),
      page("second-images", "Galeria", [layer("gallery", "Galeria de fotos", { fills: [photo("lost", false)], children: [
        layer("cover", "Capa", { fills: [photo("lost")] }), layer("avatar", "Avatar", { fills: [photo("lost")] }),
        layer("kept", "Logo", { fills: [photo("kept")] }), layer("group", "Oculto", { visible: false, children: [layer("hidden", "Antiga", { fills: [photo("other")] })] }),
      ] })]),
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

test("a large screen can be implemented one section at a time", async ({ page }) => {
  await page.evaluate(() => {
    const section = (id, name, layers) => ({ id, name, layers, width: 200, height: 20 });
    window.irSections = { gallery: [section("bg", "Fundo", 1), section("avatar", "Avatar", 40), section("kept", "Logo", 12)] };
  });
  await button(page, "Code").click();
  const note = page.getByRole("note", { name: "Tela grande" });
  await expect(page.getByRole("textbox", { name: "Pedido ao agente" })).toBeVisible();
  await expect(note).toHaveCount(0);

  await button(page, "Canvas & IR").click();
  await page.getByRole("button", { name: /^Galeria/ }).first().click();
  await button(page, "Code").click();
  await expect(note).toContainText("Esta tela é grande para um pedido só.");
  const sections = note.getByRole("combobox", { name: "Implementar uma seção" });
  await expect(sections.getByRole("option")).toHaveText(["Implementar uma seção…", "Avatar · 40 camadas", "Logo · 12 camadas"]);
  await sections.selectOption("avatar");
  await expect(page.getByRole("textbox", { name: "Pedido ao agente" })).toHaveValue(/^Implemente a seção “Avatar” da tela/);
  // The section fits in the request, so nothing else has to be split.
  await expect(note).toHaveCount(0);
  await expect(page.getByRole("button", { name: /Avatar/ }).first()).toBeVisible();
});

test("a screen without components shows no percentage", async ({ page }) => {
  await tools(page).getByRole("button", { name: /^IR & Audit/ }).click();
  await expect(tools(page).getByRole("button", { name: "IR & Audit Sem componentes" })).toBeVisible();
  await expect(tools(page)).not.toContainText("DS 100%");
  const report = page.getByRole("dialog", { name: "IR & Audit" }).getByRole("region", { name: "Cobertura do Design System" });
  await expect(report).toContainText("Sem componentes");
  await expect(report).toContainText("Este frame não contém instâncias.");
  await expect(report).not.toContainText("%");
});

test("the warning about images appears only where they are used, leads to the layers and can be dismissed", async ({ page }) => {
  const notice = page.getByRole("status").filter({ hasText: "no arquivo por quem o publicou" });
  const inspector = page.getByRole("complementary", { name: "Inspetor de propriedades" });
  await expect(page.getByText("Painel", { exact: true }).first()).toBeVisible();
  await expect(notice).toHaveCount(0);

  const openGallery = async () => {
    await page.getByRole("button", { name: /^Galeria/ }).first().click();
    await expect(page.getByText("Galeria de fotos", { exact: true }).first()).toBeVisible();
  };
  await openGallery();
  await expect(notice).toContainText("Uma imagem desta página não foi incluída no arquivo por quem o publicou.");
  await button(notice, "Mostrar camadas (2)").click();
  await expect(inspector.getByText("Capa", { exact: true })).toBeVisible();
  await expect(button(inspector, "Trocar imagem")).toBeVisible();
  await button(notice, "Mostrar próxima (2 de 2)").click();
  await expect(inspector.getByText("Avatar", { exact: true })).toBeVisible();
  await expect(button(notice, "Usar .fig de origem")).toBeVisible();

  await button(notice, "Dispensar aviso de imagens").click();
  await expect(notice).toHaveCount(0);
  expect(await page.evaluate(() => JSON.parse(localStorage.getItem("figmify.hidden-image-notices")))).toHaveLength(1);
});

test("a pasted selection still asks for the file it came from", async ({ page }) => {
  await page.addInitScript(() => { window.prototypeDocument.filePath = null; });
  await page.goto(origin);
  await button(page, "Abrir projeto").click();
  await button(page, "Criar tela em branco").click();
  const notice = page.getByRole("status").filter({ hasText: "Faltam 3 imagens neste documento." });
  await expect(button(notice, "Usar .fig de origem")).toBeVisible();
});
