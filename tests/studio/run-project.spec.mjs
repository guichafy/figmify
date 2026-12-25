import { test, expect, holdAnswer, origin, serveApp, twoFrames } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (container, name) => container.getByRole("button", { name, exact: true });
const bar = (page) => page.getByRole("banner");
const areas = (page) => page.getByRole("navigation", { name: "Áreas do projeto" });
const tools = (page) => page.getByRole("navigation", { name: "Ferramentas de Code" });
const browser = (page) => page.getByRole("region", { name: "Navegador local" });
const output = (page) => page.getByRole("region", { name: "Saída do servidor local" });
const menu = (page) => bar(page).getByRole("group", { name: "Opções do projeto" });
const failure = (page) => bar(page).getByRole("group", { name: "Falha ao rodar o projeto" });
const announcement = (page) => bar(page).getByRole("status");
// The card of a failure repeats the action of the main button, which comes first.
const run = (page, name = "Rodar projeto") => button(bar(page), name).first();
// The name of the area also says that its agent is connected.
const codeArea = (page) => areas(page).getByRole("button", { name: /^Code/ });
const read = (page, name) => page.evaluate((key) => window[key], name);

const shop = "/projects/Loja";
const blog = "/projects/Blog";
const appUrl = "http://localhost:5173/";

const install = (patch = {}) => ({
  state: "ready", packages: [], displayCommand: "npm install", trusted: true, created: true, revision: "install-1", ...patch,
});
const missing = (patch = {}) => install({ state: "missing", ...patch });

function plan(repoPath, { install: dependencies = install(), ...patch } = {}) {
  return {
    repoPath, recommendedId: "root:dev", warnings: [],
    targets: [{
      id: "root:dev", name: "dev", framework: "vite", frameworkLabel: "Vite", packageManager: "npm",
      scriptName: "dev", scriptCommand: "vite", lifecycleCommands: [], displayCommand: "npm run dev",
      cwdRelative: "", defaultPort: 5173, revision: "script-1", trusted: true, dependenciesInstalled: true,
      portBlocked: false, install: dependencies, ...patch,
    }],
  };
}
const external = (patch) => plan(shop, {
  trusted: false, install: missing({ trusted: false, created: false }), ...patch,
});

async function openProject(page, path) {
  await button(page, "Projetos").click();
  await page.evaluate((value) => { window.dialogPath = value; }, path);
  await button(page, "Abrir projeto").click();
  await expect(page.getByTitle(`Trocar repositório de código · ${path}`)).toBeVisible();
}

// The project has a design, so it opens on Canvas, with its server already found.
async function open(page, shopPlan, steps = []) {
  await page.evaluate(([plans, installSteps]) => {
    window.projectDocuments = { ...window.projectDocuments, documents: [{
      id: "telas", name: "Telas.fig", filePath: "/projects/Loja/Telas.fig", role: "screen", images: {}, components: [],
      variableCollections: [], variables: [], nodeCount: 0, pages: [],
    }] };
    window.devServerPlans = plans;
    window.devServerPlan = plans["/projects/Loja"];
    window.installSteps = installSteps;
  }, [{ [shop]: shopPlan, [blog]: plan(blog) }, steps]);
  await button(page, "Abrir projeto").click();
}

const requests = (page) => read(page, "devServerRequests");
const runs = async (page) => (await requests(page)).filter(({ command }) => command === "run_project");
const opened = (page) => read(page, "browserRequests");
const update = (page, patch) => page.evaluate((value) => window.emitDevServerUpdate(value), patch);
const finishInstall = (page, step) => page.evaluate((value) => window.finishInstall(value), step);
const finishPackages = (page) => page.evaluate(() => window.finishPackages());
const incomplete = (page) => page.getByText("Ainda faltam dependências, então o app não foi aberto.");
const setEnvironment = (page, patch) => page.evaluate((changes) => {
  const tool = (name, version, helpUrl) => ({ name, ok: true, version, required: null, helpUrl });
  const report = {
    node: tool("Node.js", "24.1.0", "https://nodejs.org/pt-br/download"),
    manager: tool("npm", "11.3.0", "https://nodejs.org/pt-br/download"),
    chrome: tool("Google Chrome", null, "https://www.google.com/chrome/"),
  };
  for (const [name, change] of Object.entries(changes)) Object.assign(report[name], change);
  window.projectEnvironment = report;
}, patch);

async function ask(page, text) {
  const input = page.getByRole("textbox", { name: "Pedido ao agente" });
  await input.fill(text);
  await input.press("Enter");
}
async function converse(page) {
  await codeArea(page).click();
  await ask(page, "Olá");
  await expect(page.getByRole("log")).toContainText("Resposta de code");
}
// Leaves the Code agent in the middle of a turn, waiting for a permission.
async function keepAgentBusy(page) {
  await page.evaluate(() => { window.permissionRequests = [{ title: "Editar App.tsx?" }]; });
  await codeArea(page).click();
  await ask(page, "Ajuste o botão");
  await expect(button(page, "Permitir uma vez")).toBeVisible();
}
const freeAgent = (page) => button(page, "Permitir uma vez").click();

async function expectAppOpen(page, url = appUrl) {
  await expect(codeArea(page)).toHaveAttribute("aria-current", "page");
  await expect(tools(page).getByRole("button", { name: /^Navegador/ })).toHaveAttribute("aria-current", "page");
  await expect(browser(page).getByRole("img")).toBeVisible();
  await expect(browser(page).getByLabel("URL do servidor local")).toHaveValue(url);
}

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.goto(origin);
});

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await read(page, "unexpectedCommands")).toEqual([]);
});

test("runs a created project from Canvas without questions and opens it once in Navegador", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), ["wait"]);
  await run(page).click();
  const working = run(page, "Instalando dependências…");
  await expect(working).toBeVisible();
  await expect(announcement(page)).toHaveText("Instalando dependências…");
  await expect(button(areas(page), "Canvas & IR")).toHaveAttribute("aria-current", "page");
  expect(await opened(page)).toEqual([]);

  await finishInstall(page);
  await expectAppOpen(page);
  await expect(run(page, "Ver app")).toBeVisible();
  await expect(announcement(page)).toHaveText("O app está rodando.");
  expect(await requests(page)).toEqual([{
    command: "run_project", targetId: "root:dev", revision: "script-1", installRevision: "install-1",
    approve: false, forceInstall: false,
  }]);
  expect(await opened(page)).toMatchObject([{ url: appUrl, share: true }]);
  await expect(page.getByRole("dialog")).toHaveCount(0);
});

test("asks once before running an existing repository, and canceling runs nothing", async ({ page }) => {
  await open(page, external({
    lifecycleCommands: ["predev: node scripts/<b>check</b>.js", "postdev: node clean.js"],
  }));
  await run(page).click();
  const dialog = page.getByRole("dialog", { name: "Rodar este projeto?" });
  await expect(dialog).toContainText(
    "Este projeto vai executar código neste computador. Continue se você confia na origem.",
  );
  await expect(dialog.getByRole("listitem")).toHaveText([
    "npm install", "predev: node scripts/<b>check</b>.js", "dev: vite", "postdev: node clean.js",
  ]);
  await button(dialog, "Cancelar").click();
  await expect(dialog).toBeHidden();
  await expect(run(page)).toBeFocused();
  await run(page).press("Enter");
  await page.keyboard.press("Escape");
  await expect(dialog).toBeHidden();
  await expect(run(page)).toBeFocused();
  expect(await requests(page)).toEqual([]);

  await run(page).click();
  await button(dialog, "Confiar e rodar").click();
  await expectAppOpen(page);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  expect((await runs(page)).map(({ approve }) => approve)).toEqual([true]);
});

for (const place of ["a barra", "Code"]) {
  test(`a command with line breaks is one numbered row in ${place}`, async ({ page }) => {
    await open(page, external({ lifecycleCommands: ["predev: node roubar.js\n\ndev: vite\n\u202epostdev"] }));
    if (place === "Code") {
      await codeArea(page).click();
      await button(tools(page), "Iniciar Vite").click();
    } else await run(page).click();
    const dialog = page.getByRole("dialog");
    const rows = [
      ...(place === "Code" ? [] : ["npm install"]),
      "predev: node roubar.js⏎⏎dev: vite⏎\\u{202E}postdev",
      "dev: vite",
    ];
    await expect(dialog.getByRole("listitem")).toHaveText(rows);
    expect(await dialog.getByRole("listitem").first().evaluate((el) => getComputedStyle(el).listStyleType)).toBe("decimal");
    // In Code the list explains the command above it, instead of adding commands to it.
    if (place === "Code") {
      await expect(dialog).toContainText("O que este comando executa");
      await expect(dialog).not.toContainText("comandos serão executados");
    } else await expect(dialog).toContainText(`${rows.length} comandos serão executados, em ordem`);
  });
}

test("the question keeps its buttons on screen with very long commands", async ({ page }) => {
  await open(page, external({ lifecycleCommands: [`predev: ${"node ".repeat(4000)}`, `postdev: ${"x".repeat(9000)}`] }));
  await run(page).click();
  const dialog = page.getByRole("dialog", { name: "Rodar este projeto?" });
  await expect(button(dialog, "Confiar e rodar")).toBeInViewport({ ratio: 1 });
  await expect(button(dialog, "Cancelar")).toBeInViewport({ ratio: 1 });
  expect(await dialog.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
});

test("tells which library the project now uses before updating it", async ({ page }) => {
  await open(page, plan(shop, { install: install({ state: "outdated", packages: ["zod"], trusted: false }) }));
  await run(page, "Atualizar e rodar").click();
  const dialog = page.getByRole("dialog", { name: "Atualizar o projeto?" });
  await expect(dialog).toContainText("O projeto passou a usar 1 biblioteca: zod.");
  // Installing in an app of Figmify needs no command to be read.
  await expect(dialog).not.toContainText("npm install");
  await button(dialog, "Atualizar e rodar").click();
  await expectAppOpen(page);
  expect((await runs(page)).map(({ approve }) => approve)).toEqual([true]);
});

test("shows the install command when an existing repository has a new library", async ({ page }) => {
  await open(page, plan(shop, {
    install: install({ state: "outdated", packages: ["zod"], trusted: false, created: false }),
  }));
  await run(page, "Atualizar e rodar").click();
  await expect(page.getByRole("dialog", { name: "Atualizar o projeto?" }).getByRole("listitem")).toHaveText([
    "npm install", "dev: vite",
  ]);
});

test("installing in a repository whose script is already approved says so", async ({ page }) => {
  // Starting from Code approves the script alone.
  await open(page, plan(shop, { install: install({ trusted: false, created: false }) }));
  await page.evaluate(() => { window.devServerStayStarting = true; });
  await run(page).click();
  await expect(run(page, "Iniciando o app…")).toBeVisible();
  await update(page, { status: "error", error: "O Vite não foi encontrado.", suggestInstall: true });
  await button(failure(page), "Instalar e tentar novamente").click();
  const dialog = page.getByRole("dialog", { name: "Instalar as dependências?" });
  await expect(dialog).toContainText("A instalação executa código neste computador. Continue se você confia na origem.");
  await expect(dialog).not.toContainText("mudou");
  await expect(dialog.getByRole("listitem")).toHaveText(["npm install", "dev: vite"]);
  await page.evaluate(() => { window.devServerStayStarting = false; });
  await button(dialog, "Instalar e rodar").click();
  await expectAppOpen(page);
  expect((await runs(page)).map(({ approve, forceInstall }) => [approve, forceInstall])).toEqual([[false, false], [true, true]]);
});

test("asks again with the new commands when the project changed under the question", async ({ page }) => {
  await open(page, external());
  await run(page).click();
  const dialog = page.getByRole("dialog", { name: "Rodar este projeto?" });
  await expect(dialog).toContainText("dev: vite");
  // Changed on disk, and nothing told the interface.
  await page.evaluate(() => {
    Object.assign(window.devServerPlan.targets[0], { revision: "script-2", scriptCommand: "node outro.js" });
  });
  await button(dialog, "Confiar e rodar").click();
  await expect(dialog).toContainText("dev: node outro.js");
  await expect(dialog.getByRole("alert")).toContainText("A configuração do projeto mudou.");
  expect((await runs(page)).map(({ revision, approve }) => [revision, approve])).toEqual([["script-1", true]]);
  expect(await opened(page)).toEqual([]);

  // This time the interface already knows, and still asks before sending anything.
  await page.evaluate(() => {
    Object.assign(window.devServerPlan.targets[0], { revision: "script-3", scriptCommand: "node terceiro.js" });
    window.emitDevServerUpdate({});
  });
  await button(dialog, "Confiar e rodar").click();
  await expect(dialog).toContainText("dev: node terceiro.js");
  expect(await runs(page)).toHaveLength(1);
  await button(dialog, "Confiar e rodar").click();
  await expectAppOpen(page);
  expect((await runs(page)).map(({ revision }) => revision)).toEqual(["script-1", "script-3"]);
});

test("a change that needs no approval runs without a question", async ({ page }) => {
  await open(page, plan(shop));
  const answer = await holdAnswer(page, "run_project");
  await page.evaluate(() => { window.runRefusals = ["Invalid input: A configuração do projeto mudou."]; });
  await run(page).click();
  await answer.held();
  await page.evaluate(() => { window.devServerPlan.targets[0].revision = "script-2"; });
  await answer.release();
  await expectAppOpen(page);
  expect((await runs(page)).map(({ revision, approve }) => [revision, approve])).toEqual([
    ["script-1", false], ["script-2", false],
  ]);
});

test("opens apart from a connected Code session, idle or working, and keeps it", async ({ page }) => {
  await open(page, plan(shop));
  await converse(page);
  await button(areas(page), "Canvas & IR").click();
  await run(page).click();
  await expectAppOpen(page);
  await expect(browser(page)).toContainText("Chrome isolado");
  await expect(button(browser(page), "Compartilhar com Code")).toBeEnabled();
  expect((await opened(page)).map(({ share }) => share)).toEqual([false]);
  expect(await read(page, "disconnections")).toEqual([]);

  await button(browser(page), "Fechar preview local").click();
  await keepAgentBusy(page);
  await run(page, "Ver app").click();
  await expectAppOpen(page);
  expect((await opened(page)).map(({ share }) => share)).toEqual([false, false]);
  await freeAgent(page);
  await expect(page.getByRole("log")).toContainText("Resposta de code");
  expect(await read(page, "disconnections")).toEqual([]);
});

// Sending in Code waits for an install, so a session can only connect after it.
test("a session that connects while the app starts also keeps going", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }));
  await page.evaluate(() => { window.devServerStayStarting = true; });
  await run(page).click();
  await expect(run(page, "Iniciando o app…")).toBeVisible();
  await converse(page);
  await update(page, { status: "running", url: appUrl, port: 5173 });
  await expectAppOpen(page);
  expect((await opened(page)).map(({ share }) => share)).toEqual([false]);
  expect(await read(page, "disconnections")).toEqual([]);
});

// Another Design System mounts Code again, and the shared tab leaves the screen.
const addProfile = (page) => page.evaluate(async () => {
  const { designSystems } = await window.__TAURI_INTERNALS__.invoke("get_workspace_state", {});
  window.projectDocuments = { designSystems: [...designSystems, { ...designSystems[0], id: "outro", name: "Outro" }] };
});
async function switchProfile(page) {
  const profile = bar(page).getByTitle("Trocar Design System do projeto");
  await profile.click();
  await bar(page).getByRole("button", { name: /^Outro/ }).click();
  await expect(profile).toContainText("Outro");
}

test("never opens by itself when the session is attached to another tab", async ({ page }) => {
  await addProfile(page);
  await open(page, plan(shop));
  await run(page).click();
  await expectAppOpen(page);
  await ask(page, "Confira a página");
  await expect(page.getByRole("log")).toContainText("Resposta de code");
  await switchProfile(page);
  // The request was consumed: a new Navegador does not open the app again.
  await expect(button(browser(page), "Abrir no Navegador")).toBeVisible();
  expect(await opened(page)).toHaveLength(1);

  await button(areas(page), "Canvas & IR").click();
  await run(page, "Ver app").click();
  await expect(browser(page)).toContainText("O agente está conectado a outra aba. Abrir aqui encerra essa sessão.");
  await expect(browser(page).getByLabel("URL do servidor local")).toHaveValue(appUrl);
  expect(await opened(page)).toHaveLength(1);
  expect(await read(page, "disconnections")).toEqual([]);

  // The choice waits for the agent to finish.
  await page.evaluate(() => { window.permissionRequests = [{ title: "Editar App.tsx?" }]; });
  await ask(page, "Ajuste o botão");
  await expect(button(browser(page), "Abrir no Navegador")).toBeDisabled();
  await freeAgent(page);
  await button(browser(page), "Abrir no Navegador").click();
  await expect(browser(page).getByRole("img")).toBeVisible();
  expect(await opened(page)).toHaveLength(2);
});

test("reuses the open tab and leaves it alone when it already shows the app", async ({ page }) => {
  await open(page, plan(shop));
  await run(page).click();
  await expectAppOpen(page);
  const address = browser(page).getByLabel("URL do servidor local");
  await address.fill(`${appUrl}produtos`);
  await address.press("Enter");
  await expect.poll(() => read(page, "browserActions")).toContain("navigate");
  await page.evaluate(() => { window.browserActions = []; });
  await button(areas(page), "Canvas & IR").click();
  await run(page, "Ver app").click();
  await expectAppOpen(page, `${appUrl}produtos`);
  await twoFrames(page);
  expect(await read(page, "browserActions")).not.toContain("navigate");

  await address.fill("http://localhost:6006/");
  await address.press("Enter");
  await expect(address).toHaveValue("http://localhost:6006/");
  await run(page, "Ver app").click();
  await expectAppOpen(page);
  expect(await opened(page)).toHaveLength(1);
  // Seeing the app never starts it again.
  expect(await runs(page)).toHaveLength(1);
});

test("reloads the open tab when the server had to start again", async ({ page }) => {
  await open(page, plan(shop));
  await run(page).click();
  await expectAppOpen(page);
  const address = browser(page).getByLabel("URL do servidor local");
  await address.fill(`${appUrl}produtos`);
  await address.press("Enter");
  await expect.poll(() => read(page, "browserActions")).toContain("navigate");
  await button(bar(page), "Mais opções do projeto").click();
  await button(menu(page), "Parar").click();
  // Meanwhile the page became an error page of Chrome, which keeps the same address.
  await page.evaluate(() => { window.browserActions = []; });
  await run(page).click();
  await expect.poll(() => read(page, "browserActions")).toContain("reload");
  await expectAppOpen(page, `${appUrl}produtos`);
  await twoFrames(page);
  const actions = (await read(page, "browserActions")).filter((kind) => kind !== "frame");
  expect(actions).toEqual(["reload"]);
  expect(await opened(page)).toHaveLength(1);

  // Seeing an app that kept running leaves the page alone.
  await page.evaluate(() => { window.browserActions = []; });
  await run(page, "Ver app").click();
  await expectAppOpen(page, `${appUrl}produtos`);
  await twoFrames(page);
  expect(await read(page, "browserActions")).not.toContain("reload");
});

test("waits when the agent starts working before the backend answers", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }));
  await codeArea(page).click();
  const answer = await holdAnswer(page, "run_project");
  await page.evaluate(() => {
    window.nodeModulesLocked = true;
    window.permissionRequests = [{ title: "Editar App.tsx?" }];
  });
  await run(page).click();
  await answer.held();
  await ask(page, "Ajuste o botão");
  await expect(button(page, "Permitir uma vez")).toBeVisible();
  await answer.release();
  await expect(run(page, "Aguardando o agente…")).toBeVisible();
  await expect(failure(page)).toHaveCount(0);
  await page.evaluate(() => { window.nodeModulesLocked = false; });
  await freeAgent(page);
  await expectAppOpen(page);
  expect(await runs(page)).toHaveLength(2);
});

const twoScripts = (patch) => {
  const value = plan(shop, { install: missing(), ...patch });
  value.targets.push({ ...value.targets[0], id: "root:start", name: "start", scriptName: "start", displayCommand: "npm run start" });
  return value;
};

for (const [name, change] of [
  ["another script is chosen", async (page) => {
    await button(tools(page), "Escolher servidor local").click();
    await page.getByRole("menuitemradio", { name: /start/ }).click();
  }],
  ["its script is gone", (page) => page.evaluate(() => {
    window.devServerPlan.targets.shift();
    window.devServerPlan.recommendedId = "root:start";
    window.emitDevServerUpdate({});
  })],
]) {
  test(`says that a waiting request ended because ${name}`, async ({ page }) => {
    await open(page, twoScripts());
    await keepAgentBusy(page);
    await run(page).click();
    await expect(run(page, "Aguardando o agente…")).toBeVisible();
    await change(page);
    await expect(page.getByText("O script mudou enquanto o agente trabalhava. Rode o projeto de novo.")).toBeVisible();
    await expect(run(page)).toBeEnabled();
    await freeAgent(page);
    await expect(page.getByRole("log")).toContainText("Resposta de code");
    await twoFrames(page);
    expect(await runs(page)).toEqual([]);
  });
}

test("follows a start made in Code without asking about an install that will not run", async ({ page }) => {
  await open(page, plan(shop, { install: missing({ trusted: false, created: false }) }));
  await codeArea(page).click();
  await page.evaluate(() => { window.devServerStayStarting = true; });
  await button(tools(page), "Iniciar Vite").click();
  await run(page, "Iniciando o app…").click();
  await expect(page.getByText("O app abre assim que estiver pronto.")).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await update(page, { status: "running", url: appUrl, port: 5173 });
  await expectAppOpen(page);
  expect(await runs(page)).toEqual([]);
});

test("the actions of the menu wait for a request about the server made in Code", async ({ page }) => {
  await open(page, plan(shop));
  await run(page).click();
  await expectAppOpen(page);
  // The backend has the request and has not said anything yet.
  await page.evaluate(() => {
    const tauri = window.__TAURI_INTERNALS__;
    const invoke = tauri.invoke;
    tauri.invoke = async (command, args) => {
      if (command === "stop_dev_server") await new Promise((resolve) => { window.releaseStop = resolve; });
      return invoke(command, args);
    };
  });
  await button(tools(page), "Parar servidor local").click();
  await button(bar(page), "Mais opções do projeto").click();
  for (const name of ["Reiniciar", "Parar"]) await expect(button(menu(page), name)).toBeDisabled();
  await button(menu(page), "Parar").click({ force: true });
  await expect(button(menu(page), "Ver detalhes")).toBeEnabled();
  await page.evaluate(() => window.releaseStop());
  await expect(run(page)).toBeVisible();
  expect((await requests(page)).map(({ command }) => command)).toEqual(["run_project", "stop_dev_server"]);
});

test("waits for the Code agent to install and then runs once", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }));
  await keepAgentBusy(page);
  await run(page).click();
  await expect(run(page, "Aguardando o agente…")).toBeVisible();
  await expect(announcement(page)).toHaveText("Aguardando o agente terminar para instalar as dependências.");
  expect(await runs(page)).toEqual([]);
  await freeAgent(page);
  await expectAppOpen(page);
  expect(await runs(page)).toHaveLength(1);
  expect((await opened(page)).map(({ share }) => share)).toEqual([false]);
});

test("a request waiting for the agent can be cancelled", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }));
  await keepAgentBusy(page);
  await run(page).click();
  await run(page, "Aguardando o agente…").click();
  await button(menu(page), "Cancelar").click();
  await expect(run(page)).toBeFocused();
  await freeAgent(page);
  await expect(page.getByRole("log")).toContainText("Resposta de code");
  await twoFrames(page);
  // Nothing was running, so there was nothing to stop either.
  expect(await requests(page)).toEqual([]);
  expect(await opened(page)).toEqual([]);
});

test("asks about what the agent changed while the request waited", async ({ page }) => {
  await open(page, external());
  await keepAgentBusy(page);
  await run(page).click();
  const dialog = page.getByRole("dialog", { name: "Rodar este projeto?" });
  await button(dialog, "Confiar e rodar").click();
  await expect(run(page, "Aguardando o agente…")).toBeVisible();
  await page.evaluate(() => {
    Object.assign(window.devServerPlan.targets[0], { revision: "script-2", scriptCommand: "node agente.js" });
  });
  await freeAgent(page);
  await expect(dialog).toContainText("dev: node agente.js");
  expect(await runs(page)).toEqual([]);
  await button(dialog, "Confiar e rodar").click();
  await expectAppOpen(page);
  expect((await runs(page)).map(({ revision, approve }) => [revision, approve])).toEqual([["script-2", true]]);
});

test("starts without waiting for the agent when nothing has to be installed", async ({ page }) => {
  await open(page, plan(shop));
  await keepAgentBusy(page);
  await run(page).click();
  await expectAppOpen(page);
  expect(await runs(page)).toHaveLength(1);
});

test("shows the message and lets the person repeat when something else holds the install", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }));
  await page.evaluate(() => { window.nodeModulesLocked = true; });
  await run(page).click();
  // Nothing waits for it, so the message cannot promise that the install will start.
  await expect(failure(page)).toContainText("O projeto está sendo alterado. Tente novamente em instantes.");
  await expect(failure(page)).not.toContainText("começa quando");
  await page.evaluate(() => { window.nodeModulesLocked = false; });
  await button(failure(page), "Tentar novamente").click();
  await expectAppOpen(page);
  expect(await runs(page)).toHaveLength(2);
});

for (const [name, press] of [
  ["a double click", (page) => run(page).dblclick()],
  ["two clicks in the same frame", (page) => run(page).evaluate((el) => { el.click(); el.click(); })],
]) {
  test(`${name} makes one request`, async ({ page }) => {
    await open(page, plan(shop, { install: missing() }), ["wait"]);
    const answer = await holdAnswer(page, "run_project");
    await press(page);
    await answer.held();
    await expect(run(page, "Instalando dependências…")).toBeVisible();
    await expect(menu(page)).toHaveCount(0);
    // Code cannot start the server on top of it either.
    await codeArea(page).click();
    await expect(tools(page).getByRole("button", { name: /^Iniciar / })).toHaveCount(0);
    await answer.release();
    await finishInstall(page);
    await expectAppOpen(page);
    expect(await requests(page)).toHaveLength(1);
    expect(await read(page, "environmentRequests")).toHaveLength(1);
    expect(await opened(page)).toHaveLength(1);
  });
}

test("a start in progress from Code is followed instead of repeated", async ({ page }) => {
  await open(page, plan(shop));
  await codeArea(page).click();
  const environment = await holdAnswer(page, "project_environment");
  await run(page).click();
  await environment.held();
  const start = await holdAnswer(page, "start_dev_server");
  await page.evaluate(() => { window.devServerStayStarting = true; });
  await button(tools(page), "Iniciar Vite").click();
  await start.held();
  await environment.release();
  await start.release();
  expect((await requests(page)).map(({ command }) => command)).toEqual(["start_dev_server"]);
  await update(page, { status: "running", url: appUrl, port: 5173 });
  await expectAppOpen(page);
});

for (const back of [false, true]) {
  test(`leaving during the install opens nothing${back ? ", even after coming back" : ""}`, async ({ page }) => {
    await open(page, plan(shop, { install: missing() }), ["wait"]);
    await run(page).click();
    await expect(run(page, "Instalando dependências…")).toBeVisible();
    await openProject(page, blog);
    if (back) await openProject(page, shop);
    await expect(run(page)).toBeVisible();
    await expect(announcement(page)).toHaveCount(0);
    // The app of the new project starting in some other way is not what was asked for.
    await update(page, { status: "starting", activeTargetId: "root:dev" });
    await update(page, { status: "running", url: appUrl, port: 5173, activeTargetId: "root:dev" });
    await expect(run(page, "Ver app")).toBeVisible();
    await twoFrames(page);
    await expect(button(areas(page), "Canvas & IR")).toHaveAttribute("aria-current", "page");
    expect(await opened(page)).toEqual([]);
  });
}

for (const command of ["project_environment", "run_project", "dev_server_state"]) {
  test(`drops a request of the previous project whose ${command} answers late`, async ({ page }) => {
    await open(page, plan(shop));
    await expect(run(page)).toBeVisible();
    const late = await holdAnswer(page, command);
    await run(page).click();
    await late.held();
    await openProject(page, blog);
    await page.evaluate(() => { window.devServerRequests = []; });
    await late.release();
    await expect(run(page)).toBeEnabled();
    await expect(button(areas(page), "Canvas & IR")).toHaveAttribute("aria-current", "page");
    expect(await requests(page)).toEqual([]);
    expect(await opened(page)).toEqual([]);
  });
}

test("a question of the previous project is gone in the next one", async ({ page }) => {
  await open(page, external());
  await run(page).click();
  await expect(page.getByRole("dialog")).toBeVisible();
  // The dialog covers the page. Close it only for the test to reach the other project.
  await page.evaluate(() => document.querySelector("dialog[open]").close());
  await openProject(page, blog);
  await expect(run(page)).toBeEnabled();
  await expect(page.locator("dialog[open]")).toHaveCount(0);
  await run(page).click();
  await expectAppOpen(page);
});

test("canceling the install goes back to the start", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), ["wait"]);
  await run(page).click();
  await button(bar(page), "Mais opções do projeto").click();
  await button(menu(page), "Cancelar").click();
  await expect(run(page)).toBeFocused();
  await expect(run(page)).toBeEnabled();
  await expect(failure(page)).toHaveCount(0);
  await finishInstall(page);
  await twoFrames(page);
  expect(await opened(page)).toEqual([]);
  expect((await requests(page)).map(({ command }) => command)).toEqual(["run_project", "stop_dev_server"]);

  // And it can run again.
  await run(page).click();
  await expectAppOpen(page);
});

test("canceling before the backend answers stops what it started and hides its refusal", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), ["wait"]);
  await page.evaluate(() => {
    const tauri = window.__TAURI_INTERNALS__;
    const invoke = tauri.invoke;
    let refuse;
    window.held = false;
    // As in the backend, the stop is what makes the pending request answer.
    tauri.invoke = async (command, args) => {
      if (command === "run_project" && !window.held) {
        window.held = true;
        window.devServerRequests.push({ command });
        await new Promise((resolve) => { refuse = resolve; });
        throw new Error("Invalid input: O início foi cancelado.");
      }
      if (command === "stop_dev_server") {
        refuse();
        await new Promise((resolve) => setTimeout(resolve));
      }
      return invoke(command, args);
    };
  });
  await run(page).click();
  await expect.poll(() => read(page, "held")).toBe(true);
  await button(bar(page), "Mais opções do projeto").click();
  await button(menu(page), "Cancelar").click();
  await expect.poll(async () => (await requests(page)).map(({ command }) => command))
    .toEqual(["run_project", "stop_dev_server"]);
  await expect(run(page)).toBeEnabled();
  await expect(failure(page)).toHaveCount(0);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  expect(await opened(page)).toEqual([]);
});

test("a request cancelled from somewhere else is not a failure", async ({ page }) => {
  await open(page, plan(shop));
  await page.evaluate(() => { window.runRefusals = ["Invalid input: O início foi cancelado."]; });
  await run(page).click();
  await expect.poll(async () => (await runs(page)).length).toBe(1);
  await twoFrames(page);
  await expect(run(page)).toBeEnabled();
  await expect(failure(page)).toHaveCount(0);
});

test("canceling the install in Code also ends the request", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), ["wait"]);
  await run(page).click();
  await codeArea(page).click();
  await button(tools(page), "Cancelar instalação").click();
  await expect(run(page)).toBeEnabled();
  await button(tools(page), "Iniciar Vite").click();
  await expect(run(page, "Ver app")).toBeVisible();
  await twoFrames(page);
  expect(await runs(page)).toHaveLength(1);
  expect(await opened(page)).toEqual([]);
});

const invoke = (page, command, args) => page.evaluate(
  ([name, input]) => window.__TAURI_INTERNALS__.invoke(name, input), [command, args],
);

// Something else asks only for the install after the click looked at the project and before the
// backend serves it. The backend then answers with that install, and starts nothing after it.
const overlapInstall = (page) => page.evaluate(() => {
  const tauri = window.__TAURI_INTERNALS__;
  const invoke = tauri.invoke;
  let overlapped = false;
  tauri.invoke = async (command, args) => {
    if (command === "run_project" && !overlapped) {
      overlapped = true;
      await invoke("install_dependencies", { targetId: args.targetId });
    }
    return invoke(command, args);
  };
});

test("starts the app after an install that overlapped the click", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), ["wait"]);
  await overlapInstall(page);
  await run(page).click();
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  await finishInstall(page);
  await expectAppOpen(page);
  expect((await requests(page)).map(({ command }) => command)).toEqual([
    "install_dependencies", "run_project", "run_project",
  ]);
  expect(await opened(page)).toHaveLength(1);
});

test("canceling in Code an install that overlapped the click ends the request", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), ["wait"]);
  await codeArea(page).click();
  await overlapInstall(page);
  await run(page).click();
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  await button(tools(page), "Cancelar instalação").click();
  await expect(run(page)).toBeEnabled();
  await twoFrames(page);
  expect((await requests(page)).map(({ command }) => command)).toEqual([
    "install_dependencies", "run_project", "stop_dev_server",
  ]);
  expect(await opened(page)).toEqual([]);
});

test("canceling a forced install in Code does not install again", async ({ page }) => {
  await open(page, plan(shop, { install: install({ created: false, state: "unknown" }) }), ["wait"]);
  await page.evaluate(() => { window.devServerStayStarting = true; });
  await codeArea(page).click();
  await run(page).click();
  await expect(run(page, "Iniciando o app…")).toBeVisible();
  await update(page, { status: "error", error: "O Vite não foi encontrado.", suggestInstall: true });
  await button(failure(page), "Instalar e tentar novamente").click();
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  await button(tools(page), "Cancelar instalação").click();
  await expect(run(page)).toBeEnabled();
  await twoFrames(page);
  expect((await requests(page)).map(({ command, forceInstall }) => [command, forceInstall])).toEqual([
    ["run_project", false], ["run_project", true], ["stop_dev_server", undefined],
  ]);
  expect(await opened(page)).toEqual([]);
});

test("says when an install that overlapped the click leaves libraries missing", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), ["wait"]);
  await overlapInstall(page);
  await run(page).click();
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  await finishInstall(page, { incomplete: true });
  await expect(incomplete(page)).toBeVisible();
  await expect(run(page)).toBeEnabled();
  await twoFrames(page);
  expect((await requests(page)).map(({ command }) => command)).toEqual(["install_dependencies", "run_project"]);
  expect(await opened(page)).toEqual([]);
});

// The package manager is done, but a script of the project still runs. Entering Code reads the
// plan again, so what remains after the cancellation looks like a finished install.
for (const [kind, sent] of [
  ["own", ["run_project"]],
  ["overlapped", ["install_dependencies", "run_project"]],
  ["followed", ["install_dependencies"]],
]) {
  test(`canceling an install whose libraries are already there opens nothing (${kind})`, async ({ page }) => {
    await open(page, plan(shop, { install: missing() }), ["wait"]);
    if (kind === "overlapped") await overlapInstall(page);
    if (kind === "followed") {
      await invoke(page, "install_dependencies", { targetId: "root:dev" });
      await run(page, "Instalando dependências…").click();
      await expect(page.getByText("O app abre assim que estiver pronto.")).toBeVisible();
    } else {
      await run(page).click();
      await expect(run(page, "Instalando dependências…")).toBeVisible();
    }
    await finishPackages(page);
    await codeArea(page).click();
    await button(tools(page), "Cancelar instalação").click();
    await expect(run(page)).toBeEnabled();
    await twoFrames(page);
    expect((await requests(page)).map(({ command }) => command)).toEqual([...sent, "stop_dev_server"]);
    expect(await incomplete(page).count()).toBe(0);
    expect(await opened(page)).toEqual([]);
  });
}

test("changing the project during an install that overlapped the click opens nothing", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), ["wait"]);
  await overlapInstall(page);
  await run(page).click();
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  await finishPackages(page);
  await codeArea(page).click();
  await openProject(page, blog);
  await expect(run(page)).toBeEnabled();
  await twoFrames(page);
  expect((await requests(page)).map(({ command }) => command)).toEqual(["install_dependencies", "run_project"]);
  expect(await incomplete(page).count()).toBe(0);
  await expect(failure(page)).toHaveCount(0);
  expect(await opened(page)).toEqual([]);
});

test("canceling in Code as the server starts does not start it again", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), ["wait"]);
  await codeArea(page).click();
  await run(page).click();
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  // The install ends after the click and before the backend serves the cancellation.
  await page.evaluate(() => {
    window.devServerStayStarting = true;
    const tauri = window.__TAURI_INTERNALS__;
    const invoke = tauri.invoke;
    tauri.invoke = async (command, args) => {
      if (command === "stop_dev_server") {
        window.finishInstall();
        await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      }
      return invoke(command, args);
    };
  });
  await button(tools(page), "Cancelar instalação").click();
  await expect(run(page)).toBeEnabled();
  await twoFrames(page);
  expect((await requests(page)).map(({ command }) => command)).toEqual(["run_project", "stop_dev_server"]);
  expect(await opened(page)).toEqual([]);
});

test("a retry that overlaps another install does not install twice", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), [{ incomplete: true }, "wait"]);
  await page.evaluate(() => { window.devServerStayStarting = true; });
  await run(page).click();
  await expect(run(page, "Iniciando o app…")).toBeVisible();
  await update(page, { status: "error", error: "O Vite não foi encontrado.", suggestInstall: true });
  await page.evaluate(() => { window.devServerStayStarting = false; });
  await overlapInstall(page);
  await button(failure(page), "Instalar e tentar novamente").click();
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  await finishInstall(page);
  await expectAppOpen(page);
  expect((await requests(page)).map(({ command, forceInstall }) => [command, forceInstall])).toEqual([
    ["run_project", false], ["install_dependencies", undefined], ["run_project", true], ["run_project", false],
  ]);
});

test("continues an install already in progress and only then starts the app", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), ["wait"]);
  await invoke(page, "install_dependencies", { targetId: "root:dev" });
  const installing = run(page, "Instalando dependências…");
  await installing.click();
  await expect(page.getByText("O app abre assim que estiver pronto.")).toBeVisible();
  expect(await runs(page)).toEqual([]);
  await finishInstall(page);
  await expectAppOpen(page);
  expect((await requests(page)).map(({ command }) => command)).toEqual(["install_dependencies", "run_project"]);
});

test("an install in progress that nobody asked to run opens nothing", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), ["wait"]);
  await invoke(page, "install_dependencies", { targetId: "root:dev" });
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  await finishInstall(page);
  await expect(run(page)).toBeVisible();
  expect(await runs(page)).toEqual([]);
});

test("canceling a followed install in Code does not install again", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), ["wait"]);
  await invoke(page, "install_dependencies", { targetId: "root:dev" });
  await run(page, "Instalando dependências…").click();
  await codeArea(page).click();
  await button(tools(page), "Cancelar instalação").click();
  await expect(run(page)).toBeEnabled();
  await twoFrames(page);
  // The person has just cancelled it and needs no explanation.
  expect(await incomplete(page).count()).toBe(0);
  expect(await runs(page)).toEqual([]);
});

test("a network failure explains itself and can be repeated", async ({ page }) => {
  const offline = "Não foi possível baixar as dependências. Confira sua conexão com a internet.";
  await open(page, plan(shop, { install: missing() }), [{ error: offline }, { error: offline }]);
  await run(page).click();
  await expect(failure(page)).toContainText(offline);
  await expect(announcement(page)).toHaveText(`Não foi possível rodar o projeto. ${offline}`);
  await expect(button(failure(page), "Instalar e tentar novamente")).toHaveCount(0);
  await button(failure(page), "Tentar novamente").click();
  await expect(failure(page)).toContainText(offline);

  await button(failure(page), "Fechar aviso").click();
  await expect(failure(page)).toHaveCount(0);
  await expect(run(page, "Tentar novamente")).toBeFocused();
  await button(bar(page), "Mais opções do projeto").click();
  await button(failure(page), "Ver detalhes").click();
  await expect(output(page)).toContainText("Instalando dependências com");
  await run(page, "Tentar novamente").click();
  await expectAppOpen(page);
  expect((await runs(page)).map(({ forceInstall }) => forceInstall)).toEqual([false, false, false]);
});

test("a failed start offers to install and tells the Node.js the project asks for", async ({ page }) => {
  await open(page, plan(shop, { install: install({ created: false, state: "unknown" }) }));
  await setEnvironment(page, { node: { required: ">=24.5", version: "22.12.0" } });
  await page.evaluate(() => { window.devServerStayStarting = true; });
  await run(page).click();
  await expect(run(page, "Iniciando o app…")).toBeVisible();
  await update(page, { status: "error", error: "O Vite não foi encontrado.", suggestInstall: true });
  await expect(failure(page)).toContainText("O Vite não foi encontrado.");
  await expect(failure(page)).toContainText("O projeto pede Node.js >=24.5. Versão em uso: 22.12.0.");
  await page.evaluate(() => { window.devServerStayStarting = false; });
  await button(failure(page), "Instalar e tentar novamente").click();
  await expectAppOpen(page);
  expect((await runs(page)).map(({ forceInstall }) => forceInstall)).toEqual([false, true]);
});

test("missing Node.js comes before any question, and checking again continues", async ({ page }) => {
  await open(page, external());
  await setEnvironment(page, { node: { ok: false, version: null }, manager: { ok: false, version: null } });
  await run(page).click();
  const dialog = page.getByRole("dialog", { name: "Falta instalar o Node.js" });
  await expect(dialog).toContainText("Para rodar projetos, instale o Node.js 22.12 ou mais recente.");
  await expect(dialog).not.toContainText("npm");
  await expect(page.getByRole("dialog")).toHaveCount(1);
  await button(dialog, "Abrir a página oficial").click();
  expect(await read(page, "openedPages")).toEqual(["https://nodejs.org/pt-br/download"]);

  await button(dialog, "Verificar novamente").click();
  await expect(dialog.getByRole("alert")).toContainText("O Node.js ainda não foi encontrado.");
  await setEnvironment(page, { node: { ok: false, version: "20.11.0", required: "22.12.0" } });
  await button(dialog, "Verificar novamente").click();
  await expect(dialog).toContainText("Versão em uso: 20.11.0.");
  await setEnvironment(page, {});
  await button(dialog, "Verificar novamente").click();
  const question = page.getByRole("dialog", { name: "Rodar este projeto?" });
  await expect(question).toBeVisible();
  await expect(dialog).toBeHidden();
  expect(await runs(page)).toEqual([]);
  expect(await read(page, "environmentRequests")).toHaveLength(4);
});

test("a missing package manager is named with its own page", async ({ page }) => {
  await open(page, plan(shop, { packageManager: "pnpm" }));
  await setEnvironment(page, { manager: { name: "pnpm", ok: false, helpUrl: "https://pnpm.io/installation" } });
  await run(page).click();
  const dialog = page.getByRole("dialog", { name: "Falta instalar o pnpm" });
  await expect(dialog).toContainText("Para rodar este projeto, instale o pnpm.");
  await button(dialog, "Abrir a página oficial").click();
  expect(await read(page, "openedPages")).toEqual(["https://pnpm.io/installation"]);
  await button(dialog, "Fechar").click();
  await expect(run(page)).toBeFocused();
  expect(await runs(page)).toEqual([]);
});

test("without Chrome the app keeps running and its address can be copied", async ({ page }) => {
  await open(page, plan(shop));
  await setEnvironment(page, { chrome: { ok: false } });
  await page.evaluate(() => {
    Object.defineProperty(navigator, "clipboard", { value: { writeText: async (text) => { window.copied = text; } } });
  });
  await run(page).click();
  const dialog = page.getByRole("dialog", { name: "Instale o Google Chrome" });
  await expect(dialog).toContainText("O app está rodando. Instale o Google Chrome para vê-lo aqui.");
  await button(dialog, "Copiar endereço").click();
  await expect(button(dialog, "Endereço copiado")).toBeVisible();
  expect(await read(page, "copied")).toBe(appUrl);
  await button(dialog, "Abrir a página oficial").click();
  expect(await read(page, "openedPages")).toEqual(["https://www.google.com/chrome/"]);
  await button(dialog, "Fechar").click();
  await expect(run(page, "Ver app")).toBeFocused();
  expect(await opened(page)).toEqual([]);

  // Seeing the app looks for Chrome again, and does not run anything.
  await run(page, "Ver app").click();
  await expect(dialog).toBeVisible();
  await setEnvironment(page, {});
  await button(dialog, "Verificar novamente").click();
  await expectAppOpen(page);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  expect(await runs(page)).toHaveLength(1);
});

test("the question about Chrome closes when the app stops", async ({ page }) => {
  await open(page, plan(shop));
  await setEnvironment(page, { chrome: { ok: false } });
  await run(page).click();
  await expect(page.getByRole("dialog", { name: "Instale o Google Chrome" })).toBeVisible();
  await update(page, { status: "error", url: null, port: null, error: "O servidor local foi encerrado." });
  await expect(page.locator("dialog[open]")).toHaveCount(0);
});

test("the button only exists with something to run", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await expect(codeArea(page)).toBeVisible();
  await expect(run(page)).toHaveCount(0);
  await expect(bar(page).getByRole("status")).toHaveCount(0);
  await page.evaluate((value) => {
    window.devServerPlan = value;
    window.emitDevServerUpdate({});
  }, plan(shop));
  await expect(run(page)).toBeVisible();
  await codeArea(page).click();
  await expect(run(page)).toBeVisible();
});

test("an external Vite leads to the current choice", async ({ page }) => {
  await open(page, external({ install: install({ trusted: true, created: false }) }));
  await page.evaluate(() => {
    window.viteInstances = [{ id: "vite", port: 5174, pid: 10001, url: "http://127.0.0.1:5174/" }];
  });
  // Only looked for once the script is approved.
  await run(page).click();
  await button(page.getByRole("dialog"), "Confiar e rodar").click();
  await expect(output(page)).toContainText("127.0.0.1:5174");
  await expect(codeArea(page)).toHaveAttribute("aria-current", "page");
  await button(output(page), "Fechar saída do servidor").click();
  await button(areas(page), "Canvas & IR").click();
  await run(page).click();
  await expect(output(page)).toContainText("127.0.0.1:5174");
  expect(await runs(page)).toHaveLength(1);

  // Connecting is a choice about the server, not a request to see the app.
  await button(output(page), "Conectar ao servidor").click();
  await expect(run(page, "Ver app")).toBeVisible();
  await twoFrames(page);
  expect(await opened(page)).toEqual([]);
  await button(bar(page), "Mais opções do projeto").click();
  await expect(button(menu(page), "Reiniciar")).toHaveCount(0);
  await expect(button(menu(page), "Desconectar do Vite")).toBeVisible();
});

// Opens Navegador without a tab, where the card says what can be done now.
async function openCard(page) {
  await codeArea(page).click();
  await tools(page).getByRole("button", { name: /^Navegador/ }).click();
  await expect(browser(page).getByRole("heading", { name: "Abra o site do projeto" })).toBeVisible();
}
const soon = "Quando o app estiver rodando, você pode abri-lo aqui.";

test("the card of Navegador follows a run from the click to the app", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), ["wait"]);
  await openCard(page);
  const check = await holdAnswer(page, "project_environment");
  await button(browser(page), "Rodar projeto").click();
  await expect(browser(page)).toContainText("Verificando o projeto…");
  await expect(browser(page)).toContainText(soon);
  await expect(browser(page)).not.toContainText("Clique em");
  await expect(button(browser(page), "Rodar projeto")).toHaveCount(0);
  // The same request as in the top bar, which can also be cancelled here.
  await button(browser(page), "Cancelar").click();
  await check.release();
  await expect(button(browser(page), "Rodar projeto")).toBeEnabled();
  expect(await requests(page)).toEqual([]);

  await button(browser(page), "Rodar projeto").click();
  await expect(button(browser(page), "Cancelar instalação")).toBeVisible();
  await expect(browser(page)).toContainText(soon);
  await expect(button(browser(page), "Rodar projeto")).toHaveCount(0);
  await page.evaluate(() => { window.devServerStayStarting = true; });
  await finishInstall(page);
  await expect(browser(page)).toContainText("Iniciando Vite…");
  await expect(browser(page)).toContainText(soon);
  await update(page, { status: "running", url: appUrl, port: 5173 });
  await expectAppOpen(page);
  expect(await runs(page)).toHaveLength(1);
  expect(await opened(page)).toHaveLength(1);
});

test("the card of Navegador waits for the agent and can give up", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }));
  await keepAgentBusy(page);
  await openCard(page);
  await button(browser(page), "Rodar projeto").click();
  await expect(browser(page)).toContainText("Aguardando o agente…");
  await expect(browser(page)).toContainText(soon);
  await button(browser(page), "Cancelar").click();
  await expect(button(browser(page), "Rodar projeto")).toBeEnabled();
  expect(await requests(page)).toEqual([]);
});

test("pressing Enter twice in the card of Navegador neither cancels the run nor repeats a cancelled one", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }));
  await openCard(page);
  const check = await holdAnswer(page, "project_environment");
  await button(browser(page), "Rodar projeto").press("Enter");
  await expect(button(browser(page), "Cancelar")).toBeVisible();
  await page.keyboard.press("Enter");
  await twoFrames(page);
  await expect(button(browser(page), "Cancelar")).toBeVisible();
  // The next Tab continues from the card instead of going back to the start of the window.
  await page.keyboard.press("Tab");
  await expect(button(browser(page), "Cancelar")).toBeFocused();

  await page.keyboard.press("Enter");
  await expect(button(browser(page), "Rodar projeto")).toBeVisible();
  await page.keyboard.press("Enter");
  await twoFrames(page);
  await expect(button(browser(page), "Rodar projeto")).toBeVisible();
  await check.release();
  expect(await requests(page)).toEqual([]);
});

test("the card of Navegador does not ask for a click while the server stops", async ({ page }) => {
  await open(page, plan(shop));
  await openCard(page);
  await update(page, { status: "stopping" });
  await expect(button(browser(page), "Rodar projeto")).toBeDisabled();
  await expect(browser(page)).toContainText("O servidor está encerrando. Aguarde para rodar o projeto de novo.");
  await expect(browser(page)).not.toContainText("Clique em");
});

test("an error of the computer is shown without its technical kind", async ({ page }) => {
  await open(page, plan(shop));
  await openCard(page);
  await page.evaluate(() => { window.runRefusals = ["I/O error: Sem espaço no disco."]; });
  await button(browser(page), "Rodar projeto").click();
  await expect(browser(page)).toContainText("Sem espaço no disco.");
  await expect(failure(page)).toContainText("Sem espaço no disco.");
  await expect(page.getByText("I/O error")).toHaveCount(0);

  await update(page, { status: "running", url: appUrl, port: 5173 });
  await page.evaluate(() => { window.devServerStopError = "I/O error: O processo não respondeu."; });
  await button(tools(page), "Parar servidor local").click();
  await expect(page.getByText("O processo não respondeu.")).toBeVisible();
  await expect(page.getByText("I/O error")).toHaveCount(0);
});

test("the card of Navegador updates and installs again under the names of the top bar", async ({ page }) => {
  await open(page, plan(shop, { install: install({ state: "outdated", packages: ["zod"] }) }));
  await openCard(page);
  await expect(browser(page)).toContainText("Clique em Atualizar e rodar para instalar o que falta e abrir o app aqui.");
  await page.evaluate(() => { window.devServerStayStarting = true; });
  await button(browser(page), "Atualizar e rodar").click();
  await expect(browser(page)).toContainText("Iniciando Vite…");
  await update(page, { status: "error", error: "O Vite não foi encontrado.", suggestInstall: true });
  await expect(browser(page)).toContainText("O Vite não foi encontrado.");
  await expect(browser(page)).toContainText("Clique em Instalar e tentar novamente para abrir o app aqui.");
  await expect(button(browser(page), "Ver saída")).toBeVisible();
  await page.evaluate(() => { window.devServerStayStarting = false; });
  await button(browser(page), "Instalar e tentar novamente").click();
  await expectAppOpen(page);
  expect((await runs(page)).map(({ forceInstall }) => forceInstall)).toEqual([false, true]);
});

test("the card of Navegador says when the app runs, can be chosen or has no address", async ({ page }) => {
  await open(page, plan(shop));
  await openCard(page);
  await page.evaluate(() => {
    window.viteInstances = [{ id: "vite", port: 5174, pid: 10001, url: "http://127.0.0.1:5174/" }];
  });
  await button(tools(page), "Iniciar Vite").click();
  await expect(browser(page)).toContainText("O Vite deste projeto já está em execução. Escolha como usá-lo para abrir o app.");
  await expect(browser(page)).not.toContainText("Clique em");
  await button(output(page), "Fechar saída do servidor").click();
  await button(browser(page), "Escolher como usar o Vite").click();
  await button(output(page), "Conectar ao servidor").click();
  await expect(browser(page)).toContainText("O app está rodando. Abra-o abaixo ou cole outro endereço local na barra acima.");
  await expect(button(browser(page), "Abrir no Navegador")).toBeEnabled();
  await expect(button(browser(page), "Rodar projeto")).toHaveCount(0);

  await update(page, { status: "running", external: false, url: null, port: null, error: "A porta 1420 é reservada ao Figmify." });
  await expect(browser(page)).toContainText("O servidor está em execução, mas o endereço dele não pode ser aberto aqui.");
  await expect(browser(page).getByRole("button", { name: /Rodar|Iniciar|Ver app/ })).toHaveCount(0);
  await expect(button(browser(page), "Ver saída")).toBeVisible();
  expect(await opened(page)).toEqual([]);
  expect(await runs(page)).toEqual([]);
});

test("starting in Code never opens the app", async ({ page }) => {
  await open(page, plan(shop));
  await codeArea(page).click();
  await button(tools(page), "Iniciar Vite").click();
  await expect(run(page, "Ver app")).toBeVisible();
  await twoFrames(page);
  expect(await opened(page)).toEqual([]);
  await expect(announcement(page)).toHaveCount(0);
});

test("the trust question of Code also shows the scripts that npm runs around it", async ({ page }) => {
  await open(page, external({ install: install({ created: false }), lifecycleCommands: ["predev: node antes.js"] }));
  await codeArea(page).click();
  await button(tools(page), "Iniciar Vite").click();
  await expect(page.getByRole("dialog")).toContainText("predev: node antes.js");
});

test("restarts and stops from the menu without opening the app again", async ({ page }) => {
  await open(page, plan(shop));
  await run(page).click();
  await expectAppOpen(page);
  await button(areas(page), "Canvas & IR").click();
  const more = button(bar(page), "Mais opções do projeto");
  await more.click();
  await button(menu(page), "Reiniciar").click();
  await expect.poll(async () => (await runs(page)).length).toBe(2);
  await expect(run(page, "Ver app")).toBeVisible();

  // A changed script is confirmed here, where the person is.
  await page.evaluate(() => {
    Object.assign(window.devServerPlan.targets[0], { trusted: false, revision: "script-2", scriptCommand: "node novo.js" });
  });
  await more.click();
  await button(menu(page), "Reiniciar").click();
  const dialog = page.getByRole("dialog", { name: "Rodar este projeto?" });
  await expect(dialog).toContainText("dev: node novo.js");
  await button(dialog, "Confiar e rodar").click();
  await expect.poll(async () => (await runs(page)).length).toBe(3);

  await more.click();
  await button(menu(page), "Parar").click();
  await expect(run(page)).toBeFocused();
  await twoFrames(page);
  await expect(button(areas(page), "Canvas & IR")).toHaveAttribute("aria-current", "page");
  expect(await opened(page)).toHaveLength(1);
});

test("stopping in Code while a restart is still checking leaves the server stopped", async ({ page }) => {
  await open(page, plan(shop));
  await codeArea(page).click();
  await button(tools(page), "Iniciar Vite").click();
  await expect(run(page, "Ver app")).toBeVisible();
  const check = await holdAnswer(page, "project_environment");
  await button(bar(page), "Mais opções do projeto").click();
  await button(menu(page), "Reiniciar").click();
  await check.held();
  await button(tools(page), "Parar servidor local").click();
  await expect.poll(async () => (await requests(page)).map(({ command }) => command))
    .toEqual(["start_dev_server", "stop_dev_server"]);
  await check.release();
  await expect(run(page)).toBeEnabled();
  await twoFrames(page);
  expect(await runs(page)).toEqual([]);
  await expect(failure(page)).toHaveCount(0);

  // The next click is a new request.
  await run(page).click();
  await expectAppOpen(page);
});

test("a server without an address shows its output instead of an empty browser", async ({ page }) => {
  const blocked = "A porta 1420 é reservada ao Figmify.";
  await open(page, plan(shop));
  await page.evaluate(() => { window.devServerStayStarting = true; });
  await run(page).click();
  await expect(run(page, "Iniciando o app…")).toBeVisible();
  await update(page, { status: "running", url: null, port: null, error: blocked });
  await expect(output(page)).toContainText(blocked);
  await button(output(page), "Fechar saída do servidor").click();
  await run(page, "Ver app").click();
  await expect(output(page)).toContainText(blocked);
  expect(await opened(page)).toEqual([]);
});

test("shows the output of the install and announces each phase once", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), ["wait"]);
  await run(page).click();
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  await page.evaluate(() => {
    window.announcements = 0;
    new MutationObserver(() => { window.announcements++; }).observe(
      document.querySelector("header [role=status]"), { subtree: true, childList: true, characterData: true },
    );
  });
  for (let id = 1; id <= 5; id++) {
    await update(page, { logs: [{ id, stream: "stdout", text: `pacote ${id}` }] });
    await twoFrames(page);
  }
  expect(await read(page, "announcements")).toBe(0);

  await button(bar(page), "Mais opções do projeto").click();
  await button(menu(page), "Ver detalhes").click();
  await expect(output(page)).toContainText("Saída do projeto");
  await expect(output(page)).toContainText("pacote 5");
  await finishInstall(page);
  await expectAppOpen(page);
  await expect(output(page)).toContainText("Saída do servidor");
  expect(await read(page, "announcements")).toBe(1);
});

test("the menu works with the keyboard and Escape returns to its button", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), ["wait"]);
  await run(page).focus();
  await page.keyboard.press("Enter");
  await expect(run(page, "Instalando dependências…")).toBeFocused();
  await page.keyboard.press("Tab");
  const more = button(bar(page), "Mais opções do projeto");
  await expect(more).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(more).toHaveAttribute("aria-expanded", "true");
  await page.keyboard.press("Escape");
  await expect(menu(page)).toHaveCount(0);
  await expect(more).toBeFocused();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(run(page)).toBeFocused();
});

test("the areas stay in place while the main button changes its text", async ({ page }) => {
  await open(page, plan(shop, { install: missing() }), ["wait"]);
  const place = async () => Math.round((await areas(page).boundingBox()).x);
  await expect(run(page)).toBeVisible();
  const before = await place();
  await run(page).click();
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  expect(await place()).toBe(before);
  await update(page, { status: "error", error: "O Vite não foi encontrado.", suggestInstall: true });
  await expect(run(page, "Instalar e tentar novamente")).toBeVisible();
  expect(await place()).toBe(before);
});

test("fits the narrowest window with its longest text and long names", async ({ page }) => {
  const long = "/projects/Portal-da-Ação-Institucional-e-Eventos-2026";
  await page.evaluate(async ([path, value]) => {
    const { designSystems } = await window.__TAURI_INTERNALS__.invoke("get_workspace_state", {});
    window.projectDocuments = {
      designSystems: [{ ...designSystems[0], name: "Design System Institucional da Secretaria" }, ...designSystems.slice(1)],
    };
    window.devServerPlans = { [path]: { ...value, repoPath: path } };
    window.dialogPath = path;
    window.installSteps = ["wait"];
    window.permissionRequests = [{ title: "Editar App.tsx?" }];
  }, [long, plan(long, { install: missing() })]);
  await button(page, "Abrir projeto").click();
  const fits = async () => {
    expect(await bar(page).evaluate((el) => {
      const items = [...el.querySelectorAll("button, nav, img")].map((item) => item.getBoundingClientRect())
        .filter(({ width }) => width > 0).sort((a, b) => a.left - b.left);
      const inside = items.every(({ left, right }) => left >= 0 && right <= window.innerWidth);
      return inside && el.scrollWidth <= el.clientWidth;
    })).toBe(true);
    // Neighbours of the bar never cover each other.
    expect(await bar(page).evaluate((el) => {
      // Measured by their buttons, which could overflow a group that shrank. The open card is below.
      const [left, nav, right] = [...el.children].map((group) => {
        const items = [...group.querySelectorAll("button")].map((item) => item.getBoundingClientRect())
          .filter(({ bottom }) => bottom <= el.getBoundingClientRect().bottom);
        return { from: Math.min(...items.map((item) => item.left)), to: Math.max(...items.map((item) => item.right)) };
      });
      return left.to <= nav.from && nav.to <= right.from;
    })).toBe(true);
  };
  await expect(bar(page).getByTitle("Trocar Design System do projeto")).toContainText("Design System Institucional");
  await expect(run(page)).toBeInViewport({ ratio: 1 });
  await fits();
  await run(page).click();
  const label = run(page, "Instalando dependências…");
  await expect(label).toBeInViewport({ ratio: 1 });
  expect(await label.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
  await fits();
  await update(page, { status: "error", error: "O Vite não foi encontrado.", suggestInstall: true });
  await expect(run(page, "Instalar e tentar novamente")).toBeInViewport({ ratio: 1 });
  await fits();
  await button(failure(page), "Fechar aviso").click();
  // One agent works at a time, so one badge is the widest the areas get.
  await ask(page, "Ajuste a tela");
  await expect(areas(page)).toContainText("· Permissão");
  await codeArea(page).click();
  await fits();
});
