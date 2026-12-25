import { test, expect, holdAnswer, origin, serveApp, twoFrames } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (container, name) => container.getByRole("button", { name, exact: true });
const bar = (page) => page.getByRole("banner");
const areas = (page) => page.getByRole("navigation", { name: "Áreas do projeto" });
const tools = (page) => page.getByRole("navigation", { name: "Ferramentas de Code" });
const browser = (page) => page.getByRole("region", { name: "Navegador local" });
const canvasArea = (page) => button(areas(page), "Canvas & IR");
const codeArea = (page) => areas(page).getByRole("button", { name: /^Code/ });
const menu = (page) => bar(page).getByRole("group", { name: "Opções do projeto" });
const failure = (page) => bar(page).getByRole("group", { name: "Falha ao rodar o projeto" });
const run = (page, name = "Rodar projeto") => button(bar(page), name).first();
const read = (page, name) => page.evaluate((key) => window[key], name);
const commands = async (page) => (await read(page, "devServerRequests")).map(({ command }) => command);
const opened = (page) => read(page, "browserRequests");
const finishInstall = (page, step) => page.evaluate((value) => window.finishInstall(value), step);

const vitrine = "/projects/Vitrine";
const busy = "Invalid input: O agente está alterando o projeto. A instalação começa quando ele terminar.";

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.goto(origin);
  await page.evaluate(() => {
    window.dialogPath = "/projects";
    window.installSteps = ["wait"];
  });
});

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await read(page, "unexpectedCommands")).toEqual([]);
});

async function create(page) {
  await page.getByRole("button", { name: /^Em branco/ }).click();
  await page.getByLabel("Nome do projeto").fill("Vitrine");
  await page.getByLabel("Local da nova pasta").click();
  await button(page, "Criar projeto").click();
  await expect(page.getByTitle(`Trocar repositório de código · ${vitrine}`)).toBeVisible();
}

async function open(page, path) {
  await button(page, "Projetos").click();
  await page.evaluate((value) => { window.dialogPath = value; }, path);
  await button(page, "Abrir projeto").click();
  await expect(page.getByTitle(`Trocar repositório de código · ${path}`)).toBeVisible();
}

// The command waits in the backend for its turn, before it does anything.
async function delay(page, command) {
  await page.evaluate((delayed) => {
    const tauri = window.__TAURI_INTERNALS__;
    const invoke = tauri.invoke;
    window.waiting = false;
    tauri.invoke = async (name, ...args) => {
      if (name === delayed && !window.waiting) {
        window.waiting = true;
        await new Promise((resolve) => { window.proceed = resolve; });
      }
      return invoke(name, ...args);
    };
  }, command);
  return {
    held: () => expect.poll(() => read(page, "waiting")).toBe(true),
    release: async () => {
      await page.evaluate(() => window.proceed());
      await twoFrames(page);
    },
  };
}

async function expectAppOpenOnce(page) {
  await expect(codeArea(page)).toHaveAttribute("aria-current", "page");
  await expect(browser(page).getByRole("img")).toBeVisible();
  await expect(run(page, "Ver app")).toBeVisible();
  await twoFrames(page);
  expect(await opened(page)).toHaveLength(1);
}

async function expectNothingOpened(page) {
  await twoFrames(page);
  await expect(canvasArea(page)).toHaveAttribute("aria-current", "page");
  await expect(failure(page)).toHaveCount(0);
  await expect(page.locator("dialog[open]")).toHaveCount(0);
  expect(await opened(page)).toEqual([]);
}

test("a created project opens on Canvas and installs once, without starting or opening anything", async ({ page }) => {
  await create(page);
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  await expectNothingOpened(page);
  await finishInstall(page);
  await expect(run(page)).toBeEnabled();
  await expectNothingOpened(page);
  expect(await commands(page)).toEqual(["install_dependencies"]);

  // Its folder may lose the libraries later. Opening it again never installs.
  await page.evaluate((path) => { window.devServerPlans[path].targets[0].install.state = "missing"; }, vitrine);
  await open(page, "/projects/Blog");
  await open(page, vitrine);
  await expect(run(page)).toBeEnabled();
  await twoFrames(page);
  expect(await commands(page)).toEqual(["install_dependencies"]);
});

test("the creation is complete even when the install fails", async ({ page }) => {
  const offline = "Não foi possível baixar as bibliotecas. Verifique a internet e tente novamente.";
  await page.evaluate((error) => { window.installSteps = [{ error }]; }, offline);
  await create(page);
  const retry = run(page, "Tentar novamente");
  await expect(retry).toHaveAttribute("title", offline);
  await expect(page.getByRole("alert")).toHaveCount(0);
  await expectNothingOpened(page);

  // Nobody asked to run it yet, so the explanation speaks of the install.
  await button(bar(page), "Mais opções do projeto").click();
  await expect(failure(page)).toContainText("Não foi possível instalar as dependências");
  await expect(failure(page)).toContainText(offline);
  await button(failure(page), "Tentar novamente").click();
  await expectAppOpenOnce(page);
  expect(await commands(page)).toEqual(["install_dependencies", "run_project"]);
});

test("an incomplete computer installs nothing and explains it only when asked", async ({ page }) => {
  await page.evaluate(() => {
    const tool = (name, ok, helpUrl) => ({ name, ok, version: null, required: null, helpUrl });
    window.projectEnvironment = {
      node: tool("Node.js", false, "https://nodejs.org/pt-br/download"),
      manager: tool("npm", false, "https://nodejs.org/pt-br/download"),
      chrome: tool("Google Chrome", true, "https://www.google.com/chrome/"),
    };
  });
  await create(page);
  await expect(run(page, "Tentar novamente")).toBeVisible();
  await expectNothingOpened(page);
  expect(await commands(page)).toEqual([]);

  await run(page, "Tentar novamente").click();
  const dialog = page.getByRole("dialog", { name: "Falta instalar o Node.js" });
  await expect(dialog).toBeVisible();
  await page.evaluate(() => { window.projectEnvironment = null; window.installSteps = []; });
  await button(dialog, "Verificar novamente").click();
  await expectAppOpenOnce(page);
  expect(await commands(page)).toEqual(["run_project"]);
});

test("a computer that cannot be checked installs nothing", async ({ page }) => {
  await page.evaluate(() => {
    const tauri = window.__TAURI_INTERNALS__;
    const invoke = tauri.invoke;
    tauri.invoke = async (command, ...args) => {
      if (command === "project_environment") throw new Error("Invalid input: Não foi possível verificar o computador.");
      return invoke(command, ...args);
    };
  });
  await create(page);
  await expect(run(page, "Tentar novamente")).toHaveAttribute("title", "Não foi possível verificar o computador.");
  await expectNothingOpened(page);
  expect(await commands(page)).toEqual([]);
});

test("a created project whose approval was not recorded asks for it when it runs", async ({ page }) => {
  await page.evaluate((path) => {
    window.devServerPlans = { [path]: {
      repoPath: path, recommendedId: "root:dev", warnings: [],
      targets: [{
        id: "root:dev", name: "dev", framework: "vite", frameworkLabel: "Vite", packageManager: "npm",
        scriptName: "dev", scriptCommand: "vite", lifecycleCommands: [], displayCommand: "npm run dev", cwdRelative: "",
        defaultPort: 5173, revision: "script-1", trusted: false, dependenciesInstalled: false, portBlocked: false,
        install: {
          state: "missing", packages: [], displayCommand: "npm install --no-audit --no-fund",
          trusted: false, created: false, revision: "install-1",
        },
      }],
    } };
    window.installSteps = [];
  }, vitrine);
  await create(page);
  await expect(run(page)).toBeEnabled();
  await expectNothingOpened(page);
  await run(page).click();
  await button(page.getByRole("dialog", { name: "Rodar este projeto?" }), "Confiar e rodar").click();
  await expectAppOpenOnce(page);
  expect(await commands(page)).toEqual(["run_project"]);
});

// Three moments of the same install. None of them may lose the click or install twice.
test("a click before the background install begins opens the app once", async ({ page }) => {
  const install = await delay(page, "install_dependencies");
  await create(page);
  await install.held();
  await run(page).click();
  await expect.poll(() => read(page, "environmentRequests")).toHaveLength(2);
  await twoFrames(page);
  expect(await commands(page)).toEqual([]);
  await install.release();
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  await finishInstall(page);
  await expectAppOpenOnce(page);
  expect(await commands(page)).toEqual(["install_dependencies", "run_project"]);
});

test("a click before the background install answers opens the app once", async ({ page }) => {
  const answer = await holdAnswer(page, "install_dependencies");
  await create(page);
  await answer.held();
  await run(page, "Instalando dependências…").click();
  await expect.poll(() => read(page, "environmentRequests")).toHaveLength(2);
  await finishInstall(page);
  await twoFrames(page);
  await answer.release();
  await expectAppOpenOnce(page);
  expect(await commands(page)).toEqual(["install_dependencies", "run_project"]);
});

for (const moment of ["right after it begins", "near its end"]) {
  test(`a click during the background install ${moment} opens the app once`, async ({ page }) => {
    await create(page);
    const installing = run(page, "Instalando dependências…");
    await expect(installing).toBeVisible();
    if (moment === "near its end") await page.evaluate(() => window.finishPackages());
    await installing.click();
    await expect(page.getByText("O app abre assim que estiver pronto.")).toBeVisible();
    await finishInstall(page);
    await expectAppOpenOnce(page);
    expect(await commands(page)).toEqual(["install_dependencies", "run_project"]);
  });
}

test("a click continues when the background install that it met was refused", async ({ page }) => {
  await page.evaluate((message) => { window.runRefusals = [message]; window.installSteps = []; }, busy);
  const answer = await holdAnswer(page, "install_dependencies");
  await create(page);
  await answer.held();
  await run(page).click();
  await expect.poll(() => read(page, "environmentRequests")).toHaveLength(2);
  await answer.release();
  await expectAppOpenOnce(page);
  expect(await commands(page)).toEqual(["install_dependencies", "run_project"]);
});

test("a click says why when nothing can be installed", async ({ page }) => {
  await page.evaluate(() => { window.nodeModulesLocked = true; });
  const answer = await holdAnswer(page, "install_dependencies");
  await create(page);
  await answer.held();
  await run(page).click();
  await expect.poll(() => read(page, "environmentRequests")).toHaveLength(2);
  await answer.release();
  await expect(failure(page)).toContainText("Não foi possível rodar o projeto");
  await expect(failure(page)).toContainText("O projeto está sendo alterado. Tente novamente em instantes.");
  expect(await commands(page)).toEqual(["install_dependencies", "run_project"]);
  expect(await opened(page)).toEqual([]);
});

test("a refused background install that nobody waits for only offers to try again", async ({ page }) => {
  await page.evaluate(() => { window.nodeModulesLocked = true; });
  await create(page);
  await expect(run(page, "Tentar novamente"))
    .toHaveAttribute("title", "O projeto está sendo alterado. Tente novamente em instantes.");
  await expectNothingOpened(page);
  expect(await commands(page)).toEqual(["install_dependencies"]);
});

test("a click continues when there is nothing left to install", async ({ page }) => {
  const install = await delay(page, "install_dependencies");
  await create(page);
  await install.held();
  await run(page).click();
  await expect.poll(() => read(page, "environmentRequests")).toHaveLength(2);
  // Someone installed in a terminal meanwhile.
  await page.evaluate(() => { window.devServerPlan.targets[0].install.state = "ready"; });
  await install.release();
  await expectAppOpenOnce(page);
  expect(await commands(page)).toEqual(["install_dependencies", "run_project"]);
});

test("cancelling the background install from the top bar opens nothing and is not an error", async ({ page }) => {
  await create(page);
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  await button(bar(page), "Mais opções do projeto").click();
  await button(menu(page), "Cancelar").click();
  await expect(run(page)).toBeEnabled();
  await expectNothingOpened(page);
  expect(await commands(page)).toEqual(["install_dependencies", "stop_dev_server"]);
});

test("cancelling the background install in Code opens nothing and is not an error", async ({ page }) => {
  await create(page);
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  await codeArea(page).click();
  await button(tools(page), "Cancelar instalação").click();
  await expect(run(page)).toBeEnabled();
  await twoFrames(page);
  await expect(failure(page)).toHaveCount(0);
  expect(await opened(page)).toEqual([]);
  expect(await commands(page)).toEqual(["install_dependencies", "stop_dev_server"]);
});

for (const stage of ["checking", "waiting"]) {
  test(`cancelling a click that met the background install also cancels it (${stage})`, async ({ page }) => {
    // As in the backend, the stop is what makes the pending install answer.
    await page.evaluate(() => {
      const tauri = window.__TAURI_INTERNALS__;
      const invoke = tauri.invoke;
      let refuse;
      tauri.invoke = async (command, args) => {
        if (command === "install_dependencies") {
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
    await create(page);
    await expect.poll(() => commands(page)).toEqual(["install_dependencies"]);
    const check = stage === "checking" ? await holdAnswer(page, "project_environment") : null;
    await run(page).click();
    if (check) await check.held();
    else await expect.poll(() => read(page, "environmentRequests")).toHaveLength(2);
    await twoFrames(page);
    await button(bar(page), "Mais opções do projeto").click();
    await button(menu(page), "Cancelar").click();
    await expect.poll(() => commands(page)).toEqual(["install_dependencies", "stop_dev_server"]);
    await check?.release();
    await expect(run(page)).toBeEnabled();
    await expectNothingOpened(page);
    expect(await commands(page)).toEqual(["install_dependencies", "stop_dev_server"]);
  });
}

for (const answered of [false, true]) {
  test(`changing the project during the background install shows nothing of it (${answered ? "answered" : "waiting"})`, async ({ page }) => {
    const answer = answered ? null : await holdAnswer(page, "install_dependencies");
    await create(page);
    await expect(run(page, "Instalando dependências…")).toBeVisible();
    await run(page, "Instalando dependências…").click();
    await page.evaluate((path) => {
      window.devServerPlans[path] = structuredClone(window.devServerPlans["/projects/Vitrine"]);
      Object.assign(window.devServerPlans[path], { repoPath: path });
      window.devServerPlans[path].targets[0].install.state = "ready";
      window.projectDocuments = { documents: window.projectDocuments?.documents ?? [] };
    }, "/projects/Blog");
    await open(page, "/projects/Blog");
    await answer?.release();
    await expect(run(page)).toBeEnabled();
    await twoFrames(page);
    await expect(failure(page)).toHaveCount(0);
    expect(await opened(page)).toEqual([]);
    expect(await commands(page)).toEqual(["install_dependencies"]);
  });
}

test("leaving before the computer was checked installs nothing in either project", async ({ page }) => {
  const check = await holdAnswer(page, "project_environment");
  await create(page);
  await check.held();
  await open(page, "/projects/Blog");
  await check.release();
  await twoFrames(page);
  expect(await commands(page)).toEqual([]);
});
