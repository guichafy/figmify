import { test, expect, holdAnswer, origin, serveApp, twoFrames } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (container, name) => container.getByRole("button", { name, exact: true });
const bar = (page) => page.getByRole("banner");
const areas = (page) => page.getByRole("navigation", { name: "Áreas do projeto" });
const canvasTools = (page) => page.getByRole("navigation", { name: "Ferramentas de Canvas & IR" });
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

test("the form says what will be created before it is", async ({ page }) => {
  await page.getByRole("button", { name: /^Em branco/ }).click();
  const form = page.locator("form", { hasText: "Nome do projeto" });
  await expect(form).toContainText("O Figmify cria um app React e instala as dependências. A instalação usa a internet.");
  const details = form.locator("details");
  await expect(details.getByText("TypeScript")).toBeHidden();
  await form.getByText("Ver detalhes").click();
  for (const text of ["React", "Vite", "TypeScript", "npm", "src/components", "src/styles", "src/mocks", "api"]) {
    await expect(details.getByText(text, { exact: true })).toBeVisible();
  }
  expect(await commands(page)).toEqual([]);
});

test("the file and the folder are announced with what was chosen", async ({ page }) => {
  await page.getByRole("button", { name: /^Importar do Figma/ }).click();
  const file = page.getByRole("button", { name: /^Arquivo do Figma/ });
  const folder = page.getByRole("button", { name: /^Local da nova pasta/ });
  await expect(file).toHaveAccessibleName("Arquivo do Figma Selecionar arquivo .fig");
  await expect(folder).toHaveAccessibleName("Local da nova pasta Escolher pasta de destino");
  await folder.click();
  await expect(folder).toHaveAccessibleName("Local da nova pasta /projects");
  await page.evaluate(() => { window.dialogPath = "/downloads/Loja.fig"; });
  await file.click();
  await expect(file).toHaveAccessibleName("Arquivo do Figma Loja.fig");
});

test("the form follows the stack of the chosen Design System", async ({ page }) => {
  await page.evaluate(async () => {
    const { designSystems } = await window.__TAURI_INTERNALS__.invoke("get_workspace_state", {});
    const [base] = structuredClone(designSystems);
    designSystems.splice(0, 1,
      { ...base, id: "shadcn-ui", primitives: "radix-ui" },
      { ...base, id: "shadcn-base-ui", primitives: "base-ui" },
      { ...base, id: "minha-marca", name: "Minha marca", isBuiltin: false, spec: "npm-package" },
    );
  });
  await page.getByRole("button", { name: /^Em branco/ }).click();
  await page.getByText("Ver detalhes").click();
  const tools = page.getByRole("list", { name: "Tecnologias" }).getByRole("listitem");
  const systems = page.getByLabel("Design System", { exact: true });
  await expect(systems.getByRole("option")).toHaveText(["shadcn/ui", "Minha marca"]);
  await expect(button(page, "Radix UI")).toBeHidden();
  await expect(button(page, "Base UI")).toBeHidden();
  await page.getByRole("dialog", { name: "Projeto em branco" }).getByText("Opções avançadas", { exact: true }).click();
  await expect(button(page, "Radix UI")).toHaveAttribute("aria-pressed", "true");
  await expect(tools).toHaveText(["React", "Vite", "TypeScript", "Tailwind CSS", "Radix UI", "npm"]);
  await button(page, "Base UI").click();
  await expect(systems).toHaveValue("shadcn-base-ui");
  await expect(tools).toHaveText(["React", "Vite", "TypeScript", "Tailwind CSS", "Base UI", "npm"]);
  await systems.selectOption("minha-marca");
  await expect(page.getByRole("group", { name: "Biblioteca inicial" })).toHaveCount(0);
  await expect(tools).toHaveText(["React", "Vite", "TypeScript", "Tailwind CSS", "npm"]);
  await systems.selectOption("shadcn-ui");
  await page.getByRole("dialog", { name: "Projeto em branco" }).getByText("Opções avançadas", { exact: true }).click();
  await button(page, "Base UI").click();
  await page.getByLabel("Nome do projeto").fill("Vitrine");
  await page.getByLabel("Local da nova pasta").click();
  await button(page, "Criar projeto").click();
  await expect(profileButton(page)).toHaveText("shadcn/ui");
  expect(await active(page)).toBe("shadcn-base-ui");
});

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
  // The answer of the first project is a failure that the second one could show as its own, since it
  // also has libraries to install.
  await page.evaluate(() => {
    const tool = (name, ok) => ({ name, ok, version: null, required: null, helpUrl: "https://nodejs.org/pt-br/download" });
    window.projectEnvironment = {
      node: tool("Node.js", false), manager: tool("npm", false), chrome: tool("Google Chrome", true),
    };
  });
  const check = await holdAnswer(page, "project_environment");
  await create(page);
  await check.held();
  await page.evaluate((path) => {
    window.devServerPlans[path] = { ...structuredClone(window.devServerPlans["/projects/Vitrine"]), repoPath: path };
  }, "/projects/Blog");
  await open(page, "/projects/Blog");
  await expect(run(page)).toBeEnabled();
  await check.release();
  await twoFrames(page);
  await expect(run(page)).toBeVisible();
  await expect(run(page, "Tentar novamente")).toHaveCount(0);
  await expect(failure(page)).toHaveCount(0);
  expect(await commands(page)).toEqual([]);
});

// The agent of Code and the install both change node_modules, and the person asked only for the first.
async function askInCode(page, text = "Ajuste o botão") {
  await codeArea(page).click();
  const input = page.getByRole("textbox", { name: "Pedido ao agente" });
  await input.fill(text);
  await input.press("Enter");
}
const permit = (page) => button(page, "Permitir uma vez");
async function createWithBusyAgent(page) {
  await page.evaluate(() => { window.permissionRequests = [{ title: "Editar App.tsx?" }]; });
  const check = await holdAnswer(page, "project_environment");
  await create(page);
  await check.held();
  await askInCode(page);
  await expect(permit(page)).toBeVisible();
  await check.release();
  await expect(run(page)).toBeEnabled();
  await twoFrames(page);
  expect(await commands(page)).toEqual([]);
}

test("the background install waits for an agent that is connecting", async ({ page }) => {
  const check = await holdAnswer(page, "project_environment");
  const connection = await holdAnswer(page, "acp_connect");
  await create(page);
  await check.held();
  await askInCode(page);
  await connection.held();
  await check.release();
  await twoFrames(page);
  expect(await commands(page)).toEqual([]);
  await connection.release();
  await expect(page.getByRole("log")).toContainText("Resposta de code");
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  await finishInstall(page);
  await expect(run(page)).toBeEnabled();
  expect(await commands(page)).toEqual(["install_dependencies"]);
  expect(await opened(page)).toEqual([]);
});

test("the background install waits for an agent that is working", async ({ page }) => {
  await createWithBusyAgent(page);
  await permit(page).click();
  await expect(page.getByRole("log")).toContainText("Resposta de code");
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  await finishInstall(page);
  await expect(run(page)).toBeEnabled();
  await twoFrames(page);
  expect(await commands(page)).toEqual(["install_dependencies"]);
});

test("the background install begins again when an agent that connects gets in its way", async ({ page }) => {
  await page.evaluate((message) => { window.runRefusals = [message]; }, busy);
  const install = await delay(page, "install_dependencies");
  const connection = await holdAnswer(page, "acp_connect");
  await create(page);
  await install.held();
  await codeArea(page).click();
  await button(page, "Conectar agente").click();
  await connection.held();
  await install.release();
  await expect(run(page)).toBeEnabled();
  await twoFrames(page);
  expect(await commands(page)).toEqual(["install_dependencies"]);
  await connection.release();
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  expect(await commands(page)).toEqual(["install_dependencies", "install_dependencies"]);
});

// The project cannot be changed during a turn, so the first chance is when the install begins again.
test("changing the project after the background install waited for the agent installs nothing", async ({ page }) => {
  await createWithBusyAgent(page);
  await expect(button(page, "Projetos")).toBeDisabled();
  const check = await holdAnswer(page, "project_environment");
  await permit(page).click();
  await check.held();
  // It lacks the same libraries, but nobody created it now.
  await page.evaluate(([from, to]) => {
    window.devServerPlans[to] = { ...structuredClone(window.devServerPlans[from]), repoPath: to };
  }, [vitrine, "/projects/Blog"]);
  await open(page, "/projects/Blog");
  await expect(run(page)).toBeEnabled();
  await check.release();
  expect(await commands(page)).toEqual([]);
});

test("a click while the background install waits for the agent takes over", async ({ page }) => {
  await page.evaluate(() => { window.installSteps = []; });
  await createWithBusyAgent(page);
  await run(page).click();
  await expect(run(page, "Aguardando o agente…")).toBeVisible();
  await permit(page).click();
  await expectAppOpenOnce(page);
  expect(await commands(page)).toEqual(["run_project"]);
});

test("Code does not send while the background install is about to begin", async ({ page }) => {
  const install = await delay(page, "install_dependencies");
  await create(page);
  await install.held();
  await askInCode(page);
  await twoFrames(page);
  await expect(page.getByRole("textbox", { name: "Pedido ao agente" })).toHaveValue("Ajuste o botão");
  await expect(page.getByText("Aguarde a instalação das dependências.")).toBeVisible();
  expect(await read(page, "prompts")).toEqual([]);
  await install.release();
  await expect(run(page, "Instalando dependências…")).toBeVisible();
});

const noApp = "Esta pasta não tem um app web que o Figmify consiga iniciar. Crie um projeto novo ou abra a pasta de um app web.";
const blog = "/projects/Blog";
const codeTool = (page, name) => tools(page).getByRole("button", { name: new RegExp(`^${name}`) });
const plan = (path, state = "ready") => ({
  repoPath: path, recommendedId: "root:dev", warnings: [],
  targets: [{
    id: "root:dev", name: "dev", framework: "vite", frameworkLabel: "Vite", packageManager: "npm",
    scriptName: "dev", scriptCommand: "vite", lifecycleCommands: [], displayCommand: "npm run dev", cwdRelative: "",
    defaultPort: 5173, revision: "script-1", trusted: false, dependenciesInstalled: state === "ready", portBlocked: false,
    install: {
      state, packages: [], displayCommand: "npm install --no-audit --no-fund",
      trusted: false, created: false, revision: "install-1",
    },
  }],
});

async function openFrom(page, path, { app = true, design = false, state = "ready" } = {}) {
  await page.evaluate(([folder, value, fig]) => {
    window.dialogPath = folder;
    window.devServerPlans = { [folder]: value };
    window.projectDocuments = { documents: fig ? [{
      id: "login", name: "Login.fig", filePath: `${folder}/Login.fig`, role: "screen", images: {}, components: [],
      variableCollections: [], variables: [], nodeCount: 0, pages: [],
    }] : [] };
  }, [path, app ? plan(path, state) : null, design]);
  await button(page, "Abrir projeto").click();
  await expect(page.getByTitle(`Trocar repositório de código · ${path}`)).toBeVisible();
}

// Entering Code reads the project again, so every answer waits.
async function holdReading(page) {
  await page.evaluate(() => {
    const tauri = window.__TAURI_INTERNALS__;
    const invoke = tauri.invoke;
    const read = new Promise((resolve) => { window.readProject = resolve; });
    tauri.invoke = async (command, ...args) => {
      if (command === "dev_server_state") await read;
      return invoke(command, ...args);
    };
  });
  return () => page.evaluate(() => window.readProject());
}

async function expectNothingRan(page) {
  await twoFrames(page);
  expect(await commands(page)).toEqual([]);
  expect(await opened(page)).toEqual([]);
  expect(await read(page, "prompts")).toEqual([]);
  expect(await read(page, "environmentRequests")).toEqual([]);
  await expect(page.locator("dialog[open]")).toHaveCount(0);
}

test("a web repository without a design opens in Navegador and runs nothing", async ({ page }) => {
  await openFrom(page, blog);
  await expect(codeArea(page)).toHaveAttribute("aria-current", "page");
  await expect(codeTool(page, "Navegador")).toHaveAttribute("aria-current", "page");
  await expect(button(browser(page), "Rodar projeto")).toBeVisible();
  await expect(browser(page)).toContainText("Clique em Rodar projeto para instalar o que falta e abrir o app aqui.");
  // Starting without installing stays in the tools of Code.
  await expect(button(browser(page), "Iniciar Vite")).toHaveCount(0);
  await expect(button(tools(page), "Iniciar Vite")).toBeVisible();
  await expect(page.getByText(noApp)).toHaveCount(0);
  await expectNothingRan(page);

  // Leaving is respected, and only another opening decides again.
  await canvasArea(page).click();
  await page.evaluate(() => window.emitDevServerUpdate({ logs: [{ id: 1, stream: "system", text: "Olá" }] }));
  await twoFrames(page);
  await expect(canvasArea(page)).toHaveAttribute("aria-current", "page");
  await button(page, "Projetos").click();
  await openFrom(page, "/projects/Site");
  await expect(codeArea(page)).toHaveAttribute("aria-current", "page");
});

test("a clone without its dependencies opens its app after one confirmation in Navegador", async ({ page }) => {
  await openFrom(page, blog, { state: "missing" });
  await button(browser(page), "Rodar projeto").click();
  const dialog = page.getByRole("dialog", { name: "Rodar este projeto?" });
  await expect(dialog.getByRole("listitem")).toHaveText(["npm install --no-audit --no-fund", "dev: vite"]);
  expect(await commands(page)).toEqual([]);
  await button(dialog, "Confiar e rodar").click();
  await expect(browser(page)).toContainText("Instalando dependências…");
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await finishInstall(page);
  await expectAppOpenOnce(page);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  const [request, ...others] = await read(page, "devServerRequests");
  expect(request).toMatchObject({ command: "run_project", approve: true, forceInstall: false });
  expect(others).toEqual([]);
});

for (const left of ["Navegador", "Componentes"]) {
  test(`the next web repository also opens in Navegador after leaving from ${left}`, async ({ page }) => {
    await openFrom(page, blog);
    await expect(codeTool(page, "Navegador")).toHaveAttribute("aria-current", "page");
    await codeTool(page, left).click();
    await button(page, "Projetos").click();
    await openFrom(page, "/projects/Site");
    await expect(codeArea(page)).toHaveAttribute("aria-current", "page");
    await expect(codeTool(page, "Navegador")).toHaveAttribute("aria-current", "page");
    await expectNothingRan(page);
  });
}

test("a repository with a design opens on Canvas", async ({ page }) => {
  await openFrom(page, blog, { design: true });
  await expect(run(page)).toBeVisible();
  await expectNothingRan(page);
  await expect(canvasArea(page)).toHaveAttribute("aria-current", "page");
});

test("a folder without an app opens on Canvas and Navegador says what to do", async ({ page }) => {
  const read = await holdReading(page);
  await openFrom(page, blog, { app: false });
  await codeArea(page).click();
  await codeTool(page, "Navegador").click();
  await expect(browser(page).getByRole("heading", { name: "Abra o site do projeto" })).toBeVisible();
  await expect(page.getByText(noApp)).toHaveCount(0);
  await read();
  await expect(browser(page).getByText(noApp)).toBeVisible();
  // An address can still be opened by hand.
  await expect(browser(page).getByLabel("URL do servidor local")).toBeEnabled();
  await expectNothingRan(page);

  // An app that appears later changes the text, not the place where the person is.
  await canvasArea(page).click();
  await page.evaluate((value) => { window.devServerPlan = value; window.emitDevServerUpdate({}); }, plan(blog));
  await expect(run(page)).toBeVisible();
  await expect(canvasArea(page)).toHaveAttribute("aria-current", "page");
  await codeArea(page).click();
  await expect(page.getByText(noApp)).toHaveCount(0);
});

test("a package.json that cannot be read is not a folder without an app", async ({ page }) => {
  await openFrom(page, blog, { app: false });
  const error = "Não foi possível analisar o package.json do repositório.";
  await page.evaluate((text) => window.emitDevServerUpdate({ error: text }), error);
  await codeArea(page).click();
  await codeTool(page, "Navegador").click();
  await expect(browser(page).getByRole("heading")).toBeVisible();
  await expect(page.getByText(noApp)).toHaveCount(0);
});

for (const back of [false, true]) {
  test(`whoever moved before the project was read stays where they are (${back ? "back on Canvas" : "in Code"})`, async ({ page }) => {
    const read = await holdReading(page);
    await openFrom(page, blog);
    await codeArea(page).click();
    await codeTool(page, "Code Connect").click();
    if (back) await canvasArea(page).click();
    await read();
    await expect(run(page)).toBeVisible();
    await twoFrames(page);
    if (back) await expect(canvasArea(page)).toHaveAttribute("aria-current", "page");
    else await expect(codeTool(page, "Code Connect")).toHaveAttribute("aria-current", "page");
  });
}

test("going back to the projects before the project was read does not move either", async ({ page }) => {
  const read = await holdReading(page);
  await openFrom(page, blog);
  await button(page, "Projetos").click();
  await read();
  await button(page, "Voltar ao editor").click();
  await expect(run(page)).toBeVisible();
  await expect(canvasArea(page)).toHaveAttribute("aria-current", "page");
});

for (const [name, start, stays] of [
  ["writing", async (page) => {
    const input = page.getByRole("textbox", { name: "Pedido ao agente" });
    await input.fill("Crie um");
    return input;
  }, (input) => expect(input).toBeFocused()],
  ["in a dialog", async (page) => {
    await profileButton(page).click();
    await button(bar(page), "Criar / Gerenciar Design Systems...").click();
    return manager(page);
  }, (dialog) => expect(dialog).toBeVisible()],
]) {
  test(`whoever is ${name} when the project is read stays on Canvas`, async ({ page }) => {
    const read = await holdReading(page);
    await openFrom(page, blog);
    const place = await start(page);
    await read();
    await expect(page.locator("header").getByText("Rodar projeto")).toBeVisible();
    await twoFrames(page);
    await stays(place);
    await expect(areas(page).locator("[aria-current=page]")).toHaveText("Canvas & IR");
  });
}

test("only Code waits for the install before sending, and keeps the text", async ({ page }) => {
  const reason = "Aguarde a instalação das dependências.";
  await create(page);
  await expect(run(page, "Instalando dependências…")).toBeVisible();
  const input = page.getByRole("textbox", { name: "Pedido ao agente" });
  const submit = button(page, "Enviar pedido");
  await expect(page.getByText(reason)).toBeHidden();
  await input.fill("Crie um cabeçalho");
  await expect(submit).toBeEnabled();
  await input.press("Enter");
  await expect(page.getByRole("log")).toContainText("Resposta de design");

  await codeArea(page).click();
  await expect(page.getByText(reason)).toBeVisible();
  await input.fill("Ajuste o botão");
  await expect(submit).toBeDisabled();
  await input.press("Enter");
  await twoFrames(page);
  await expect(input).toHaveValue("Ajuste o botão");
  expect((await read(page, "prompts")).map(({ mode }) => mode)).toEqual(["design"]);

  await finishInstall(page);
  await expect(page.getByText(reason)).toHaveCount(0);
  await expect(input).toHaveValue("Ajuste o botão");
  await submit.click();
  await expect(page.getByRole("log")).toContainText("Resposta de code");
});

const manager = (page) => page.getByRole("dialog", { name: "Design Systems" });
const question = (page) => page.getByRole("dialog", { name: "Trocar o Design System?" });
const profileButton = (page) => bar(page).getByTitle("Trocar Design System do projeto");
const missingText = "2 componentes de Material 3 não existem neste projeto, e nada será convertido.";

// Material 3 needs a library that the created project does not have.
async function createWithProfiles(page, missing = ["@mui/material"]) {
  await page.evaluate(async (imports) => {
    window.installSteps = [];
    const { designSystems } = await window.__TAURI_INTERNALS__.invoke("get_workspace_state", {});
    const component = (name) => ({
      id: name, name, filePath: "", importPath: "@mui/material", exportType: "named", description: null, props: [], sourcePreview: "",
    });
    designSystems.push({
      ...structuredClone(designSystems[0]), id: "material", name: "Material 3", brandColor: "#6750a4", isBuiltin: false,
      description: "", promptGuidelines: "",
      catalogComponents: [component("Button"), component("Chip")],
    });
    designSystems.push({ ...structuredClone(designSystems[0]), id: "outro", name: "Outro" });
    window.missingImports = { material: imports };
  }, missing);
  await create(page);
  await expect(run(page)).toBeEnabled();
}
const active = (page) => page.evaluate(async () =>
  (await window.__TAURI_INTERNALS__.invoke("get_workspace_state", {})).activeDesignSystemId);
async function pick(page, name = "Material 3") {
  await profileButton(page).click();
  // The trigger comes first and has the name of the active profile.
  await bar(page).getByRole("button", { name: new RegExp(`^${name}`) }).last().click();
}
async function openManager(page) {
  await profileButton(page).click();
  await button(bar(page), "Criar / Gerenciar Design Systems...").click();
  await manager(page).getByRole("listitem").filter({ hasText: "Material 3" }).getByRole("button").first().click();
}

test("switching to a profile that the app does not have asks first", async ({ page }) => {
  await createWithProfiles(page);
  await pick(page);
  await expect(question(page)).toContainText(missingText);
  await expect(button(question(page), "Cancelar")).toBeFocused();
  await button(question(page), "Cancelar").click();
  await expect(question(page)).toHaveCount(0);
  await expect(profileButton(page)).toBeFocused();
  await expect(profileButton(page)).toContainText("shadcn/ui");
  await expect(page.getByText(/Design System ativo/)).toHaveCount(0);
  expect(await active(page)).toBe("shadcn");

  await pick(page);
  await page.keyboard.press("Escape");
  await expect(question(page)).toHaveCount(0);
  expect(await active(page)).toBe("shadcn");

  await pick(page);
  await button(question(page), "Trocar mesmo assim").click();
  await expect(profileButton(page)).toContainText("Material 3");
  await expect(page.getByText("Design System ativo: Material 3")).toBeVisible();
  expect(await active(page)).toBe("material");
  // Nothing is installed or converted.
  expect(await commands(page)).toEqual(["install_dependencies"]);
});

test("switching asks nothing when no component is missing", async ({ page }) => {
  await createWithProfiles(page, []);
  await pick(page);
  await expect(profileButton(page)).toContainText("Material 3");
  await expect(question(page)).toHaveCount(0);
  expect(await read(page, "importChecks")).toEqual(["material"]);
});

test("switching still works when the project cannot be checked, and says so", async ({ page }) => {
  await createWithProfiles(page);
  await page.evaluate(() => { window.importCheckError = "Falha de leitura"; });
  await pick(page);
  await expect(profileButton(page)).toContainText("Material 3");
  await expect(page.getByText("Não foi possível verificar se os componentes existem neste projeto.")).toBeVisible();
  await expect(question(page)).toHaveCount(0);
});

test("the manager itself says that the project could not be checked", async ({ page }) => {
  await createWithProfiles(page);
  await page.evaluate(() => { window.importCheckError = "Falha de leitura"; });
  const unverified = manager(page).getByText("Não foi possível verificar se os componentes existem neste projeto.");
  await openManager(page);
  await button(manager(page), "Usar este DS").click();
  await expect(unverified).toBeVisible();
  await expect(unverified).toHaveClass(/text-warning/);

  await manager(page).getByRole("listitem").filter({ hasText: "Outro" }).getByRole("button").first().click();
  await manager(page).getByLabel("Nome do novo componente").fill("Fab");
  await button(manager(page), "+ Cadastrar").click();
  await expect(manager(page).getByText("Componente <Fab /> adicionado ao catálogo de Outro.", { exact: true })).toHaveClass(/text-success/);
  await expect(unverified).toHaveClass(/text-warning/);
});

test("the last profile chosen wins while an earlier one is still being checked", async ({ page }) => {
  await createWithProfiles(page);
  const check = await holdAnswer(page, "unresolved_profile_imports");
  await pick(page);
  await check.held();
  await pick(page, "Outro");
  await expect(profileButton(page)).toContainText("Outro");
  await check.release();
  await expect(question(page)).toHaveCount(0);
  await expect(profileButton(page)).toContainText("Outro");
});

test("choosing the active profile again gives up a switch that is still being checked", async ({ page }) => {
  await createWithProfiles(page);
  const check = await holdAnswer(page, "unresolved_profile_imports");
  await pick(page);
  await check.held();
  await pick(page, "shadcn/ui");
  await check.release();
  await expect(question(page)).toHaveCount(0);
  expect(await active(page)).toBe("shadcn");
});

test("deleting a profile gives up a switch that is still being checked", async ({ page }) => {
  await createWithProfiles(page);
  const check = await holdAnswer(page, "unresolved_profile_imports");
  await pick(page);
  await check.held();
  await openManager(page);
  await button(manager(page), "Excluir Material 3").click();
  await expect(manager(page).getByRole("list", { name: "Design Systems disponíveis" }).getByRole("listitem")).toHaveCount(2);
  await check.release();
  await twoFrames(page);
  await expect(question(page)).toHaveCount(0);
  expect(await active(page)).toBe("shadcn");
});

test("a project opened during the check is not switched", async ({ page }) => {
  await createWithProfiles(page);
  const check = await holdAnswer(page, "unresolved_profile_imports");
  await pick(page);
  await check.held();
  await open(page, blog);
  await check.release();
  await expect(question(page)).toHaveCount(0);
  await expect(profileButton(page)).toContainText("shadcn/ui");
});

test("the manager stays as it was when the switch is cancelled", async ({ page }) => {
  await createWithProfiles(page);
  await openManager(page);
  const use = button(manager(page), "Usar este DS");
  await use.click();
  await expect(question(page)).toContainText(missingText);
  await button(question(page), "Cancelar").click();
  await expect(use).toBeEnabled();
  await expect(use).toBeFocused();

  // These would otherwise change the profile that is still active.
  await manager(page).getByLabel("Nome do novo componente").fill("Fab");
  await button(manager(page), "+ Cadastrar").click();
  await button(question(page), "Cancelar").click();
  await expect(manager(page).getByLabel("Nome do novo componente")).toHaveValue("Fab");
  await expect(manager(page).getByText(/adicionado ao catálogo/)).toHaveCount(0);

  // The manager closes and Tokens opens only for the profile that was chosen.
  const tokens = button(manager(page), "Gerenciar tokens com o agente");
  await tokens.click();
  await button(question(page), "Cancelar").click();
  await expect(tokens).toBeVisible();
  await expect(canvasArea(page)).toHaveAttribute("aria-current", "page");
  expect(await active(page)).toBe("shadcn");
  expect(await read(page, "designSystemRequests")).toEqual([]);

  await tokens.click();
  await button(question(page), "Trocar mesmo assim").click();
  await expect(manager(page)).toHaveCount(0);
  await expect(canvasArea(page)).toHaveAttribute("aria-current", "page");
  await expect(button(canvasTools(page), "Tokens")).toHaveAttribute("aria-current", "page");
  await expect(profileButton(page)).toContainText("Material 3");
});

test("the manager keeps the focus when the button of the switch is gone", async ({ page }) => {
  await createWithProfiles(page);
  await openManager(page);
  await button(manager(page), "Usar este DS").click();
  await button(question(page), "Trocar mesmo assim").click();
  await expect(manager(page).getByRole("listitem").filter({ hasText: "Material 3" }).getByRole("button")).toBeFocused();
});

for (const [missing, notice] of [
  [["@mui/material"], "2 componentes de Material 3 não existem neste projeto."],
  [[], null],
]) {
  test(`the manager says after creating and deleting that ${notice ? "components are" : "nothing is"} missing`, async ({ page }) => {
    await createWithProfiles(page, missing);
    // Material 3 is what becomes active when the current one is deleted.
    await page.evaluate(async () => {
      const { designSystems } = await window.__TAURI_INTERNALS__.invoke("get_workspace_state", {});
      designSystems.unshift(designSystems.splice(1, 1)[0]);
      window.missingImports["custom-ui"] = window.missingImports.material;
    });
    await openManager(page);
    await button(manager(page), "Clonar").click();
    await manager(page).getByLabel("Nome do Design System").fill("Marca");
    await button(manager(page), "Criar e ativar").click();
    await expect(manager(page).getByText('Design System "Marca" criado e ativado!')).toHaveClass(/text-success/);
    const warning = manager(page).getByText(/neste projeto\.$/);
    if (notice) await expect(warning).toHaveText("2 componentes de Marca não existem neste projeto.");
    else await expect(warning).toHaveCount(0);
    await expect(question(page)).toHaveCount(0);

    await button(manager(page), "Excluir Marca").click();
    await expect(profileButton(page)).toContainText("Material 3");
    if (notice) {
      await expect(warning).toHaveText(`Material 3 agora é o Design System ativo. ${notice}`);
      await expect(warning).toHaveClass(/text-warning/);
    } else await expect(warning).toHaveCount(0);
    await expect(question(page)).toHaveCount(0);
  });
}

test("deleting a profile that is not active checks nothing", async ({ page }) => {
  await createWithProfiles(page);
  await openManager(page);
  await button(manager(page), "Excluir Material 3").click();
  await expect(manager(page).getByRole("list", { name: "Design Systems disponíveis" }).getByRole("listitem")).toHaveCount(2);
  expect(await read(page, "importChecks")).toEqual([]);
});

test("the output of the project lists what the active profile lacks", async ({ page }) => {
  await createWithProfiles(page, ["@/components/Card", "@mui/material\n"]);
  await pick(page);
  await button(question(page), "Trocar mesmo assim").click();
  await run(page).click();
  await expectAppOpenOnce(page);
  await button(bar(page), "Mais opções do projeto").click();
  await button(menu(page), "Ver detalhes").click();
  const output = page.getByRole("region", { name: "Saída do servidor local" });
  await expect(output).toContainText("Importações de Material 3 que não existem neste projeto");
  await expect(output.getByRole("listitem")).toHaveText(["@/components/Card", "@mui/material⏎"]);
  await pick(page, "shadcn/ui");
  await expect(output.getByRole("listitem")).toHaveCount(0);
});

test("the manager keeps one shadcn entry and several registries when switching libraries", async ({ page }) => {
  await page.evaluate(async () => {
    const { designSystems: [ds] } = await window.__TAURI_INTERNALS__.invoke("get_workspace_state", {});
    const shared = { ...ds, description: "", promptGuidelines: "" };
    window.projectDocuments = {
      activeDesignSystemId: "shadcn-base-ui",
      designSystems: [
        { ...shared, id: "shadcn-ui" },
        { ...shared, id: "shadcn-base-ui", primitives: "base-ui" },
      ],
      detectedShadcn: { uiAlias: "@app/ui", registries: ["@studio", "@cupertinoui"], base: "base" },
      componentCatalog: {
        localComponents: [],
        libraries: { declared: ["base", "aria"], byFile: { "Button.tsx": ["radix"], "Dialog.tsx": ["base"] } },
      },
    };
    window.registryImport = {
      detectedBases: ["radix", "base", "aria"],
      components: [{
        id: "picker", name: "Picker", importPath: "@/components/ui/picker", filePath: "src/components/ui/picker.tsx",
        exportType: "named", props: [], description: null, sourcePreview: "",
      }],
    };
    window.dialogPath = "/projects/Existing";
  });
  await button(page, "Abrir projeto").click();
  await profileButton(page).click();
  await expect(bar(page).getByText("Design Systems (1)")).toBeVisible();
  await expect(bar(page).getByText(/Detecção automática ·/)).toBeVisible();
  await button(bar(page), "Criar / Gerenciar Design Systems...").click();
  const dialog = manager(page);
  await expect(dialog.getByRole("listitem").filter({ hasText: "shadcn/ui" })).toHaveCount(1);
  const registries = dialog.getByRole("list", { name: "Registries do projeto" }).getByRole("listitem");
  await expect(registries).toHaveText(["@shadcn", "@studio", "@cupertinoui"]);
  const detected = dialog.getByRole("region", { name: "Bibliotecas detectadas" });
  await expect(detected).toContainText("Radix UI1 arquivo");
  await expect(detected).toContainText("Base UI1 arquivo · package.json · components.json");
  await expect(detected).toContainText("React Ariapackage.json");
  await expect(button(dialog, "Base UI")).toBeHidden();
  expect(await read(page, "importChecks")).toEqual([]);
  await dialog.getByText("Opções avançadas", { exact: true }).click();
  await expect(button(dialog, "Base UI")).toHaveAttribute("aria-pressed", "true");
  await dialog.getByLabel("Descrição", { exact: true }).fill("Rascunho");
  await button(dialog, "Radix UI").click();
  await expect(button(dialog, "Radix UI")).toHaveAttribute("aria-pressed", "true");
  expect(await active(page)).toBe("shadcn-ui");
  await expect(dialog.getByText(/O components.json usa outra base/)).toBeVisible();
  await expect(dialog.getByLabel("Descrição", { exact: true })).toHaveValue("Rascunho");
  await expect(registries).toHaveText(["@shadcn", "@studio", "@cupertinoui"]);
  await button(dialog, "Aplicar configuração").click();
  await expect(button(dialog, "Base UI")).toHaveAttribute("aria-pressed", "true");
  await twoFrames(page);
  await expect(dialog.getByLabel("Prefixo de importação")).toHaveValue("@app/ui");
  expect(await active(page)).toBe("shadcn-base-ui");
  expect(await read(page, "shadcnRequests")).toEqual([]);
  await dialog.getByLabel("URL, caminho ou JSON do shadcn registry.json").fill("registry.json");
  await button(dialog, "Importar registry.json").click();
  await expect(dialog.getByRole("status")).toContainText("Radix UI, Base UI, React Aria");
  await expect(dialog.getByText("<Picker />")).toBeVisible();
  await expect(button(dialog, "Base UI")).toHaveAttribute("aria-pressed", "true");
  expect(await read(page, "shadcnRequests")).toEqual(["import_shadcn_registry"]);
  expect(await commands(page)).toEqual([]);
});

test("a new shadcn project uses Radix automatically after opening a Base UI project", async ({ page }) => {
  await page.evaluate(async () => {
    const { designSystems: [ds] } = await window.__TAURI_INTERNALS__.invoke("get_workspace_state", {});
    window.projectDocuments = {
      activeDesignSystemId: "shadcn-base-ui",
      designSystems: [
        { ...ds, id: "shadcn-base-ui", primitives: "base-ui" },
        { ...ds, id: "shadcn-ui" },
      ],
      detectedShadcn: { uiAlias: "@/components/ui", registries: [], base: "base" },
    };
    window.dialogPath = "/projects/Previous";
  });
  await button(page, "Abrir projeto").click();
  await button(page, "Projetos").click();
  expect(await active(page)).toBe("shadcn-base-ui");
  await page.evaluate(() => { window.dialogPath = "/projects"; });
  await create(page);
  expect(await active(page)).toBe("shadcn-ui");
});

test("external library and registry changes update an open manager without losing its draft", async ({ page }) => {
  await page.evaluate(async () => {
    const { designSystems: [ds] } = await window.__TAURI_INTERNALS__.invoke("get_workspace_state", {});
    window.dialogPath = "/projects/External";
    window.projectDocuments = {
      activeDesignSystemId: "shadcn-ui",
      designSystems: [{ ...ds, id: "shadcn-ui", promptGuidelines: "", description: "" }],
      detectedShadcn: { uiAlias: "@app/ui", registries: [], base: "radix" },
      componentCatalog: { localComponents: [], libraries: { declared: ["radix"], byFile: {} } },
    };
  });
  await button(page, "Abrir projeto").click();
  await profileButton(page).click();
  await button(bar(page), "Criar / Gerenciar Design Systems...").click();
  const dialog = manager(page);
  const detected = dialog.getByRole("region", { name: "Bibliotecas detectadas" });
  const draft = dialog.getByLabel("Descrição", { exact: true });
  await expect(detected).toContainText("Radix UI");
  await draft.fill("Rascunho local");
  await page.evaluate(() => window.emitCatalogUpdate({
    detectedShadcn: { uiAlias: "@app/ui", registries: ["@studio"], base: "base" },
    componentCatalog: { localComponents: [], libraries: { declared: ["aria"], byFile: { "Button.tsx": ["base"] } } },
  }));
  await expect(detected).toContainText("Base UI1 arquivo · components.json");
  await expect(detected).toContainText("React Ariapackage.json");
  await expect(detected).not.toContainText("Radix UI");
  await expect(dialog.getByRole("list", { name: "Registries do projeto" })).toContainText("@studio");
  await page.evaluate(() => {
    window.emitCatalogUpdate({ targetRepoPath: "/projects/Old", detectedShadcn: null });
    window.emitCatalogUpdate({ activeDesignSystemId: "shadcn-base-ui", detectedShadcn: null });
  });
  await twoFrames(page);
  await expect(detected).toContainText("components.json");
  await page.evaluate(() => window.emitCatalogUpdate({
    detectedShadcn: null,
    componentCatalog: { localComponents: [], libraries: { declared: [], byFile: {} } },
  }));
  await expect(detected).toContainText("Nenhuma biblioteca identificada");
  await expect(dialog.getByText("@studio", { exact: true })).toBeHidden();
  await expect(draft).toHaveValue("Rascunho local");
  expect(await active(page)).toBe("shadcn-ui");
  expect(await read(page, "shadcnRequests")).toEqual([]);
});

test("a chosen .fig shows its thumbnail and size before anything is created", async ({ page }) => {
  await page.evaluate(() => {
    window.figPreview = {
      bytes: 269_620_138, images: 341,
      thumbnail: "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='400' height='225'%3E%3Crect width='400' height='225' fill='teal'/%3E%3C/svg%3E",
    };
    window.dialogPath = "/downloads/Material Dashboard (Community).fig";
  });
  await page.getByRole("button", { name: /^Importar do Figma/ }).click();
  const file = page.getByRole("button", { name: /^Arquivo do Figma/ });
  await file.click();
  await expect(page.getByRole("img", { name: "Miniatura de Material Dashboard (Community).fig" })).toBeVisible();
  await expect(page.getByText("270 MB · 341 imagens")).toBeVisible();
  const name = page.getByLabel("Nome do projeto");
  await expect(name).toHaveValue("Material Dashboard");
  expect(await commands(page)).toEqual([]);

  // Another file replaces the suggestion, but not a name that the person wrote.
  await page.evaluate(() => { window.dialogPath = "/downloads/Loja.fig"; window.figPreview = null; });
  await file.click();
  await expect(name).toHaveValue("Loja");
  await expect(page.getByText("Este arquivo não traz miniatura.")).toBeVisible();
  await name.fill("Minha loja");
  await page.evaluate(() => { window.dialogPath = "/downloads/Outra.fig"; });
  await file.click();
  await expect(name).toHaveValue("Minha loja");

  await page.evaluate(() => { window.figPreviewError = "Invalid input: Escolha uma cópia local do Figma com extensão .fig."; });
  await file.click();
  await expect(page.getByRole("alert")).toHaveText("Escolha uma cópia local do Figma com extensão .fig.");
  await expect(file).toHaveAccessibleName("Arquivo do Figma Outra.fig");
});

test("the creation says which step it is in", async ({ page }) => {
  await page.evaluate(() => {
    window.creationStep = "copying";
    window.creationGate = new Promise((resolve) => { window.finishCreation = resolve; });
  });
  await page.getByRole("button", { name: /^Em branco/ }).click();
  await page.getByLabel("Nome do projeto").fill("Vitrine");
  await page.getByLabel("Local da nova pasta").click();
  await button(page, "Criar projeto").click();
  const status = page.getByRole("status").filter({ hasText: "Etapa 3 de 4" });
  await expect(status).toHaveText("Copiando os arquivos para a pasta… Etapa 3 de 4");
  await expect(status).toBeInViewport();
  await page.evaluate(() => window.finishCreation());
  await expect(page.getByTitle(`Trocar repositório de código · ${vitrine}`)).toBeVisible();
});

test("who only has the link of a template reaches the file and leaves the credit in the project", async ({ page }) => {
  await page.getByRole("button", { name: /^Importar do Figma/ }).click();
  const link = page.getByLabel("Link da Community");
  await expect(button(page, "Abrir")).toBeDisabled();
  await link.fill("https://www.figma.com/design/abc");
  await expect(link).toHaveAttribute("aria-invalid", "true");
  await expect(button(page, "Abrir")).toBeDisabled();
  await expect(page.getByLabel("Licença")).toBeHidden();

  await link.fill("https://www.figma.com/community/file/1449/painel?fuid=99");
  const steps = page.getByRole("region", { name: "Do link ao arquivo" }).getByRole("listitem");
  await expect(steps).toHaveCount(4);
  await expect(steps.nth(2)).toContainText("Save local copy");
  await button(page, "Abrir").click();
  expect(await read(page, "openedPages")).toEqual(["https://www.figma.com/community/file/1449/painel"]);

  await page.evaluate(() => { window.dialogPath = "/downloads/Painel (Community).fig"; });
  await page.getByRole("button", { name: /^Arquivo do Figma/ }).click();
  await expect(steps).toHaveCount(0);
  await page.getByLabel("Autor").fill("Estúdio Azul");
  await page.getByLabel("Licença").fill("CC BY 4.0");
  await page.evaluate(() => { window.dialogPath = "/projects"; });
  await page.getByLabel("Local da nova pasta").click();
  await button(page, "Criar projeto").click();
  await expect(page.getByTitle("Trocar repositório de código · /projects/Painel")).toBeVisible();
  expect((await read(page, "projectRequests")).at(-1).source).toEqual({
    mode: "figma", path: "/downloads/Painel (Community).fig",
    origin: { title: "Painel", url: "https://www.figma.com/community/file/1449/painel", author: "Estúdio Azul", license: "CC BY 4.0" },
  });
});
