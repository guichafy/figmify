import { test, expect, holdAnswer, origin, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (container, name) => container.getByRole("button", { name, exact: true });
const read = (page, name) => page.evaluate((key) => window[key], name);
const dialog = (page) => page.getByRole("dialog", { name: "Começar pelas telas do design" });
const queue = (page) => page.getByRole("region", { name: "Telas em sequência" });
const applied = async (page) => (await read(page, "designStartRequests")).filter(({ command }) => command === "apply_design_start");
const requests = async (page) => (await read(page, "prompts")).map(({ prompt, attachFrameNodeId }) => [attachFrameNodeId, prompt.match(/src\/pages\/\w+\.tsx/)?.[0]]);

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.goto(origin);
  await page.evaluate(() => {
    window.designPlan = {
      screens: [["9:1", "Dashboard"], ["9:2", "Tables"], ["9:3", "Sign In"]].map(([nodeId, name]) => ({
        docId: "doc", nodeId, name, path: `/${name.toLowerCase().replace(" ", "-")}`, file: `src/pages/${name.replace(" ", "")}.tsx`,
      })),
      look: {
        light: true, adjusted: 1, css: ":root {\n  --background: #FAFAF9;\n}\n",
        colors: {
          "--background": "#FAFAF9", "--foreground": "#171717", "--primary": "#F97316", "--primary-foreground": "#000000",
          "--card": "#FFFFFF", "--card-foreground": "#09090B", "--border": "#E5E5E5",
        },
      },
    };
    window.mockTokensBundle = {
      tokens: [{
        id: "1", name: "Brand Color/Primary", cssVar: "--brand-color-primary", collection: "Cores", tokenType: "color", value: "#F97316",
        sourceKind: "figma_variable", modeValues: {}, inUse: true,
      }],
      observedTokens: [], dtcgJson: "{}", cssVariables: "", tailwindTheme: "",
    };
  });
});

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await read(page, "unexpectedCommands")).toEqual([]);
});

async function importDesign(page) {
  await page.getByRole("button", { name: /^Importar do Figma/ }).click();
  await page.evaluate(() => { window.dialogPath = "/downloads/Painel.fig"; });
  await page.getByRole("button", { name: /^Arquivo do Figma/ }).click();
  await page.evaluate(() => { window.dialogPath = "/projects"; });
  await page.getByLabel("Local da nova pasta").click();
  await button(page, "Criar projeto").click();
  await expect(page.getByTitle("Trocar repositório de código · /projects/Painel")).toBeVisible();
}

const implement = (page) => dialog(page).getByLabel(/^Implementar as páginas marcadas/);

test("the chosen screens and the colors go to the app in one step", async ({ page }) => {
  await importDesign(page);
  await expect(dialog(page).getByRole("checkbox", { name: /^(Dashboard|Tables|Sign In)/ })).toHaveCount(3);
  await expect(dialog(page)).toContainText("O app abre no modo claro. Uma cor foi ajustada para o texto ficar legível.");
  await expect(dialog(page).getByRole("list", { name: "Cores do design" })).toContainText("Principal #F97316");
  await dialog(page).getByText("Ver src/styles/theme.css").click();
  await expect(dialog(page).getByLabel("Conteúdo de src/styles/theme.css")).toContainText("--background: #FAFAF9;");
  await expect(implement(page)).not.toBeChecked();

  await dialog(page).getByLabel(/^Tables/).uncheck();
  await button(dialog(page), "Aplicar ao app").click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(page.getByText("2 páginas criadas no app, com as cores do design.")).toBeVisible();
  const [request] = await applied(page);
  expect(request.screens).toEqual([{ docId: "doc", nodeId: "9:1" }, { docId: "doc", nodeId: "9:3" }]);
  expect(request.mappings.map(({ figmaTokenName, codeToken }) => [figmaTokenName, codeToken])).toEqual([["Brand Color/Primary", "--primary"]]);
  expect(await read(page, "prompts")).toEqual([]);
  await expect(queue(page)).toHaveCount(0);
});

test("skipping writes nothing, and other projects are not asked", async ({ page }) => {
  await importDesign(page);
  await button(dialog(page), "Pular").click();
  await expect(dialog(page)).toHaveCount(0);
  expect(await applied(page)).toEqual([]);

  await page.evaluate(() => { window.designStartRequests = []; });
  await button(page, "Projetos").click();
  await page.getByRole("button", { name: /^Em branco/ }).click();
  await page.getByLabel("Nome do projeto").fill("Vitrine");
  await page.getByLabel("Local da nova pasta").click();
  await button(page, "Criar projeto").click();
  await expect(page.getByTitle("Trocar repositório de código · /projects/Vitrine")).toBeVisible();
  expect(await read(page, "designStartRequests")).toEqual([]);
});

test("the colors stay out when they are not wanted, and an error keeps the choices", async ({ page }) => {
  await page.evaluate(() => { window.designStartError = "Invalid input: O arquivo src/App.tsx já foi alterado. Nada mudou no projeto."; });
  await importDesign(page);
  const apply = button(dialog(page), "Aplicar ao app");
  await button(dialog(page), "Desmarcar todas").click();
  await expect(implement(page)).toBeDisabled();
  await dialog(page).getByLabel("Usar as cores e o modo do design no app").uncheck();
  await expect(apply).toBeDisabled();
  await button(dialog(page), "Marcar todas").click();
  await apply.click();
  await expect(dialog(page).getByRole("alert")).toHaveText("O arquivo src/App.tsx já foi alterado. Nada mudou no projeto.");
  await page.evaluate(() => { window.designStartError = null; });
  await apply.click();
  await expect(dialog(page)).toHaveCount(0);
  const [, last] = await applied(page);
  expect([last.screens.length, last.mappings]).toEqual([3, null]);
});

test("a design without screens or colors asks nothing", async ({ page }) => {
  await page.evaluate(() => { window.designPlan = null; });
  await importDesign(page);
  await expect.poll(async () => (await read(page, "designStartRequests"))?.length).toBe(1);
  await expect(dialog(page)).toHaveCount(0);
});

test("the agent writes the screens one by one, after the install", async ({ page }) => {
  await page.evaluate(() => { window.installSteps = ["wait"]; });
  await importDesign(page);
  await implement(page).check();
  await expect(dialog(page)).toContainText("São 3 pedidos ao agente em Code.");
  await page.evaluate(() => { window.replyHold = new Promise((resolve) => { window.finishReply = resolve; }); });
  await button(dialog(page), "Aplicar ao app").click();
  await expect(queue(page).getByRole("status")).toHaveText("Aguardando a instalação · 1 de 3 · Dashboard");
  expect(await read(page, "prompts")).toEqual([]);

  await page.evaluate(() => window.finishInstall());
  await expect(queue(page).getByRole("status")).toHaveText("Implementando 1 de 3 · Dashboard");
  await expect.poll(() => requests(page)).toEqual([["9:1", "src/pages/Dashboard.tsx"]]);
  await page.evaluate(() => { window.replyHold = null; window.finishReply(); });
  await expect(queue(page).getByRole("status")).toHaveText("3 telas enviadas ao agente");
  expect(await requests(page)).toEqual([["9:1", "src/pages/Dashboard.tsx"], ["9:2", "src/pages/Tables.tsx"], ["9:3", "src/pages/SignIn.tsx"]]);
  await button(queue(page), "Fechar").click();
  await expect(queue(page)).toHaveCount(0);
});

test("stopping during connection sends nothing until the first screen is resumed", async ({ page }) => {
  await importDesign(page);
  await implement(page).check();
  const connection = await holdAnswer(page, "acp_connect");
  await button(dialog(page), "Aplicar ao app").click();
  await connection.held();
  await button(queue(page), "Parar").click();
  await connection.release();
  await expect(queue(page).getByRole("status")).toHaveText("Parou em 1 de 3 · Dashboard");
  expect(await requests(page)).toEqual([]);

  await page.evaluate(() => { window.replyHold = new Promise((resolve) => { window.finishReply = resolve; }); });
  await button(queue(page), "Continuar").click();
  await expect.poll(() => requests(page)).toEqual([["9:1", "src/pages/Dashboard.tsx"]]);
  await page.evaluate(() => { window.replyHold = null; window.finishReply(); });
  await expect(queue(page).getByRole("status")).toHaveText("3 telas enviadas ao agente");
  expect(await requests(page)).toEqual([["9:1", "src/pages/Dashboard.tsx"], ["9:2", "src/pages/Tables.tsx"], ["9:3", "src/pages/SignIn.tsx"]]);
});

test("resuming before connection completes keeps the new request running", async ({ page }) => {
  await importDesign(page);
  await implement(page).check();
  const connection = await holdAnswer(page, "acp_connect");
  await button(dialog(page), "Aplicar ao app").click();
  await connection.held();
  await button(queue(page), "Parar").click();
  await button(queue(page), "Continuar").click();
  expect(await requests(page)).toEqual([]);
  await connection.release();
  await expect(queue(page).getByRole("status")).toHaveText("3 telas enviadas ao agente");
  expect(await requests(page)).toEqual([["9:1", "src/pages/Dashboard.tsx"], ["9:2", "src/pages/Tables.tsx"], ["9:3", "src/pages/SignIn.tsx"]]);
});

test("installation retries wait three seconds after each refusal and stop on request", async ({ page }) => {
  await importDesign(page);
  await implement(page).check();
  const start = new Date("2026-01-01T10:00:00Z");
  await page.clock.install({ time: start });
  await page.clock.pauseAt(new Date(start.getTime() + 5000));
  const refusal = "Aguarde a instalação das dependências para enviar o pedido.";
  await page.evaluate((message) => {
    window.agentError = message;
    Object.defineProperty(window, "replyHold", { get: () => new Promise((resolve) => setTimeout(resolve, 25)) });
  }, refusal);
  await button(dialog(page), "Aplicar ao app").click();
  await expect.poll(() => requests(page)).toHaveLength(1);
  await page.clock.fastForward(25);
  await expect(page.getByText(refusal)).toHaveCount(1);
  await page.clock.fastForward(2999);
  expect(await requests(page)).toHaveLength(1);
  await page.clock.fastForward(1);
  await expect.poll(() => requests(page)).toHaveLength(2);
  await page.clock.fastForward(25);
  await expect(page.getByText(refusal)).toHaveCount(2);
  await button(queue(page), "Parar").click();
  await page.clock.fastForward(1000);
  await button(queue(page), "Continuar").click();
  await expect.poll(() => requests(page)).toHaveLength(3);
  await page.clock.fastForward(25);
  await expect(page.getByText(refusal)).toHaveCount(3);
  // The timer from the previous attempt would expire during this interval.
  await page.clock.fastForward(2999);
  expect(await requests(page)).toHaveLength(3);
  await button(queue(page), "Parar").click();
  await page.clock.fastForward(6000);
  expect(await requests(page)).toHaveLength(3);
  await expect(queue(page).getByRole("status")).toHaveText("Parou em 1 de 3 · Dashboard");
});

test("the sequence stops when asked or when a request fails, and continues from there", async ({ page }) => {
  await importDesign(page);
  await implement(page).check();
  await page.evaluate(() => { window.replyHold = new Promise(() => {}); });
  await button(dialog(page), "Aplicar ao app").click();
  await expect.poll(() => requests(page)).toHaveLength(1);
  await button(queue(page), "Parar").click();
  await expect(queue(page).getByRole("status")).toHaveText("Parou em 1 de 3 · Dashboard");
  await expect(queue(page).getByRole("alert")).toHaveCount(0);
  expect(await requests(page)).toHaveLength(1);

  await page.evaluate(() => { window.replyHold = null; window.agentError = "Conexão encerrada"; });
  await button(queue(page), "Continuar").click();
  await expect(queue(page).getByRole("alert")).toHaveText("Conexão encerrada");
  await expect(queue(page).getByRole("progressbar")).toHaveJSProperty("value", 0);
  expect(await requests(page)).toHaveLength(2);

  await page.evaluate(() => { window.agentError = null; });
  await button(queue(page), "Continuar").click();
  await expect(queue(page).getByRole("status")).toHaveText("3 telas enviadas ao agente");
  expect(await requests(page)).toHaveLength(5);
});

test("the choices fit in the smallest window", async ({ page }) => {
  await page.setViewportSize({ width: 1100, height: 700 });
  await page.evaluate(() => {
    const [first] = window.designPlan.screens;
    window.designPlan.screens = Array.from({ length: 30 }, (_, index) => ({ ...first, nodeId: `8:${index}`, name: `Tela ${index}`, path: `/tela-${index}` }));
  });
  await importDesign(page);
  await expect(dialog(page)).toContainText("O arquivo tem 30 telas, e as 12 primeiras estão marcadas.");
  await expect(button(dialog(page), "Aplicar ao app")).toBeInViewport();
  await implement(page).scrollIntoViewIfNeeded();
  await expect(implement(page)).toBeInViewport();
});
