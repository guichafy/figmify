import { test, expect } from "@playwright/test";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { installTauri } from "./tauri.mjs";

const origin = "http://localhost:1420";
const dist = fileURLToPath(new URL("../../dist/", import.meta.url));
const button = (container, name) => container.getByRole("button", { name, exact: true });
const player = (page) => page.getByRole("dialog", { name: "Reprodução do protótipo" });
const heading = (page, name) => player(page).getByRole("heading", { name, exact: true });
const lastPatch = (page) => page.evaluate(() => window.editorRequests.at(-1).ops[0]);

async function review(page, view) {
  const dir = process.env.VIBE_WEB_STUDIO_SCREENSHOTS;
  if (!dir) return;
  const theme = await page.evaluate(() => document.documentElement.dataset.theme ?? "");
  await page.screenshot({ path: join(dir, `prototype-${page.viewportSize().width}-${view}${theme}.png`), animations: "disabled" });
}

// Runs in the page. The banking flow has a screen for each step of a transfer.
function installFlow() {
  const solid = (r, g, b) => [{ paintType: "SOLID", color: { r, g, b, a: 1 }, opacity: 1, visible: true }];
  const base = {
    docId: "flow", nodeType: "FRAME", x: 0, y: 0, rotation: 0, opacity: 1, visible: true, cornerRadius: 0, cornerRadii: null,
    strokes: [], strokeWeight: 0, effects: [], children: [], boundVariables: {}, variantProperties: {}, autoLayout: null, text: null,
  };
  const link = (destinationId, fields) => ({
    id: `link-${destinationId}`, trigger: "ON_CLICK", action: "NAVIGATE", destinationId,
    transition: "INSTANT_TRANSITION", durationMs: 300, easing: "OUT_CUBIC", ...fields,
  });
  const screens = [
    ["login", "Tela de Login", [["Entrar", [link("dashboard")]]]],
    ["dashboard", "Dashboard", [["Transferir", [link("transfer", { transition: "PUSH_FROM_RIGHT" })]], ["Ver extrato", [link("statement")]]]],
    ["transfer", "Transferências", [["Continuar", [link("confirm")]]]],
    ["confirm", "Confirmação", [["Confirmar", [link("done")]]]],
    ["done", "Transferência concluída", [["Ir ao início", [link("dashboard")]]]],
    ["statement", "Extrato", [["Fechar", [link(null, { id: "close", action: "BACK" })]], ["Ajuda", []]]],
  ].map(([id, name, actions], index) => ({
    ...base, id, name, x: index * 470, width: 390, height: 700, fills: solid(1, 1, 1), clipsContent: true,
    children: actions.map(([label, interactions], row) => ({
      ...base, id: `${id}-${row}`, name: label, x: 40, y: 100 + row * 90, width: 310, height: 56, cornerRadius: 12,
      fills: solid(0.1, 0.3, 0.9), interactions,
      children: [{
        ...base, id: `${id}-${row}-text`, name: "Texto", nodeType: "TEXT", x: 20, y: 18, width: 270, height: 20, fills: solid(1, 1, 1),
        text: { characters: label, fontFamily: "Inter", fontStyle: "Bold", fontWeight: 700, fontSize: 16, lineHeight: 20, letterSpacing: 0, textAlign: "CENTER" },
      }],
    })),
  }));
  screens[0].flowStart = { name: "Transferência", description: "", position: "!" };
  window.prototypeDocument = {
    id: "flow", name: "Banco.fig", role: "screen", filePath: null, images: {}, components: [], variables: [], variableCollections: [],
    nodeCount: 24, pages: [{ ...base, id: "page", nodeType: "CANVAS", name: "Telas", width: 0, height: 0, fills: [], children: screens }],
  };
}

test.beforeEach(async ({ page }) => {
  await page.route("**/*", (route) => {
    const url = new URL(route.request().url());
    if (url.origin !== origin) return route.abort();
    return route.fulfill({ path: join(dist, url.pathname === "/" ? "index.html" : url.pathname) });
  });
  await page.addInitScript(installTauri);
  await page.addInitScript(installFlow);
  await page.goto(origin);
  await button(page, "Abrir projeto").click();
  await button(page, "Criar tela em branco").click();
  await page.getByRole("tab", { name: "Protótipo" }).click();
});

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

const layer = (page, name) => page.getByRole("complementary").first().getByText(name, { exact: true }).first();

test("plays the whole transfer flow and never edits the document", async ({ page }) => {
  await layer(page, "Entrar").click(); // a nested layer, so the Canvas shortcuts would apply to it
  await expect(page.getByRole("heading", { name: "Entrar" })).toBeVisible();
  await button(page, "Reproduzir").click();
  await expect(heading(page, "Tela de Login")).toBeVisible();
  await review(page, "player");
  // The Canvas listens on the window. The layer behind the player must stay as it is.
  const pressCanvasShortcuts = async () => {
    for (const key of ["Backspace", "Delete", "ControlOrMeta+d", "ControlOrMeta+g"]) await page.keyboard.press(key);
  };
  await pressCanvasShortcuts();
  for (const [action, next] of [
    ["Entrar. Ir para Dashboard", "Dashboard"], ["Transferir. Ir para Transferências", "Transferências"],
    ["Continuar. Ir para Confirmação", "Confirmação"], ["Confirmar. Ir para Transferência concluída", "Transferência concluída"],
    ["Ir ao início. Ir para Dashboard", "Dashboard"], ["Ver extrato. Ir para Extrato", "Extrato"], ["Fechar. Voltar", "Dashboard"],
  ]) {
    await button(player(page), action).click();
    await expect(heading(page, next)).toBeVisible();
    await pressCanvasShortcuts(); // the focused layer has just been removed with its screen
  }
  await button(player(page), "Voltar").click();
  await expect(heading(page, "Transferência concluída")).toBeVisible();
  await button(player(page), "Reiniciar").click();
  await expect(heading(page, "Tela de Login")).toBeVisible();
  await expect(button(player(page), "Voltar")).toBeDisabled();
  await pressCanvasShortcuts();
  await page.keyboard.press("Escape");
  await expect(player(page)).toBeHidden();
  await expect(button(page, "Reproduzir")).toBeFocused();
  expect(await page.evaluate(() => window.editorRequests)).toEqual([]);
});

test("the panel and the player are available in the dark theme", async ({ page }) => {
  await button(page, "Ativar modo escuro").click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await layer(page, "Entrar").click();
  await review(page, "panel");
  await button(page, "Reproduzir").click();
  await expect(heading(page, "Tela de Login")).toBeVisible();
  await review(page, "player");
});

test("hotspots work with the keyboard and a miss reveals them", async ({ page }) => {
  await button(page, "Reproduzir").click();
  const enter = button(player(page), "Entrar. Ir para Dashboard");
  const box = await enter.boundingBox();
  await page.mouse.click(box.x + box.width / 2, box.y + box.height + 120);
  await expect(player(page).locator("[data-reveal]")).toHaveCount(1);
  await expect(player(page).locator("[data-reveal]")).toHaveCount(0);
  await enter.focus();
  await page.keyboard.press("Enter");
  await expect(heading(page, "Dashboard")).toBeVisible();
});

test("the leaving screen cannot be clicked during a transition and is removed after it", async ({ page }) => {
  await page.evaluate(() => { window.prototypeDocument.pages[0].children[1].children[0].interactions[0].durationMs = 1500; });
  await button(page, "Adicionar ligação").click(); // reloads the document from the simulated backend
  await button(page, "Reproduzir").click();
  await button(player(page), "Entrar. Ir para Dashboard").click();
  await button(player(page), "Transferir. Ir para Transferências").click();
  await expect(heading(page, "Transferências")).toBeVisible();
  const leaving = player(page).locator('[data-fig-layer="dashboard"]');
  await expect(leaving).toHaveCount(1);
  await expect(button(player(page), "Transferir. Ir para Transferências")).toHaveCount(0);
  await expect(leaving).toHaveCount(0);
});

test("creates, edits and removes a link", async ({ page }) => {
  await layer(page, "Extrato").click();
  await button(page, "Adicionar ligação").click();
  expect(await lastPatch(page)).toMatchObject({
    op: "update_node", nodeId: "statement",
    patch: { interactions: [{ id: "", trigger: "ON_CLICK", action: "NAVIGATE", destinationId: "login", transition: "INSTANT_TRANSITION" }] },
  });
  const item = page.getByRole("group", { name: "Ligação 1" });
  await item.getByLabel("Destino").selectOption({ label: "Confirmação" });
  await item.getByLabel("Transição").selectOption({ label: "Empurrar da direita" });
  await item.getByLabel("Duração (ms)").fill("450");
  await item.getByLabel("Duração (ms)").press("Enter");
  await expect(item.getByLabel("Duração (ms)")).toHaveValue("450");
  await review(page, "panel");
  expect((await lastPatch(page)).patch.interactions[0]).toMatchObject({
    id: "statement-0", destinationId: "confirm", transition: "PUSH_FROM_RIGHT", durationMs: 450,
  });
  await item.getByRole("combobox", { name: "Ação", exact: true }).selectOption({ label: "Voltar" });
  expect((await lastPatch(page)).patch.interactions[0]).toMatchObject({ action: "BACK", destinationId: null });
  await expect(item.getByLabel("Destino")).toHaveCount(0);
  await button(item, "Remover ligação").click();
  expect((await lastPatch(page)).patch.interactions).toEqual([]);
  await expect(item).toHaveCount(0);
});

test("names, starts and removes flows, and the player switches between them", async ({ page }) => {
  await layer(page, "Extrato").click();
  await button(page, "Iniciar fluxo aqui").click();
  expect((await lastPatch(page)).patch.flowStart).toMatchObject({ name: "Fluxo 2" });
  await page.getByLabel("Nome do fluxo").fill("Consulta");
  await page.getByLabel("Nome do fluxo").press("Enter");
  expect((await lastPatch(page)).patch.flowStart).toMatchObject({ name: "Consulta" });
  await button(page, "Reproduzir").click();
  await expect(heading(page, "Extrato")).toBeVisible();
  await player(page).getByLabel("Fluxo").selectOption({ label: "Transferência" });
  await expect(heading(page, "Tela de Login")).toBeVisible();
  await button(player(page), "Fechar").click();
  await button(page, "Remover fluxo").click();
  expect((await lastPatch(page)).patch).toEqual({ clearFlowStart: true });
});

test("shows preserved Figma actions and broken destinations without losing them", async ({ page }) => {
  const source = { actions: [{ connectionType: "INTERNAL_NODE", navigationType: "OVERLAY" }] };
  await page.evaluate((source) => {
    const link = { id: "1", trigger: "ON_CLICK", action: "OVERLAY", destinationId: "login", transition: "DISSOLVE", durationMs: 300, easing: "OUT_CUBIC", source };
    window.prototypeDocument.pages[0].children[5].interactions = [link, { ...link, id: "2", action: "NAVIGATE", destinationId: "deleted" }];
  }, source);
  await button(page, "Adicionar ligação").click();
  await layer(page, "Extrato").click();
  await expect(page.getByRole("group", { name: "Ligação 1" })).toContainText("Ao clicar: Abrir overlay");
  await expect(page.getByText("A tela de destino foi excluída. Escolha outra.")).toBeVisible();
  await page.getByRole("group", { name: "Ligação 2" }).getByLabel("Destino").selectOption({ label: "Dashboard" });
  const saved = (await lastPatch(page)).patch.interactions;
  expect(saved[0]).toMatchObject({ action: "OVERLAY", source });
  expect(saved[1]).toMatchObject({ destinationId: "dashboard" });
});

test("a carousel made in Figma shows its actions with the right trigger", async ({ page }) => {
  await page.evaluate(() => {
    const link = { action: "SWAP_STATE", destinationId: "variant", transition: "SMART_ANIMATE", durationMs: 300, easing: "OUT_CUBIC" };
    const [close] = window.prototypeDocument.pages[0].children[5].children;
    close.interactions = [];
    window.prototypeDocument.pages[0].children[5].interactions = [
      { ...link, id: "1", trigger: "AFTER_TIMEOUT" }, { ...link, id: "2", trigger: "DRAG" }, { ...link, id: "3", trigger: "ON_CLICK" },
    ];
    const [first] = window.prototypeDocument.pages;
    window.prototypeDocument.pages.push({ ...first, id: "page2", name: "Outra", children: [{ ...first.children[0], id: "far", name: "Tela distante", flowStart: null, children: [] }] });
  });
  await button(page, "Nova tela").click(); // reloads the document from the simulated backend
  await layer(page, "Extrato").click();
  for (const [name, trigger] of [["Ligação 1", "AFTER_TIMEOUT"], ["Ligação 2", "DRAG"], ["Ligação 3", "ON_CLICK"]]) {
    const item = page.getByRole("group", { name });
    await expect(item.getByLabel("Gatilho")).toHaveValue(trigger);
    await expect(item.getByRole("combobox", { name: "Ação", exact: true })).toHaveValue("SWAP_STATE");
    await expect(item.getByRole("alert")).toHaveText("A variante de destino não está neste componente. Escolha outra.");
  }
  const summary = page.getByRole("region", { name: "Ligações desta tela" });
  await expect(summary).toContainText("Sem destino");
  const notice = player(page).getByText("As ações desta tela foram criadas no Figma e ainda não são reproduzidas aqui.");
  await button(page, "Reproduzir").click();
  await expect(notice).toHaveCount(0); // the flow starts on a screen that can be played
  await player(page).getByLabel("Fluxo").selectOption({ label: "A partir de Extrato" });
  await expect(notice).toBeVisible();
  await button(player(page), "Fechar").click();

  await button(page, "Adicionar ligação").click();
  const options = page.getByRole("group", { name: "Ligação 4" }).getByLabel("Destino").getByRole("option");
  await expect(options.filter({ hasText: "Dashboard" })).toHaveCount(1);
  await expect(options.filter({ hasText: "Tela distante" })).toHaveCount(0);
});

test("adds a blank screen beside the others and selects it", async ({ page }) => {
  await button(page, "Nova tela").click();
  expect(await lastPatch(page)).toMatchObject({
    op: "create_node", parentId: "page", spec: { nodeType: "FRAME", name: "Tela 7", x: 2820, y: 0, width: 390, height: 700 },
  });
  await expect(page.getByRole("heading", { name: "Tela 7" })).toBeVisible();
  await button(page, "Duplicar tela").click();
  expect(await lastPatch(page)).toMatchObject({ op: "duplicate_nodes", nodeIds: ["new:6"], offsetY: 0 });
  await expect(page.getByRole("heading", { name: "Tela 7 Copy" })).toBeVisible();
});
