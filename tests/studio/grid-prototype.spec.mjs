import { test, expect, origin, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (container, name) => container.getByRole("button", { name, exact: true });
const panel = (page) => page.getByRole("complementary", { name: "Inspetor de propriedades" });
const layer = (page, name) => page.getByRole("complementary").first().getByText(name, { exact: true }).first();
const player = (page) => page.getByRole("dialog", { name: "Reprodução do protótipo" });

function installControls() {
  const base = {
    docId: "app", nodeType: "FRAME", x: 0, y: 0, width: 280, height: 36, rotation: 0, opacity: 1, visible: true, cornerRadius: 0, cornerRadii: null,
    fills: [], strokes: [], strokeWeight: 0, effects: [], children: [], boundVariables: {}, variantProperties: {}, autoLayout: null, text: null,
    instanceRef: null, isComponentSet: false, interactions: [],
  };
  const controls = [
    ["Avisos", "switch/false/false"], ["Termos", "checkbox/true/false"], ["Nome", "input/default"], ["Notas", "textarea/default"],
    ["Cidade", "select/default"], ["Vistas", "tabs/first"], ["Volume", "slider/default"], ["Bloqueado", "checkbox/false/true"],
  ].map(([name, key], i) => ({
    ...base, id: "1:" + (20 + i), name, nodeType: "INSTANCE", x: 24, y: 16 + i * 48, liveControl: i !== 0,
    instanceRef: { symbolId: "2:" + i, componentName: name, overrides: {}, resolution: "cross_file_ds", componentKey: "shadcn:" + key, sourceDocId: "ds" },
  }));
  const guid = (localID) => ({ sessionID: 1, localID });
  const counter = { ...base, name: "Contador", id: "1:88", nodeType: "TEXT", x: 24, y: 425, text: {
    characters: "0", fontSize: 16, fontWeight: 500, fontFamily: "Inter", letterSpacing: 0, lineHeight: 20,
  }, boundVariables: { TEXT_DATA: "count" }, interactions: [{
    id: "1:89", trigger: "ON_CLICK", action: "SET_VARIABLE", destinationId: null, transition: "INSTANT_TRANSITION", durationMs: 300, easing: "OUT_CUBIC",
    source: { actions: [{ connectionType: "SET_VARIABLE", targetVariableID: guid(70), targetVariableValue: {
      expressionValue: { expressionFunction: "ADDITION", expressionArguments: [{ value: { alias: { guid: guid(70) } } }, { value: { floatValue: 1 } }] },
    } }] },
  }] };
  window.prototypeDocument = {
    id: "app", name: "App.fig", role: "screen", filePath: null, images: {}, components: [],
    variables: [{ id: "1:70", docId: "app", valueType: "FLOAT", name: "count", collectionId: "1:71", collectionName: "Estado", value: 0, modeValues: {} }],
    variableCollections: [], nodeCount: 11,
    pages: [{ ...base, id: "page", nodeType: "CANVAS", name: "Telas", children: [
      { ...base, id: "1:10", name: "Preferências", width: 340, height: 480, children: [...controls, counter],
        autoLayout: { mode: "VERTICAL", spacing: 12, paddingLeft: 0, paddingTop: 0, paddingRight: 0, paddingBottom: 0, primarySizing: "FIXED", counterSizing: "FIXED", primaryAlign: "MIN", counterAlign: "MIN", wrap: false } },
    ] }],
  };
}

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.addInitScript(installControls);
  await page.goto(origin);
  await button(page, "Abrir projeto").click();
  await button(page, "Criar tela em branco").click();
  await page.getByRole("tab", { name: /^Layers/ }).click();
  const expand = button(page, "Expandir Preferências");
  if (await expand.count()) await expand.click();
});

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

test("Grid inspector keeps track IDs and sends cell anchors and spans through editor ops", async ({ page }) => {
  await layer(page, "Preferências").click();
  await button(panel(page), "Grid").click();
  const columns = panel(page).getByLabel("Colunas", { exact: true });
  await expect(columns).toHaveValue("1fr 1fr");
  const initial = await page.evaluate(() => window.prototypeDocument.pages[0].children[0].grid.columns);
  await columns.fill("80px 2fr hug");
  await columns.press("Enter");
  await expect.poll(() => page.evaluate(() => window.prototypeDocument.pages[0].children[0].grid.columns.length)).toBe(3);
  const saved = await page.evaluate(() => window.prototypeDocument.pages[0].children[0].grid);
  expect(saved.columns.map((track) => track.kind)).toEqual(["FIXED", "FLEX", "HUG"]);
  expect(saved.columns[1].id).toBe(initial[1].id);
  await layer(page, "Avisos").click();
  await panel(page).getByLabel("Coluna inicial").selectOption(initial[1].id);
  await panel(page).getByLabel("Ocupar colunas").fill("2");
  await expect.poll(() => page.evaluate(() => window.editorRequests.at(-1).ops[0].patch.grid))
    .toMatchObject({ columnAnchor: initial[1].id, columnSpan: 2 });
});

test("library controls use keyboard and local state alongside Kiwi actions and restart cleanly", async ({ page }) => {
  await button(page.getByRole("navigation", { name: "Ferramentas de Canvas & IR" }), "Protótipo").click();
  await layer(page, "Avisos").click();
  await panel(page).getByLabel("Controle interativo").check();
  await expect.poll(() => page.evaluate(() => window.editorRequests.at(-1).ops[0].patch.liveControl)).toBe(true);
  await button(page, "Reproduzir").click();
  const dialog = player(page);
  const toggle = dialog.getByRole("switch", { name: "Avisos" });
  await toggle.press("Space");
  await expect(toggle).toBeChecked();
  await page.keyboard.press("Tab");
  const checkbox = dialog.getByRole("checkbox", { name: "Termos" });
  await expect(checkbox).toBeFocused();
  await checkbox.press("Space");
  await expect(checkbox).not.toBeChecked();
  await expect(dialog.getByRole("checkbox", { name: "Bloqueado" })).toBeDisabled();
  const name = dialog.getByRole("textbox", { name: "Nome" });
  await name.pressSequentially("Ana Maria");
  await expect(name).toHaveValue("Ana Maria");
  await dialog.getByRole("textbox", { name: "Notas" }).fill("Notas da Ana");
  const select = dialog.getByRole("combobox", { name: "Cidade" });
  await select.press("o");
  await expect(select).toHaveValue("Opção 1");
  await dialog.getByRole("tab", { name: "Visão geral" }).press("ArrowRight");
  await expect(dialog.getByRole("tab", { name: "Análises", selected: true })).toBeFocused();
  await dialog.getByRole("slider").press("ArrowRight");
  await expect(dialog.getByRole("slider")).toHaveValue("51");
  const counter = dialog.getByRole("button", { name: /Contador/ });
  await counter.press("Enter");
  await expect(counter).toHaveText("1");
  await expect(name).toHaveValue("Ana Maria");
  await button(dialog, "Reiniciar").click();
  await expect(counter).toHaveText("0");
  await expect(toggle).not.toBeChecked();
  await expect(name).toHaveValue("");
  expect(await page.evaluate(() => window.editorRequests.length)).toBe(1);
});
