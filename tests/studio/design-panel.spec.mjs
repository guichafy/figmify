import { test, expect, origin, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (container, name) => container.getByRole("button", { name, exact: true });
const tools = (page) => page.getByRole("navigation", { name: "Ferramentas de Canvas & IR" });
const inspector = (page) => page.getByRole("complementary", { name: "Inspetor de propriedades" });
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
  window.frameIr = {
    frameId: "home", frameName: "Início", usedImports: [], root: { id: "home", children: [] }, llmMarkdown: "# Início",
    audit: {
      frameId: "home", frameName: "Início", totalNodes: 4, mappedInstances: 1, totalInstances: 2,
      coveragePercent: 50, unmappedInstances: 1, boundTokensCount: 2, hardcodedValuesCount: 1,
      unmappedComponents: [{ nodeId: "loose", figmaName: "Date/Range", resolution: "unresolved_external", componentKey: null }],
      driftFindings: [{ nodeId: "box", nodeName: "Fundo", property: "fill", rawValue: "#5555ee",
        suggestedToken: "color/primary", suggestedValue: "#5555ff", severity: "warning" }],
    },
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
});

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

test("saving a design reports a baseline warning separately from file success", async ({ page }) => {
  await page.evaluate(() => {
    window.saveBaselineWarning = "Não foi possível transferir todos os baselines. Confira os marcos do arquivo salvo.";
  });
  await page.getByTitle(/^Salvar arquivo \.fig/).click();
  await expect(page.getByText(/^Salvo em .*Não foi possível transferir todos os baselines/)).toBeVisible();
});

const select = (page, name) => page.getByText(name, { exact: true }).first().click();

test("Design shows the linked component directly in the inspector", async ({ page }) => {
  await expect(inspector(page).getByRole("tablist")).toHaveCount(0);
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

test("collapsing Design gives the full panel width to Canvas and preserves selection across Prototype", async ({ page }) => {
  const canvas = page.getByRole("region", { name: "Canvas editor interativo estilo Figma" });
  const width = () => canvas.evaluate((element) => element.clientWidth);
  const before = await width();
  const panelWidth = await inspector(page).evaluate((element) => element.offsetWidth);
  await select(page, "Fundo");
  await button(tools(page), "Recolher painel de Design").click();
  await expect(button(tools(page), "Mostrar painel de Design")).toHaveAttribute("aria-expanded", "false");
  await expect(inspector(page)).toHaveCount(0);
  await expect.poll(width).toBe(before + panelWidth);

  await button(tools(page), "Protótipo").click();
  await expect(button(tools(page), "Protótipo")).toHaveAttribute("aria-current", "page");
  await expect(inspector(page).getByRole("heading", { name: "Fundo" })).toBeVisible();
  await expect(button(inspector(page), "Reproduzir")).toBeVisible();
  await expect.poll(width).toBe(before);
  await button(tools(page), "Canvas").click();
  await expect.poll(width).toBe(before + panelWidth);
  await button(tools(page), "Mostrar painel de Design").press("Enter");
  await expect.poll(width).toBe(before);
  await expect(inspector(page).getByLabel("Nome da camada")).toHaveValue("Fundo");
});

test("the DS badge opens the frame audit independently of the mapping overlay and copies both IR formats", async ({ page }) => {
  const badge = button(tools(page), "IR & Audit DS 50%");
  const overlay = button(page, "Overlay Code Connect / DS (Shift+O)");
  const dialog = page.getByRole("dialog", { name: "IR & Audit" });
  await page.evaluate(() => {
    Object.defineProperty(navigator, "clipboard", { value: { writeText: async (text) => { window.copiedIr = text; } } });
  });
  await expect(overlay).toHaveAttribute("aria-pressed", "false");
  await badge.click();
  await expect(dialog).toContainText("1 de 2 instâncias com vínculo");
  await expect(dialog).toContainText("color/primary");
  await page.keyboard.press("Shift+O");
  for (const format of ["Markdown", "JSON"]) {
    await button(dialog, format).click();
    const expected = await page.evaluate((format) =>
      format === "JSON" ? JSON.stringify(window.frameIr.root, null, 2) : window.frameIr.llmMarkdown, format);
    await expect(dialog.locator("pre")).toHaveText(expected);
    await button(dialog, "Copiar IR").click();
    await expect.poll(() => page.evaluate(() => window.copiedIr)).toBe(expected);
  }
  await page.keyboard.press("Escape");
  await expect(dialog).toHaveCount(0);
  await expect(badge).toBeFocused();
  await expect(overlay).toHaveAttribute("aria-pressed", "false");
  await page.keyboard.press("Shift+O");
  await expect(overlay).toHaveAttribute("aria-pressed", "true");
  await overlay.click();
  await expect(overlay).toHaveAttribute("aria-pressed", "false");
});

test("audit findings open the affected layer in Design even from Prototype or a collapsed panel", async ({ page }) => {
  const badge = button(tools(page), "IR & Audit DS 50%");
  const dialog = page.getByRole("dialog", { name: "IR & Audit" });
  await button(tools(page), "Recolher painel de Design").click();
  await badge.click();
  await dialog.getByRole("button", { name: /Date\/Range/ }).click();
  await expect(dialog).toHaveCount(0);
  await expect(button(card(page), "+ Mapear no Code Connect")).toBeVisible();
  await button(tools(page), "Protótipo").click();
  await badge.click();
  await dialog.getByRole("button", { name: /Fundo/ }).click();
  await expect(button(tools(page), "Canvas")).toHaveAttribute("aria-current", "page");
  await expect(inspector(page).getByLabel("Nome da camada")).toHaveValue("Fundo");
});

test("quality presets expose advisory findings and explicit undoable pixel alignment", async ({ page }) => {
  await page.evaluate(() => {
    window.lintReports = { strict: { total: 1, findings: [
      { nodeId: "box", name: "Fundo", severity: "info", message: "Posição fracionária.", rule: "pixel-perfect", snap: [4, 2] },
    ] } };
  });
  await button(tools(page), "IR & Audit DS 50%").click();
  const dialog = page.getByRole("dialog", { name: "IR & Audit" });
  await button(dialog, "Qualidade").click();
  await expect(dialog.getByRole("status")).toHaveText("Nenhuma pendência.");
  await dialog.getByLabel("Verificações").selectOption("strict");
  await expect(dialog).toContainText("Sugestão");
  expect(await page.evaluate(() => window.editorRequests)).toEqual([]);
  await button(dialog, "Alinhar aos pixels").click();
  await expect.poll(() => page.evaluate(() => window.editorRequests[0]?.ops))
    .toEqual([{ op: "update_node", nodeId: "box", patch: { x: 4, y: 2 } }]);
  await dialog.getByRole("button", { name: /Fundo/ }).click();
  await expect(inspector(page).getByLabel("Nome da camada")).toHaveValue("Fundo");
});

test("MCP activity can enable and revoke read access and reveal a layer", async ({ page }) => {
  await page.evaluate(() => {
    window.mcpCalls = [{ source: "canvas", tool: "update_node", durationMs: 13, ok: true,
      docId: "app", nodeIds: ["box"], payload: { width: 120 } }];
  });
  await page.getByRole("tab", { name: /^Chat/ }).click();
  await page.getByTitle("Configurar agente").first().click();
  const dialog = page.getByRole("dialog", { name: "Agente e contexto do projeto" });
  await dialog.getByText("Atividade MCP", { exact: false }).click();
  await button(dialog, "Ativar MCP externo somente leitura").click();
  await button(dialog, "Desligar MCP externo").click();
  await expect.poll(() => page.evaluate(() => window.externalMcp)).toBe(false);
  await dialog.getByText("update_node", { exact: true }).click();
  await expect(dialog.getByLabel("Parâmetros filtrados")).toContainText("120");
  await button(dialog, "Ver camada box").click();
  await expect(inspector(page).getByLabel("Nome da camada")).toHaveValue("Fundo");
});
