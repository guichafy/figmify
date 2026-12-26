import { test, expect, origin, serveApp } from "./app.mjs";
import { join } from "node:path";
import { installTauri } from "./tauri.mjs";

// Run after pnpm build. Serve only the built app, without starting Tauri, a
// development server or a real agent. No external requests leave Chromium.
const button = (container, name) => container.getByRole("button", { name, exact: true });
const areas = (page) => page.getByRole("navigation", { name: "Áreas do projeto" });
const canvasTools = (page) => page.getByRole("navigation", { name: "Ferramentas de Canvas & IR" });
const tools = (page) => page.getByRole("navigation", { name: "Ferramentas de Code" });
const prompt = (page) => page.getByRole("textbox", { name: "Pedido ao agente" });

async function review(page, view) {
  const dir = process.env.FIGMIFY_STUDIO_SCREENSHOTS;
  if (dir) {
    const name = `studio-${page.viewportSize().width}-${view}.png`;
    await page.screenshot({ path: join(dir, name), animations: "disabled" });
  }
}

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.goto(origin);
  await button(page, "Abrir projeto").click();
  await expect(button(areas(page), "Canvas & IR")).toHaveAttribute("aria-current", "page");
});

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

test("opens an empty project on Canvas with the design chat and two project areas", async ({ page }) => {
  await expect(areas(page).getByRole("button")).toHaveText(["Canvas & IR", "Code"]);
  await expect(button(page, "Criar tela em branco")).toBeInViewport();
  await expect(page.getByRole("tab", { name: "Chat" })).toHaveAttribute("aria-selected", "true");
  await expect(page.getByRole("region", { name: "Chat do Canvas" })).toBeVisible();
  await expect(prompt(page)).toBeInViewport({ ratio: 1 });
  await review(page, "canvas");
  await button(areas(page), "Code").click();
  await button(tools(page), "Componentes").click();
  await expect(page.getByRole("heading", { name: "Catálogo", exact: true })).toBeVisible();
  await button(areas(page), "Canvas & IR").click();
  await button(canvasTools(page), "Tokens").click();
  await expect(page.getByRole("heading", { name: "Design tokens" })).toBeVisible();
  await button(canvasTools(page), "Canvas").click();
  await expect(prompt(page)).toBeEditable();
});

test("refreshes the project guide and its color swatches when reopening Design Systems", async ({ page }) => {
  const header = page.getByRole("banner");
  const open = async () => {
    await button(header, "shadcn/ui").click();
    await header.getByRole("button", { name: /Gerenciar/ }).click();
  };
  await page.evaluate(() => { window.designGuide = { name: "Café", swatches: ["#ABC", "#0F1213"] }; });
  await open();
  const guide = page.getByRole("region", { name: "Guia do projeto" });
  await expect(guide.getByRole("heading", { name: "Café" })).toBeVisible();
  await expect(guide.getByRole("img", { name: "#0F1213" })).toBeVisible();
  await page.keyboard.press("Escape");
  await page.evaluate(() => { window.designGuide = null; });
  await open();
  await expect(page.getByRole("dialog", { name: "Design Systems" })).toBeVisible();
  await expect(guide).toHaveCount(0);
});

test("registers an npm Design System and uses its exact named import in Code Connect", async ({ page }) => {
  const header = page.getByRole("banner");
  await button(header, "shadcn/ui").click();
  await header.getByRole("button", { name: /Gerenciar/ }).click();
  const manager = page.getByRole("dialog", { name: "Design Systems" });
  await button(manager, "Novo Design System").click();
  await manager.getByLabel("Nome do Design System").fill("Material UI");
  await manager.getByLabel("Especificação").selectOption("npm-package");
  await manager.getByLabel("Prefixo de importação").fill("@mui/material");
  await button(manager, "Criar e ativar").click();
  await expect(manager.getByRole("heading", { name: "Material UI" })).toBeVisible();
  await expect(manager.getByText("Componentes (0)", { exact: true })).toBeVisible();

  await manager.getByLabel("Nome do novo componente do DS").fill("Button");
  await manager.getByLabel("Caminho de importação do componente").fill("@mui/material");
  await manager.getByLabel("Exportação do componente").selectOption("named");
  await expect(manager.getByLabel("Variantes separadas por vírgula")).toHaveValue("");
  const statement = 'import { Button } from "@mui/material";';
  await expect(manager.getByText(statement, { exact: true })).toBeVisible();
  await button(manager, "+ Cadastrar").click();
  await expect(manager.getByText("Componentes (1)", { exact: true })).toBeVisible();
  expect(await page.evaluate(() => window.designSystemRequests)).toMatchObject([
    {
      command: "create_design_system",
      input: { name: "Material UI", spec: "npm-package", packageScope: "@mui/material", cloneFromId: null },
    },
    {
      command: "add_ds_component", id: "custom-ui",
      component: {
        name: "Button", importPath: "@mui/material", exportType: "named", props: [],
        filePath: "", sourcePreview: statement,
      },
    },
  ]);
  await button(manager, "Fechar").click();
  await expect(button(header, "Material UI")).toBeVisible();
  await button(areas(page), "Code").click();
  await button(tools(page), "Code Connect").click();
  await page.getByLabel("Selecionar componente do Design System").selectOption({
    label: "Button · @mui/material (named)",
  });
  await expect(page.getByLabel("Componente React", { exact: true })).toHaveValue("Button");
  await expect(page.getByLabel("Import Path")).toHaveValue("@mui/material");
  await expect(page.getByLabel("Tipo de exportação")).toHaveValue("named");
});

test("keeps drafts, ACP sessions and streamed responses separate", async ({ page }) => {
  const canvas = areas(page).getByRole("button", { name: /^Canvas & IR/ });
  const code = areas(page).getByRole("button", { name: /^Code/ });
  const input = prompt(page);
  const log = page.getByRole("log");
  const model = page.getByRole("button", { name: /modelo-/ });
  await input.fill("Crie um login");
  await page.getByRole("tab", { name: /^Layers/ }).click();
  await expect(input).toBeHidden();
  await page.getByRole("tab", { name: "Chat" }).click();
  await expect(input).toHaveValue("Crie um login");

  await code.click();
  await expect(input).toHaveValue("");
  await input.fill("Revise os imports");
  await canvas.click();
  await expect(input).toHaveValue("Crie um login");
  await input.press("Enter");
  await expect(log).toContainText("Resposta de design");
  await expect(model).toContainText("modelo-design");

  await code.click();
  await expect(input).toHaveValue("Revise os imports");
  await expect(model).toHaveCount(0);
  await expect(log).not.toContainText("Resposta de design");
  await button(page, "Enviar pedido").click();
  await expect(log).toContainText("Resposta de code");
  await expect(model).toContainText("modelo-code");
  await canvas.click();
  await expect(log).toContainText("Resposta de design");
  await expect(log).not.toContainText("Resposta de code");
  await expect(model).toContainText("modelo-design");
  expect(await page.evaluate(() => window.prompts.map(({ mode, prompt }) => [mode, prompt]))).toEqual([
    ["design", "Crie um login"],
    ["code", "Revise os imports"],
  ]);
});

test("Canvas strokes preserve the Figma origin of nested children at any zoom", async ({ page }) => {
  await page.evaluate(() => { window.nestedStrokes = true; });
  await button(page, "Criar tela em branco").click();
  const canvas = page.getByRole("region", { name: /Canvas editor/ });
  await canvas.getByTitle(/Alternar engine|alternar para DOM/).click();
  // Identify the painted layers by their fixture fills, independent of the
  // implementation of the stroke or the canvas interaction overlays.
  const layer = (rgb) => canvas.locator(`div[style*="background-color: rgb(${rgb})"]`);
  const child = layer("255, 0, 255");
  await expect(child).toBeVisible();
  const root = await layer("0, 255, 255").boundingBox();
  const card = await layer("0, 0, 255").boundingBox();
  const action = await child.boundingBox();
  const zoom = root.width / 1040;
  const origin = (node, parent) => [
    Math.round((node.x - parent.x) / zoom),
    Math.round((node.y - parent.y) / zoom),
  ];
  expect(origin(action, card)).toEqual([20, 86]);
  expect(origin(card, root)).toEqual([72, 40]);
  expect(origin(action, root)).toEqual([92, 126]);
});

test("passes the selected Figma frame and design system to Code without sending the draft", async ({ page }) => {
  await button(page, "Criar tela em branco").click();
  await prompt(page).fill("Ajuste a margem do título");
  await button(page, "Implementar").click();
  await expect(button(tools(page), "Figma e prévias")).toHaveCount(0);
  await expect(button(tools(page), "Arquivos")).toHaveAttribute("aria-current", "page");
  await expect(prompt(page)).toHaveValue(/Implemente.*Checkout/);
  const chat = page.getByRole("region", { name: "Chat de Code" });
  await expect(chat.getByRole("checkbox", { name: "Anexar" })).toBeChecked();
  await chat.getByRole("button", { name: "Ver referência do Figma" }).click();
  const figmaDialog = page.getByRole("dialog", { name: /Referência Figma · Checkout/ });
  await expect(figmaDialog).toBeVisible();
  await figmaDialog.getByRole("button", { name: "Fechar prévia" }).click();
  await expect(figmaDialog).toBeHidden();
  await chat.getByTitle("Revisar contexto da seleção").click();
  await expect(chat).toContainText("shadcn/ui · tailwind · radix-ui");
  await expect(chat).toContainText("# Checkout");
  expect(await page.evaluate(() => window.prompts)).toEqual([]);
  await button(page, "Enviar pedido").click();
  await expect(page.getByRole("log")).toContainText("Resposta de code");
  expect(await page.evaluate(() => window.prompts[0])).toMatchObject({
    mode: "code", attachFrameDocId: "design", attachFrameNodeId: "1:1",
  });
  await button(areas(page), "Canvas & IR").click();
  await expect(prompt(page)).toHaveValue("Ajuste a margem do título");
});

test("Code measures an attached selection at 1x and keeps the comparison out of detached prompts", async ({ page }) => {
  await page.evaluate(() => { window.nestedStrokes = true; });
  await button(page, "Criar tela em branco").click();
  await button(page, "Implementar").click();
  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  await browser.getByLabel("URL do servidor local").fill("http://localhost:5173/");
  await button(browser, "Abrir").click();
  await expect(browser.getByRole("img")).toBeVisible();
  expect(await page.evaluate(() => window.browserRequests[0])).toMatchObject({ width: 1040, height: 720 });
  await button(browser, "Inspecionar e corrigir").click();
  await button(browser, "Página inteira").click();
  await expect(prompt(page)).toHaveValue(/compare_preview_to_figma/);
  await expect(prompt(page)).toHaveValue(/Fast Refresh/);
  await expect(prompt(page)).toHaveValue(/autorização antes de recarregar/);
  await page.evaluate(() => {
    window.saveCapture = true;
    const report = { width:1040, height:720, total:748800, above16:1872, pctAbove16:0.25, maeRgb:0.14,
      regions: [{id:"1:3", name:"Action", x:92, y:126, width:180, height:48, above16:1872,pctAbove16:21.667}] };
    window.visualComparison = { initial:{...report,pctAbove16:10,above16:74880}, final:report, checks:2, measurements:[3.5,0.25] };
  });
  await button(page, "Enviar pedido").click();
  const log = page.getByRole("log");
  await expect(log).toContainText("0,25%");
  const reference = await page.evaluate(() => window.prompts.at(-1).visualReference);
  expect(reference).toMatchObject({docId:"design",nodeId:"1:1",width:1040,height:720});
  expect(reference.html).toContain("rgb(255, 0, 255)");
  const action = reference.layers.find((r) => r.id === "1:3");
  expect(action).toMatchObject({ x:92,y:126,width:180,height:48 });
  expect(action.style).toContain("rgb(255, 0, 255)");
  const report = log.getByLabel("Comparação visual com o Figma");
  await expect(report).toContainText("10% → 0,25%");
  await report.locator("summary").click();
  await expect(report).toContainText("Action");
  await expect(report).toContainText("3,5% → 0,25%");
  await expect(report).toContainText("1.872");
  await page.getByRole("region", { name: "Chat de Code" }).getByRole("checkbox", {name:"Anexar"}).uncheck();
  await prompt(page).fill("Confira apenas o console");
  await prompt(page).press("Enter");
  await expect(log.getByText("Resposta de code")).toHaveCount(2);
  expect(await page.evaluate(() => window.prompts.at(-1).visualReference)).toBeFalsy();
});

test("Code chat shows the saved Chrome capture inline and opens it in a lightbox modal", async ({ page }) => {
  await button(page, "Criar tela em branco").click();
  await button(page, "Implementar").click();
  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  await browser.getByLabel("URL do servidor local").fill("http://localhost:5173/");
  await button(browser, "Abrir").click();
  const saved = await browser.getByRole("img").getAttribute("src");
  await page.evaluate(() => {
    const canvas = document.createElement("canvas");
    canvas.width = 1040;
    canvas.height = 720;
    const context = canvas.getContext("2d");
    const reference = canvas.toDataURL();
    context.fillRect(0, 0, 1040, 720);
    window.saveCapture = true;
    window.visualComparison = {
      reference, comparisonImage: canvas.toDataURL(), checks: 0, measurements: [],
      final: { width: 1040, height: 720, total: 748800, above16: 748800, pctAbove16: 100, maeRgb: 255, regions: [] },
    };
  });
  await button(browser, "Inspecionar e corrigir").click();
  await button(browser, "Página inteira").click();
  await button(page, "Enviar pedido").click();
  const log = page.getByRole("log");
  await expect(log).toContainText(".figmify/preview-studio.png");
  const chrome = log.getByRole("img", { name: "Captura do Chrome" });
  const report = log.getByLabel("Comparação visual com o Figma");
  await expect(chrome).toHaveAttribute("src", saved);
  await expect(report).toBeVisible();
  await expect(report).toContainText("100%");
  await log.getByRole("button", { name: /Ampliar captura do Chrome/ }).click();
  const dialog = page.getByRole("dialog", { name: "Captura do Chrome" });
  await expect(dialog).toBeVisible();
  await dialog.getByRole("button", { name: "Fechar prévia" }).click();
  await expect(dialog).toBeHidden();
});

test("manual comparison stays in Navegador with comparison mode controls and never stretches a mismatch into a score", async ({ page }) => {
  await button(page, "Criar tela em branco").click();
  await button(page, "Implementar").click();
  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  await browser.getByLabel("Tamanho da página").selectOption("mobile");
  await browser.getByLabel("URL do servidor local").fill("http://localhost:5173/");
  await button(browser, "Abrir").click();
  await expect(button(browser, "Inspecionar e corrigir")).toBeDisabled();
  await button(browser, "Comparar com Figma").click();
  await expect(tools(page).getByRole("button", { name: /^Navegador/ })).toHaveAttribute("aria-current", "page");
  await expect(browser.getByText("Modo comparação", { exact: true })).toBeVisible();
  await expect(browser.getByLabel("Comparação visual com o Figma")).toHaveCount(0);
  await expect(browser.getByRole("alert")).toContainText("redimensionada para o frame");
  await button(browser, "Usar 1040 × 720").click();
  await expect(browser.getByText("Modo comparação", { exact: true })).toHaveCount(0);
  await expect(button(browser, "Inspecionar e corrigir")).toBeEnabled();
  await button(browser, "Comparar com Figma").click();
  await expect(tools(page).getByRole("button", { name: /^Navegador/ })).toHaveAttribute("aria-current", "page");
  await expect(browser.getByText("Modo comparação", { exact: true })).toBeVisible();
  await review(page, "browser-compare");
  await expect(browser.getByLabel("Comparação visual com o Figma")).toContainText("0%");
  await expect(browser.getByRole("img", { name: "Referência medida do Canvas" })).toBeVisible();
  await expect(browser.getByRole("img", { name: "Captura do Chrome" })).toBeVisible();
  const diff = button(browser, "Diferença");
  await expect(diff).toHaveAttribute("aria-pressed", "false");
  await diff.click();
  await expect(diff).toHaveAttribute("aria-pressed", "true");
  await expect(browser.getByText("Preto indica pixels iguais")).toBeVisible();
  await diff.click();
  await expect(browser.getByLabel("Opacidade do preview")).toBeVisible();
  await button(browser, "Layout").click();
  expect(await page.evaluate(() => window.reportedVisualIssues)).toEqual(["layout"]);
  await expect(prompt(page)).toHaveValue(/Revise alinhamento/);
  await button(browser, "Sair da comparação").click();
  await expect(browser.getByText("Modo comparação", { exact: true })).toHaveCount(0);
  await expect(browser.getByLabel("Comparação visual com o Figma")).toHaveCount(0);
  await expect(browser.getByRole("img", { name: /Página interativa/ })).toBeVisible();
  expect(await page.evaluate(() => window.prompts)).toEqual([]);
});

test("manual and agent comparisons share the Figma reference across themes until the image changes", async ({ page }) => {
  const setImage = (color) => page.evaluate((color) => {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 1;
    const ctx = canvas.getContext("2d");
    ctx.fillStyle = color;
    ctx.fillRect(0, 0, 1, 1);
    const src = canvas.toDataURL();
    window.setFrameImage(src);
    return src;
  }, color);
  await button(page, "Criar tela em branco").click();
  const initial = await setImage("red");
  await button(page, "Implementar").click();
  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  await browser.getByLabel("URL do servidor local").fill("http://localhost:5173/");
  await button(browser, "Abrir").click();
  await button(browser, "Comparar com Figma").click();
  await expect(tools(page).getByRole("button", { name: /^Navegador/ })).toHaveAttribute("aria-current", "page");
  await expect(browser.getByLabel("Comparação visual com o Figma")).toBeVisible();
  const manual = await page.evaluate(() => window.manualReference);
  const selection = { docId: "design", nodeId: "1:1", width: 1040, height: 720 };
  expect(manual).toMatchObject(selection);
  expect(manual.html).toContain(initial);

  await button(page, "Ativar modo escuro").click();
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  await button(page, "Enviar pedido").click();
  const replies = page.getByRole("log").getByText("Resposta de code");
  const agentReference = () => page.evaluate(() => window.prompts.at(-1).visualReference);
  await expect(replies).toHaveCount(1);
  expect(await agentReference()).toMatchObject({ ...selection, html: manual.html });

  const next = await setImage("blue");
  await prompt(page).fill("Confira a nova imagem");
  await prompt(page).press("Enter");
  await expect(replies).toHaveCount(2);
  const changed = await agentReference();
  expect(changed).toMatchObject(selection);
  expect(changed.html).toContain(next);
  expect(changed.html).not.toContain(initial);
});

test("a suspended comparison keeps the live page updating and lets the user retry", async ({ page }) => {
  await button(page, "Criar tela em branco").click();
  await button(page, "Implementar").click();
  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  const compare = button(browser, "Comparar com Figma");
  await browser.getByLabel("URL do servidor local").fill("http://localhost:5173/");
  await button(browser, "Abrir").click();
  await expect(browser.getByRole("img")).toBeVisible();
  await page.evaluate(() => { window.comparisonError = "Medição suspensa por conteúdo em movimento."; });
  await compare.click();
  await expect(browser.getByRole("alert")).toContainText("Medição suspensa");
  await expect(browser.getByText("Modo comparação", { exact: true })).toHaveCount(0);
  const updated = await page.evaluate(() => {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 1;
    window.liveImage = canvas.toDataURL();
    return window.liveImage;
  });
  await expect(browser.getByRole("img")).toHaveAttribute("src", updated);
  await page.evaluate(() => { window.comparisonError = ""; });
  await compare.click();
  await expect(tools(page).getByRole("button", { name: /^Navegador/ })).toHaveAttribute("aria-current", "page");
  await expect(browser.getByText("Modo comparação", { exact: true })).toBeVisible();
  await expect(browser.getByLabel("Comparação visual com o Figma")).toBeVisible();
  await expect(browser.getByText(/Medição suspensa/)).toBeHidden();
  expect(await page.evaluate(() => window.browserRequests.length)).toBe(1);
});

async function openUnstablePreview(page, failures) {
  const start = new Date("2026-01-01T10:00:00Z");
  await page.clock.install({ time: start });
  await page.clock.pauseAt(new Date(start.getTime() + 5000));
  await button(areas(page), "Code").click();
  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  const image = browser.getByRole("img", { name: /Página interativa/ });
  const nextImage = await page.evaluate((count) => {
    window.frameFailures = count;
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 1;
    window.liveImage = canvas.toDataURL();
    return window.liveImage;
  }, failures);
  await browser.getByLabel("URL do servidor local").fill("http://localhost:5173/");
  await button(browser, "Abrir").click();
  await expect(image).toBeVisible();
  const initial = await image.getAttribute("src");
  const actions = () => page.evaluate(() => window.browserActions);
  // Fire at most one interval, regardless of the current retry delay.
  const tick = () => page.clock.fastForward(5000);
  return { browser, image, initial, nextImage, actions, tick };
}

test("recovers the live preview on the third retry without reloading or losing the shared session", async ({ page }) => {
  const { browser, image, initial, nextImage, actions, tick } = await openUnstablePreview(page, 3);
  await prompt(page).fill("Confira o projeto");
  await prompt(page).press("Enter");
  await expect(browser).toContainText("DevTools MCP enviado à sessão");
  await tick();
  await expect(browser.getByRole("status")).toBeVisible();
  await button(tools(page), "Arquivos").click();
  await tick();
  expect(await actions()).toEqual(["frame"]);
  await tools(page).getByRole("button", { name: /^Navegador/ }).click();
  await tick();
  await tick();
  await expect(image).toHaveAttribute("src", initial);
  await tick();
  await expect(image).toHaveAttribute("src", nextImage);
  await expect(browser.getByRole("status")).toBeHidden();
  await expect(browser.getByRole("alert")).toBeHidden();
  await tick();
  expect(await actions()).toEqual(["frame", "frame", "frame", "frame", "frame"]);
  expect(await page.evaluate(() => window.browserRequests)).toHaveLength(1);
  await expect(browser).toContainText("DevTools MCP enviado à sessão");
});

test("stops after three frame retries and lets each manual retry request one fresh image", async ({ page }) => {
  const { browser, image, initial, nextImage, actions, tick } = await openUnstablePreview(page, 5);
  const retry = button(browser, "Tentar novamente");
  for (let i = 0; i < 4; i++) await tick();
  await expect(retry).toBeInViewport();
  await expect(browser.getByRole("alert")).toContainText("Chrome demorou");
  await expect(image).toHaveAttribute("src", initial);
  await tick();
  expect(await actions()).toEqual(["frame", "frame", "frame", "frame"]);
  await page.evaluate(() => {
    window.frameDelay = new Promise((resolve) => { window.releaseFrame = resolve; });
  });
  await retry.click();
  await expect(retry).toBeDisabled();
  await tick();
  await page.evaluate(() => window.releaseFrame());
  await expect(retry).toBeEnabled();
  await tick();
  expect(await actions()).toEqual(["frame", "frame", "frame", "frame", "frame"]);
  await retry.click();
  await expect(image).toHaveAttribute("src", nextImage);
  await expect(retry).toBeHidden();
  await expect(browser.getByRole("alert")).toBeHidden();
  await tick();
  expect(await actions()).toEqual(Array(7).fill("frame"));
  expect(await page.evaluate(() => window.browserRequests)).toHaveLength(1);
});

test("a failed frame keeps queued input and never repeats it", async ({ page }) => {
  const { browser, actions, tick } = await openUnstablePreview(page, 1);
  await page.evaluate(() => {
    window.frameDelay = new Promise((resolve) => { window.releaseFrame = resolve; });
  });
  await tick();
  await browser.getByLabel("Tamanho da página").selectOption("mobile");
  expect(await actions()).toEqual(["frame"]);
  await page.evaluate(() => window.releaseFrame());
  await expect(browser).toContainText("390 × 844");
  await expect(browser.getByRole("status")).toBeHidden();
  await tick();
  expect(await actions()).toEqual(["frame", "resize", "frame"]);
});

test("closing the browser cancels preview recovery and resets the retry budget", async ({ page }) => {
  const { browser, image, actions, tick } = await openUnstablePreview(page, 5);
  await tick();
  await tick();
  await expect(browser.getByRole("status")).toBeVisible();
  await button(browser, "Fechar preview local").click();
  await expect(image).toBeHidden();
  await tick();
  expect(await actions()).toEqual(["frame", "frame"]);
  await button(browser, "Abrir").click();
  await expect(image).toBeVisible();
  for (let i = 0; i < 4; i++) await tick();
  await expect(browser.getByRole("alert")).toBeHidden();
  await expect(browser.getByRole("status")).toBeHidden();
  expect(await actions()).toEqual(Array(6).fill("frame"));
});

test("browses repository files and opens Code Connect inside Code", async ({ page }) => {
  await button(areas(page), "Code").click();
  const files = button(tools(page), "Arquivos");
  await expect(files).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("region", { name: "Chat de Code" })).toBeVisible();
  await button(page, "src").click();
  await button(page, "Card.tsx").click();
  const source = page.getByRole("region", { name: "Conteúdo do arquivo" });
  await expect(source).toContainText("<h1>Produtos</h1>");
  await button(page, "Pedir ao agente").click();
  await expect(prompt(page)).toHaveValue(/src\/Card\.tsx/);
  await expect(prompt(page)).toBeInViewport({ ratio: 1 });
  expect(await page.evaluate(() => window.prompts)).toEqual([]);
  await review(page, "files");

  await button(tools(page), "Code Connect").click();
  await expect(button(areas(page), "Code")).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("searchbox", { name: /Buscar componentes/ })).toBeVisible();
  await review(page, "connect");
  await files.click();
  await expect(source).toBeVisible();
  await expect(prompt(page)).toHaveValue(/src\/Card\.tsx/);

  await button(tools(page), "Code Connect").click();
  await page.getByLabel("Nome ou padrão no Figma").fill("AlertBanner");
  await button(page, "Criar em Code").click();
  await expect(prompt(page)).toHaveValue(/AlertBanner.*shadcn\/ui/);
  expect(await page.evaluate(() => window.prompts)).toEqual([]);
  await review(page, "preview");
});

test("Fast Refresh requires confirmation and keeps the browser and files in sync", async ({ page }) => {
  const command = "pnpm add --ignore-workspace --ignore-pnpmfile --save-dev --save-exact --ignore-scripts @vitejs/plugin-react@4.7.0";
  await page.evaluate((command) => {
    window.fastRefreshPlan = {
      configFile: "vite.config.mjs", createConfig: true, plugin: "@vitejs/plugin-react",
      command, lockFile: "pnpm-lock.yaml", revision: "first",
    };
  }, command);
  await button(areas(page), "Code").click();
  const setup = button(page, "Configurar Fast Refresh");
  await expect(setup).toBeInViewport({ ratio: 1 });
  await button(page, "Dispensar aviso de Fast Refresh").click();
  await expect(setup).toBeHidden();
  await button(areas(page), "Canvas & IR").click();
  await button(areas(page), "Code").click();
  await button(page, "src").click();
  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  await browser.getByLabel("URL do servidor local").fill("http://localhost:5173/");
  await button(browser, "Abrir").click();
  await expect(browser.getByRole("img")).toBeVisible();
  await review(page, "fast-refresh");
  await setup.click();
  const dialog = page.getByRole("dialog", { name: /Fast Refresh/ });
  for (const item of ["Loja", "vite.config.mjs", "package.json", "pnpm-lock.yaml", command]) {
    await expect(dialog).toContainText(item);
  }
  await expect(button(dialog, "Aplicar configuração")).toBeInViewport({ ratio: 1 });
  expect(await dialog.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await review(page, "fast-refresh-dialog");
  await button(dialog, "Cancelar").click();
  await expect(dialog).toBeHidden();
  expect(await page.evaluate(() => window.fastRefreshRequests)).toEqual([]);
  await page.evaluate(() => {
    window.configureDelay = new Promise((resolve) => { window.finishConfiguration = resolve; });
  });
  await setup.click();
  await button(dialog, "Aplicar configuração").click();
  await expect(button(dialog, "Cancelar")).toBeDisabled();
  await page.keyboard.press("Escape");
  await expect(dialog).toBeVisible();
  await page.evaluate(() => window.finishConfiguration());
  await expect(page.getByRole("status")).toContainText("Fast Refresh configurado");
  expect(await page.evaluate(() => window.fastRefreshRequests)).toEqual([{ revision: "first" }]);
  await expect(browser.getByRole("img")).toBeVisible();
  expect(await page.evaluate(() => window.browserActions.filter((a) => a !== "frame"))).toEqual([]);
  expect(await page.evaluate(() => window.browserRequests)).toHaveLength(1);
  await button(tools(page), "Arquivos").click();
  await expect(button(page, "Card.tsx")).toBeVisible();
  await expect(button(page, "vite.config.mjs")).toBeVisible();
});

test("Fast Refresh waits for Code edits and requires a new review after a stale plan", async ({ page }) => {
  await page.evaluate(() => {
    window.permissionRequests = [{ title: "Atualizar dependências?" }];
    window.fastRefreshPlan = {
      configFile: "vite.config.mjs", createConfig: true, plugin: "@vitejs/plugin-react",
      command: "npm install --save-dev @vitejs/plugin-react", lockFile: "package-lock.json", revision: "stale",
    };
  });
  await button(areas(page), "Code").click();
  const setup = button(page, "Configurar Fast Refresh");
  await expect(setup).toBeEnabled();
  await prompt(page).fill("Configure o projeto");
  await prompt(page).press("Enter");
  await expect(button(page, "Permitir uma vez")).toBeVisible();
  await expect(setup).toBeDisabled();
  await page.evaluate(() => {
    window.fastRefreshPlan = {
      configFile: "vite.config.ts", createConfig: false, plugin: "@vitejs/plugin-react-swc",
      command: null, lockFile: null, revision: "updated",
    };
    window.configureError = "O projeto mudou durante a revisão.";
  });
  await button(page, "Permitir uma vez").click();
  await setup.click();
  const dialog = page.getByRole("dialog", { name: /Fast Refresh/ });
  await expect(dialog).toContainText("vite.config.ts");
  await expect(dialog).toContainText("@vitejs/plugin-react-swc");
  await expect(dialog).not.toContainText("npm install");
  await button(dialog, "Aplicar configuração").click();
  await expect(page.getByRole("alert")).toContainText("O projeto mudou");
  await expect(setup).toBeHidden();
  await page.evaluate(() => { window.inspectionError = "Configuração dinâmica. Revise o Vite manualmente."; });
  await button(page, "Verificar novamente").click();
  await expect(page.getByRole("alert")).toContainText("Configuração dinâmica");
  await expect(setup).toBeHidden();
  await page.evaluate(() => {
    window.inspectionError = null;
    window.fastRefreshPlan = null;
  });
  await button(page, "Verificar novamente").click();
  await expect(page.getByRole("alert")).toBeHidden();
  await expect(setup).toBeHidden();
  expect(await page.evaluate(() => window.fastRefreshRequests)).toEqual([{ revision: "updated" }]);
});

test("routes a pending permission to its original chat and blocks simultaneous prompts", async ({ page }) => {
  await page.evaluate(() => { window.permissionRequests = [{ title: "Consultar as camadas?" }]; });
  await prompt(page).fill("Consulte as camadas");
  await prompt(page).press("Enter");
  await expect(button(page, "Permitir uma vez")).toBeVisible();
  await expect(page.getByText("Ver comando completo")).toHaveCount(0);
  await expect(page.getByText("Ver função JavaScript completa")).toHaveCount(0);
  await button(areas(page), "Code").click();
  await prompt(page).fill("Verifique o projeto");
  await expect(button(page, "Enviar pedido")).toBeDisabled();
  await areas(page).getByRole("button", { name: /Canvas & IR.*Permissão/ }).click();
  await button(page, "Permitir uma vez").click();
  await expect(page.getByRole("log")).toContainText("Resposta de design");
  expect(await page.evaluate(() => window.permissionResponses)).toEqual([{
    mode: "design", requestId: "permit-1", optionId: "once",
  }]);
  await button(areas(page), "Code").click();
  await expect(button(page, "Enviar pedido")).toBeEnabled();
});

test("reveals a full command on demand and keeps each permission independent", async ({ page }) => {
  const command = `python3 - <<'PY'\nprint("${"x".repeat(5000)}")\nprint("última linha")\nPY`;
  await page.evaluate((command) => {
    window.permissionRequests = [
      { title: "Ran python3", description: "python3 - …", full_command: command },
      { title: "Ran node", description: "node -e …", full_command: "node -e 'console.log(2)'" },
    ];
  }, command);
  await button(areas(page), "Code").click();
  await prompt(page).fill("Revise a implementação");
  await prompt(page).press("Enter");
  const requests = page.getByRole("alert").locator("section");
  const python = requests.filter({ hasText: "Ran python3" });
  const node = requests.filter({ hasText: "Ran node" });
  const toggle = python.getByText("Ver comando completo");
  const full = page.getByRole("region", { name: "Comando completo" });
  await expect(python.getByText("python3 - …")).toBeVisible();
  await expect(toggle).toBeVisible();
  await expect(full).toHaveCount(0);
  await toggle.click();
  await expect(full).toHaveCount(1);
  expect(await full.textContent()).toBe(command);
  expect(await full.evaluate((el) => el.scrollWidth <= el.clientWidth && el.scrollHeight > el.clientHeight)).toBe(true);
  await full.press("End");
  await expect.poll(() => full.evaluate((el) => el.scrollTop + el.clientHeight >= el.scrollHeight - 1)).toBe(true);
  await toggle.click();
  await expect(full).toHaveCount(0);
  expect(await page.evaluate(() => window.permissionResponses)).toEqual([]);
  await button(node, "Recusar").click();
  await expect(node).toHaveCount(0);
  await button(python, "Permitir uma vez").click();
  await expect(page.getByRole("log")).toContainText("Resposta de code");
  expect(await page.evaluate(() => window.permissionResponses)).toEqual([
    { mode: "code", requestId: "permit-2", optionId: null },
    { mode: "code", requestId: "permit-1", optionId: "once" },
  ]);
});

test("reveals the JavaScript function for one permission without responding to either", async ({ page }) => {
  const source = `() => {\n  const html = "<div>${"x".repeat(5000)}</div>"\n  return html + "última linha"\n}`;
  await page.evaluate((source) => {
    window.permissionRequests = [
      { title: "Ran python3", full_command: "python3 -V" },
      { title: "evaluate_script", description: "function: () => …", full_function: source },
    ];
  }, source);
  await button(areas(page), "Code").click();
  await prompt(page).fill("Inspecione a página");
  await prompt(page).press("Enter");
  const requests = page.getByRole("alert").locator("section");
  const script = requests.filter({ hasText: "evaluate_script" });
  const toggle = script.getByText("Ver função JavaScript completa");
  const full = script.getByRole("region", { name: "Função JavaScript completa" });
  await expect(script.getByText("function: () => …")).toBeVisible();
  await expect(script.getByText("Ver comando completo")).toHaveCount(0);
  await expect(toggle).toBeVisible();
  await expect(full).toHaveCount(0);
  await toggle.click();
  expect(await full.textContent()).toBe(source);
  await expect(page.getByRole("region", { name: "Comando completo" })).toHaveCount(0);
  expect(await page.evaluate(() => window.permissionResponses)).toEqual([]);
  await button(requests.filter({ hasText: "Ran python3" }), "Recusar").click();
  await expect(full).toBeVisible();
  await button(script, "Permitir uma vez").click();
  await expect(page.getByRole("log")).toContainText("Resposta de code");
  expect(await page.evaluate(() => window.permissionResponses)).toEqual([
    { mode: "code", requestId: "permit-1", optionId: null },
    { mode: "code", requestId: "permit-2", optionId: "once" },
  ]);
});

test("navigates a local site without a frame and prepares a DevTools review", async ({ page }) => {
  await button(areas(page), "Code").click();
  await prompt(page).fill("Confira o projeto");
  await prompt(page).press("Enter");
  const log = page.getByRole("log");
  const model = page.getByRole("button", { name: /modelo-code/ });
  await expect(log).toContainText("Resposta de code");
  await expect(model).toBeVisible();
  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  const address = browser.getByRole("textbox", { name: "URL do servidor local" });
  await expect(address).toBeInViewport({ ratio: 1 });
  await review(page, "browser");
  await address.fill("https://example.com:5173");
  await address.press("Enter");
  await expect(browser.getByRole("alert")).toContainText("URL local");
  expect(await page.evaluate(() => window.browserRequests)).toEqual([]);

  const home = "http://localhost:5173/";
  const products = home + "produtos";
  const share = browser.getByRole("checkbox", { name: /Compartilhar/ });
  const warning = browser.getByText(/sem o contexto anterior/);
  await expect(share).toBeChecked();
  await expect(warning).toBeInViewport();
  await share.uncheck();
  await expect(warning).toBeHidden();
  await share.check();
  await browser.getByRole("combobox", { name: "Tamanho da página" }).selectOption("mobile");
  await address.fill(home);
  await button(browser, "Abrir").click();
  await expect(browser.getByRole("img", { name: /Chrome/ })).toBeVisible();
  await expect(model).toBeHidden();
  await expect(log).toContainText("Resposta de code");
  expect(await page.evaluate(() => window.browserRequests)).toEqual([
    { url: home, width: 390, height: 844, share: true },
  ]);
  await address.fill(products);
  await address.press("Enter");
  await browser.getByTitle("Voltar", { exact: true }).click();
  await expect(address).toHaveValue(home);
  await browser.getByTitle("Avançar", { exact: true }).click();
  await expect(address).toHaveValue(products);

  await button(browser, "Inspecionar e corrigir").click();
  await button(browser, "Página inteira").click();
  await expect(prompt(page)).toHaveValue(/Chrome DevTools MCP/);
  await expect(prompt(page)).toHaveValue(/autorização antes de recarregar/);
  expect(await page.evaluate(() => window.prompts.map((p) => p.prompt))).toEqual(["Confira o projeto"]);
  await page.evaluate(() => { window.saveCapture = true; });
  await button(page, "Enviar pedido").click();
  await expect(browser).toContainText("DevTools MCP enviado à sessão");
  await expect(model).toBeVisible();
  await expect(log).toContainText(".figmify/preview-studio.png");
  await expect(log.getByRole("img", { name: "Captura do Chrome" })).toBeVisible();
  await button(browser, "Fechar preview local").click();
  await expect(model).toBeHidden();
  await share.uncheck();
  const chat = page.getByRole("region", { name: "Chat de Code" });
  await chat.getByTitle("Conectar agente", { exact: true }).click();
  await expect(model).toBeVisible();
  await address.fill(home);
  await button(browser, "Abrir").click();
  await expect(browser).toContainText("Chrome isolado");
  await expect(model).toBeVisible();
  await expect(button(browser, "Inspecionar e corrigir")).toBeHidden();
  expect(await page.evaluate(() => window.browserRequests.at(-1).share)).toBe(false);
});

test("distinguishes ACP mode from Manual and confirms Bypass explicitly", async ({ page }) => {
  const chat = page.getByRole("region", { name: "Chat do Canvas" });
  await chat.getByTitle("Conectar agente", { exact: true }).click();
  await chat.getByTitle("Ver detalhes da sessão ACP").click();
  await expect(chat).toContainText("Permissão solicitada Manual");
  await expect(chat).toContainText("Modo anunciado Code (accept-edits)");
  await button(chat, "Configurar").click();

  const dialog = page.getByRole("dialog", { name: "Agente e contexto do projeto" });
  const mode = dialog.getByRole("combobox", { name: "Modo de permissão" });
  const confirm = dialog.getByRole("checkbox", { name: /Confirmo o uso de Bypass/ });
  const save = button(dialog, "Salvar configuração");
  await expect(mode).toHaveValue("manual");
  await expect(mode.getByRole("option")).toHaveText(["Manual", "Edit", "Smart", "Bypass"]);
  await mode.selectOption("bypass");
  await expect(save).toBeDisabled();
  await confirm.scrollIntoViewIfNeeded();
  await review(page, "bypass");
  await confirm.check();
  await expect(save).toBeEnabled();
  await mode.selectOption("edit");
  await expect(confirm).toBeHidden();
  await mode.selectOption("bypass");
  await expect(confirm).not.toBeChecked();
  await confirm.check();
  await save.click();
  await expect(dialog).toBeHidden();
  expect(await page.evaluate(() => window.savedConfigs)).toMatchObject([
    { binary: "devin", args: ["acp"], permissionMode: "bypass" },
  ]);
});

test("migrates a Devin permission flag and never forwards the selector to another agent", async ({ page }) => {
  const settings = page.getByRole("button", { name: "Configurações do Harness ACP e Workspace" });
  await settings.click();
  const mode = page.getByRole("combobox", { name: "Modo de permissão" });
  const args = page.getByLabel("Argumentos", { exact: true });
  const save = button(page, "Salvar configuração");
  await args.fill("acp --sandbox");
  await expect(mode).toBeDisabled();
  await args.fill("acp --cloud");
  await expect(mode).toBeDisabled();
  await args.fill("--permission-mode=dangerous acp");
  await expect(mode).toHaveValue("bypass");
  await expect(save).toBeDisabled();
  await args.fill("--permission-mode smart acp --process-model=in-process");
  await expect(mode).toHaveValue("smart");
  await save.click();
  await expect(mode).toBeHidden();
  expect(await page.evaluate(() => window.savedConfigs[0])).toMatchObject({
    args: ["acp", "--process-model=in-process"], permissionMode: "smart",
  });
  await settings.click();
  await expect(mode).toHaveValue("smart");
  await page.getByLabel("Executável ACP").fill("outro-agente");
  await expect(mode).toBeDisabled();
  await save.click();
  await expect(mode).toBeHidden();
  const config = await page.evaluate(() => window.savedConfigs.at(-1));
  expect(config.binary).toBe("outro-agente");
  expect(config).not.toHaveProperty("permissionMode");
});

test("changing only permissions keeps the browser and transcript but reconnects Code", async ({ page }) => {
  await button(areas(page), "Code").click();
  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  const address = browser.getByRole("textbox", { name: "URL do servidor local" });
  await address.fill("http://localhost:5173/produtos");
  await button(browser, "Abrir").click();
  await expect(browser.getByRole("img", { name: /Chrome/ })).toBeVisible();
  await prompt(page).fill("Revise os produtos");
  await prompt(page).press("Enter");
  await expect(page.getByRole("log")).toContainText("Resposta de code");

  await page.getByRole("button", { name: "Configurações do Harness ACP e Workspace" }).click();
  await page.getByRole("combobox", { name: "Modo de permissão" }).selectOption("edit");
  await button(page, "Salvar configuração").click();
  await expect(page.getByTitle("Conectar agente", { exact: true }).filter({ visible: true })).toBeVisible();
  await expect(address).toHaveValue("http://localhost:5173/produtos");
  await expect(browser.getByRole("img", { name: /Chrome/ })).toBeVisible();
  await expect(page.getByRole("log")).toContainText("Revise os produtos");
  await prompt(page).fill("Confira o console");
  await prompt(page).press("Enter");
  await expect(page.getByRole("button", { name: /modelo-code/ })).toBeVisible();
  await expect(page.getByRole("log").getByText("Resposta de code")).toHaveCount(2);
});

test("opens the browser in isolated mode during a Code turn and upgrades to shared after completion", async ({ page }) => {
  await button(page, "Criar tela em branco").click();
  await page.evaluate(() => {
    window.devServerPlan = {
      repoPath: "/projects/Loja",
      recommendedId: "root:dev",
      warnings: [],
      targets: [
        {
          id: "root:dev",
          name: "dev",
          framework: "vite",
          frameworkLabel: "Vite",
          packageManager: "pnpm",
          scriptName: "dev",
          scriptCommand: "vite",
          displayCommand: "pnpm run dev",
          cwdRelative: "",
          defaultPort: 5173,
          revision: "rev-vite-isolated",
          trusted: true,
          dependenciesInstalled: true,
          portBlocked: false,
        },
      ],
    };
    window.permissionRequests = [{ title: "Editar App.tsx?" }];
  });

  await button(areas(page), "Code").click();
  await button(tools(page), "Iniciar Vite").click();
  await expect(button(tools(page), "Vite · :5173")).toBeVisible();

  await prompt(page).fill("Implemente a página inicial");
  await prompt(page).press("Enter");
  await expect(button(page, "Permitir uma vez")).toBeVisible();

  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  const shareToggle = browser.getByRole("checkbox", { name: /Compartilhar/ });
  await expect(shareToggle).toBeChecked();
  await expect(shareToggle).toBeDisabled();
  await expect(browser.getByRole("status")).toContainText("modo isolado");
  await expect(button(browser, "Abrir")).toBeEnabled();
  await expect(button(browser, "Abrir em modo isolado")).toBeEnabled();

  await button(browser, "Abrir em modo isolado").click();
  await expect(browser.getByRole("img", { name: /Chrome/ })).toBeVisible();
  await expect(browser).toContainText("Chrome isolado");
  expect(await page.evaluate(() => window.browserRequests.at(-1))).toMatchObject({
    url: "http://localhost:5173/",
    share: false,
  });

  // While Code agent is still busy, isolated browser supports manual comparison and closing
  // without disrupting the active turn, while upgrade to shared waits for completion.
  const shareBtn = button(browser, "Compartilhar com Code");
  await expect(shareBtn).toBeDisabled();
  await expect(button(browser, "Inspecionar e corrigir")).toHaveCount(0);
  await expect(button(browser, "Comparar com Figma")).toBeEnabled();
  await button(browser, "Comparar com Figma").click();
  await expect(browser.getByText("Modo comparação", { exact: true })).toBeVisible();
  await button(browser, "Sair da comparação").click();
  await expect(browser.getByRole("img", { name: /Chrome/ })).toBeVisible();

  await button(browser, "Fechar preview local").click();
  await expect(button(browser, "Abrir em modo isolado")).toBeVisible();
  await expect(button(page, "Permitir uma vez")).toBeVisible();

  // Reopen in isolated mode via the URL bar button while still busy, then finish the turn.
  await button(browser, "Abrir").click();
  await expect(browser).toContainText("Chrome isolado");
  await button(page, "Permitir uma vez").click();
  await expect(page.getByRole("log")).toContainText("Resposta de code");

  // Once idle, upgrading to shared attaches Chrome DevTools MCP in-place without relaunching Chrome.
  await expect(shareBtn).toBeEnabled();
  const openCountBeforeUpgrade = await page.evaluate(
    () => window.browserRequests.filter((r) => !r.command).length,
  );
  await shareBtn.click();
  await expect(browser).toContainText("DevTools MCP configurado");
  await expect(shareBtn).toHaveCount(0);
  await expect(button(browser, "Inspecionar e corrigir")).toBeVisible();
  const requestsAfter = await page.evaluate(() => window.browserRequests);
  expect(requestsAfter.filter((r) => !r.command)).toHaveLength(openCountBeforeUpgrade);
  expect(requestsAfter.at(-1)).toEqual({ command: "share_code_browser", id: "browser-1" });

  // Next Code turn automatically negotiates Chrome DevTools MCP on the upgraded tab.
  await prompt(page).fill("Inspecione a página");
  await prompt(page).press("Enter");
  await expect(browser).toContainText("DevTools MCP enviado à sessão");
});

test("blocks manual Figma comparison on an isolated browser while Canvas agent is mutating", async ({ page }) => {
  await button(page, "Criar tela em branco").click();
  await page.evaluate(() => {
    window.permissionRequests = [{ title: "Atualizar camada no Canvas?" }];
  });

  await prompt(page).fill("Ajuste o cabeçalho no Canvas");
  await prompt(page).press("Enter");
  await expect(button(page, "Permitir uma vez")).toBeVisible();

  await button(areas(page), "Code").click();
  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  await browser.getByLabel("URL do servidor local").fill("http://localhost:5173/");
  await button(browser, "Abrir").click();
  await expect(browser).toContainText("Chrome isolado");
  await expect(button(browser, "Comparar com Figma")).toBeDisabled();
  await expect(button(browser, "Compartilhar com Code")).toBeDisabled();
  await expect(button(browser, "Fechar preview local")).toBeEnabled();

  await areas(page).getByRole("button", { name: /Canvas & IR.*Permissão/ }).click();
  await button(page, "Permitir uma vez").click();
  await expect(page.getByRole("log")).toContainText("Resposta de design");

  await button(areas(page), "Code").click();
  await expect(button(browser, "Comparar com Figma")).toBeEnabled();
  await expect(button(browser, "Compartilhar com Code")).toBeEnabled();
});

test("selects Claude Code and Codex with one-time npx confirmation and Bypass gating", async ({ page }) => {
  const settings = page.getByRole("button", { name: "Configurações do Harness ACP e Workspace" });
  await settings.click();
  const dialog = page.getByRole("dialog", { name: "Agente e contexto do projeto" });
  const save = button(dialog, "Salvar configuração");

  await dialog.getByRole("radio", { name: /Claude Code/ }).check();
  await expect(dialog).toContainText("npx -y @agentclientprotocol/claude-agent-acp@0.119.2");
  await expect(dialog).toContainText("CLI local detectada");
  const binaryInput = dialog.getByLabel("Executável ACP");
  await binaryInput.fill("/opt/bin/claude-agent-acp");
  await expect(dialog).toContainText("Executável manual");
  await expect(dialog).not.toContainText("Via npx");
  await expect(save).toBeEnabled();
  await binaryInput.fill("");
  await expect(dialog).toContainText("Via npx (@agentclientprotocol/claude-agent-acp@0.119.2)");
  const claudeNpx = dialog.getByRole("checkbox", {
    name: "Confirmo executar @agentclientprotocol/claude-agent-acp@0.119.2 via npx",
  });
  await expect(save).toBeDisabled();
  await claudeNpx.check();
  await expect(save).toBeEnabled();
  await save.click();
  await expect(dialog).toBeHidden();
  expect(await page.evaluate(() => window.savedConfigs.at(-1))).toMatchObject({
    provider: "claude_code",
    binary: "",
    args: [],
    permissionMode: "manual",
    approveNpxFallback: true,
  });

  await settings.click();
  await expect(dialog).toContainText("já aprovado para execução via npx");
  await expect(claudeNpx).toHaveCount(0);
  await expect(save).toBeEnabled();

  await dialog.getByRole("radio", { name: /Codex/ }).check();
  await expect(dialog).toContainText("npx -y @agentclientprotocol/codex-acp@2.16.1");
  const codexNpx = dialog.getByRole("checkbox", {
    name: "Confirmo executar @agentclientprotocol/codex-acp@2.16.1 via npx",
  });
  await dialog.getByRole("combobox", { name: "Modo de permissão" }).selectOption("bypass");
  const bypassConfirm = dialog.getByRole("checkbox", { name: /Confirmo o uso de Bypass/ });
  await expect(save).toBeDisabled();
  await codexNpx.check();
  await expect(save).toBeDisabled();
  await bypassConfirm.check();
  await expect(save).toBeEnabled();
  await save.click();
  await expect(dialog).toBeHidden();
  expect(await page.evaluate(() => window.savedConfigs.at(-1))).toMatchObject({
    provider: "codex",
    binary: "",
    args: [],
    permissionMode: "bypass",
    approveNpxFallback: true,
  });
});

test("changes session model inline, updates the composer and persists it to settings", async ({ page }) => {
  await button(areas(page), "Code").click();
  const chat = page.getByRole("region", { name: "Chat de Code" });
  await chat.getByTitle("Conectar agente", { exact: true }).click();
  await chat.getByTitle("Ver detalhes da sessão ACP").click();

  await chat.getByRole("combobox", { name: "Alterar Modelo" }).selectOption("modelo-pro");
  await expect(chat.getByRole("heading", { name: "Modelo Pro" })).toBeVisible();
  await chat.getByRole("combobox", { name: "Alterar Esforço" }).selectOption("high");
  await chat.getByRole("checkbox", { name: "Alterar Modo rápido" }).check();

  expect(await page.evaluate(() => window.configOptionRequests)).toEqual([
    { mode: "code", configId: "model", value: "modelo-pro" },
    { mode: "code", configId: "effort", value: "high" },
    { mode: "code", configId: "fast", value: true },
  ]);

  await button(chat, "Configurar").click();
  const dialog = page.getByRole("dialog", { name: "Agente e contexto do projeto" });
  await expect(dialog.getByLabel(/Modelo solicitado/)).toHaveValue("modelo-pro");
  await dialog.getByRole("button", { name: "Fechar configurações" }).click();
  await expect(dialog).toBeHidden();

  await chat.getByTitle("Desconectar agente", { exact: true }).click();
  await chat.getByTitle("Conectar agente", { exact: true }).click();
  await chat.getByTitle("Voltar à conversa").click();
  await expect(chat.getByTitle("Configurar agente")).toContainText("Modelo Pro");
});

test("keeps chat header, session panel and Tokens free of Devin labels for Claude Code and Codex", async ({ page }) => {
  const settings = page.getByRole("button", { name: "Configurações do Harness ACP e Workspace" });
  const cases = [
    {
      label: /Claude Code/,
      name: "Claude Code",
      inventory: "Claude Code local",
      npxConfirm: "Confirmo executar @agentclientprotocol/claude-agent-acp@0.119.2 via npx",
    },
    {
      label: /Codex/,
      name: "Codex",
      inventory: "Codex local",
      npxConfirm: "Confirmo executar @agentclientprotocol/codex-acp@2.16.1 via npx",
    },
  ];

  await button(areas(page), "Code").click();
  for (const agent of cases) {
    await settings.click();
    const dialog = page.getByRole("dialog", { name: "Agente e contexto do projeto" });
    await dialog.getByRole("radio", { name: agent.label }).check();
    await dialog.getByRole("checkbox", { name: agent.npxConfirm }).check();
    await button(dialog, "Salvar configuração").click();
    await expect(dialog).toBeHidden();

    const chat = page.getByRole("region", { name: "Chat de Code" });
    await chat.getByTitle("Conectar agente", { exact: true }).click();
    await expect(chat.getByTitle("Configurar agente")).toContainText(agent.name);
    await expect(chat.getByTitle("Configurar agente")).not.toContainText("Devin");

    await chat.getByTitle("Ver detalhes da sessão ACP").click();
    await expect(chat).toContainText(agent.inventory);
    await expect(chat).not.toContainText("Devin");
    await chat.getByTitle("Voltar à conversa").click();

    await button(areas(page), "Canvas & IR").click();
    await button(canvasTools(page), "Tokens").click();
    const tokensView = page.getByRole("region", { name: "Design Tokens e integração com Design System" });
    await expect(tokensView).toBeVisible();
    await expect(tokensView).not.toContainText("Devin");
    await button(tokensView, "Configurar com agente").click();
    const canvasChat = page.getByRole("region", { name: "Chat do Canvas" });
    await expect(canvasChat).toBeVisible();
    await expect(canvasChat).toContainText("Configure tokens com o agente");
    await expect(canvasChat).not.toContainText("Devin");
    await button(tokensView, "Ocultar agente").click();
    await areas(page).getByRole("button", { name: /^Code/ }).click();
    await button(tools(page), "Arquivos").click();
  }
});

test("marks a baseline and prepares a focused Code update only on request", async ({ page }) => {
  await button(page, "Criar tela em branco").click();
  await button(page, "Marcar baseline").click();
  await expect.poll(() => page.evaluate(() => window.testBaseline)).toEqual({ docId: "design", nodeId: "1:1" });
  await page.evaluate(() => {
    window.testDelta.changed = [{ id: "1:2", path: "Checkout / Total", fields: [{ field: "width", before: 42, after: 48 }] }];
  });
  await button(page, "Implementar").click();
  const dialog = page.getByRole("dialog", { name: "Comparar alterações" });
  await expect(dialog).toContainText("42 → 48");
  await button(dialog, "Cancelar").click();
  await expect(dialog).toBeHidden();
  await button(page, "Implementar em Code").click();
  await button(dialog, "Usar só alterações").click();
  await expect(prompt(page)).toHaveValue(/Atualize.*Checkout/);
  await expect(page.getByText("Atualizar só alterações do baseline")).toBeVisible();
  expect(await page.evaluate(() => window.prompts)).toEqual([]);
  await button(page, "Enviar pedido").click();
  await expect.poll(() => page.evaluate(() => window.prompts[0])).toMatchObject({
    mode: "code", taskKind: "design_diff", attachFrameDocId: "design", attachFrameNodeId: "1:1",
  });
});
