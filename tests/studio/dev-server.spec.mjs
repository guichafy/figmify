import { test, expect, origin, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (container, name) => container.getByRole("button", { name, exact: true });
const areas = (page) => page.getByRole("navigation", { name: "Áreas do projeto" });
const tools = (page) => page.getByRole("navigation", { name: "Ferramentas de Code" });

const samplePlan = () => ({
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
      revision: "rev-vite-1",
      trusted: false,
      dependenciesInstalled: true,
      portBlocked: false,
    },
    {
      id: "apps/web:dev",
      name: "apps/web · dev",
      framework: "next",
      frameworkLabel: "Next.js",
      packageManager: "pnpm",
      scriptName: "dev",
      scriptCommand: "next dev",
      displayCommand: "pnpm run dev (em apps/web)",
      cwdRelative: "apps/web",
      defaultPort: 3000,
      revision: "rev-next-1",
      trusted: false,
      dependenciesInstalled: false,
      portBlocked: false,
    },
  ],
});

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.goto(origin);
  await button(page, "Abrir projeto").click();
});

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

test("hides the dev server control when no local server is detected", async ({ page }) => {
  await button(areas(page), "Code").click();
  await expect(tools(page).getByRole("button", { name: /^Iniciar / })).toHaveCount(0);
});

test("requires first-time confirmation, autofills Browser without disrupting ACP, and remembers trust", async ({ page }) => {
  await page.evaluate((plan) => { window.devServerPlan = plan; }, samplePlan());
  await button(areas(page), "Code").click();

  const startBtn = button(tools(page), "Iniciar Vite");
  await expect(startBtn).toBeVisible();
  await expect(startBtn).toBeInViewport({ ratio: 1 });

  // Switch target via split dropdown menu and back to Vite.
  await button(tools(page), "Escolher servidor local").click();
  const menu = page.getByRole("menu", { name: "Servidores locais detectados" });
  await expect(menu).toContainText("apps/web · dev");
  await menu.getByRole("menuitemradio", { name: /apps\/web · dev/ }).click();
  await expect(button(tools(page), "Iniciar Next.js")).toBeVisible();

  await button(tools(page), "Escolher servidor local").click();
  await page.getByRole("menu", { name: "Servidores locais detectados" })
    .getByRole("menuitemradio", { name: /\bdev\b.*Vite/ }).click();
  await expect(startBtn).toBeVisible();

  // First start opens the native confirmation dialog. Cancel must not launch.
  await startBtn.click();
  const dialog = page.getByRole("dialog", { name: /Iniciar servidor de desenvolvimento/ });
  await expect(dialog).toContainText("/projects/Loja");
  await expect(dialog).toContainText("pnpm run dev");
  await expect(dialog).toContainText("vite");
  await button(dialog, "Cancelar").click();
  await expect(dialog).toBeHidden();
  expect(await page.evaluate(() => window.devServerRequests)).toEqual([]);

  // Confirm starts the server and fills the URL in Navegador without auto-opening Chrome.
  await startBtn.click();
  await button(dialog, "Confiar e iniciar").click();
  await expect(dialog).toBeHidden();
  await expect(button(tools(page), "Vite · :5173")).toBeVisible();
  expect(await page.evaluate(() => window.browserRequests)).toEqual([]);

  // Clicking the live pill switches to Navegador with URL pre-filled and explicit CTA.
  await button(tools(page), "Vite · :5173").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  await expect(browser.getByLabel("URL do servidor local")).toHaveValue("http://localhost:5173/");
  await expect(button(browser, "Abrir no Navegador")).toBeVisible();
  await button(browser, "Abrir no Navegador").click();
  await expect(browser.getByRole("img")).toBeVisible();
  expect(await page.evaluate(() => window.browserRequests)).toHaveLength(1);

  // Stop keeps the Chrome browser open and next start skips the confirmation dialog.
  await button(tools(page), "Parar servidor local").click();
  await expect(button(tools(page), "Iniciar Vite")).toBeVisible();
  await expect(browser.getByRole("img")).toBeVisible();

  await button(tools(page), "Iniciar Vite").click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(button(tools(page), "Vite · :5173")).toBeVisible();
  const requests = await page.evaluate(() => window.devServerRequests);
  expect(requests.map((r) => [r.command, r.trust])).toEqual([
    ["start_dev_server", true],
    ["stop_dev_server", undefined],
    ["start_dev_server", false],
  ]);
});

test("allows stop/restart while Code agent is busy and integrates with Fast Refresh and Output drawer", async ({ page }) => {
  await page.evaluate((plan) => {
    plan.targets[0].trusted = true;
    window.devServerPlan = plan;
    window.fastRefreshPlan = {
      configFile: "vite.config.mjs",
      createConfig: true,
      plugin: "@vitejs/plugin-react",
      command: null,
      lockFile: null,
      revision: "fr-1",
    };
    window.permissionRequests = [{ title: "Editar App.tsx?" }];
  }, samplePlan());

  await button(areas(page), "Code").click();
  await button(tools(page), "Iniciar Vite").click();
  await expect(button(tools(page), "Vite · :5173")).toBeVisible();

  // Configure Fast Refresh and use the direct "Reiniciar servidor" button in the success banner.
  await button(page, "Configurar Fast Refresh").click();
  const frDialog = page.getByRole("dialog", { name: /Fast Refresh/ });
  await button(frDialog, "Aplicar configuração").click();
  await expect(page.getByRole("status")).toContainText("Fast Refresh configurado");
  await button(page, "Reiniciar servidor").click();
  expect(
    await page.evaluate(() => window.devServerRequests.filter((r) => r.command === "restart_dev_server")),
  ).toHaveLength(1);

  // Start a Code agent turn that pauses on permission (busy = true); server controls stay enabled.
  const chatInput = page.getByRole("textbox", { name: "Pedido ao agente" });
  await chatInput.fill("Ajuste o botão");
  await chatInput.press("Enter");
  await expect(button(page, "Permitir uma vez")).toBeVisible();
  await expect(button(tools(page), "Reiniciar servidor local")).toBeEnabled();
  await expect(button(tools(page), "Parar servidor local")).toBeEnabled();
  await button(tools(page), "Reiniciar servidor local").click();
  await button(page, "Permitir uma vez").click();
  await expect(page.getByRole("log")).toContainText("Resposta de code");

  // Unexpected server crash auto-opens the Output drawer with error alert and supports clear/close.
  await page.evaluate(() => {
    window.emitDevServerUpdate({
      status: "error",
      url: null,
      port: null,
      error: "A porta configurada já está em uso por outro processo.",
      logs: [
        { id: 1, stream: "stderr", text: "Error: listen EADDRINUSE: address already in use :::5173" },
      ],
    });
  });
  const output = page.getByRole("region", { name: "Saída do servidor local" });
  await expect(output).toBeVisible();
  await expect(output.getByRole("alert")).toContainText("já está em uso");
  await expect(output).toContainText("EADDRINUSE");

  await button(output, "Limpar saída do servidor").click();
  await expect(output).toContainText("Nenhuma saída registrada ainda.");
  await button(output, "Fechar saída do servidor").click();
  await expect(output).toBeHidden();
});

test("confirms a verified Vite conflict in Code Connect and retries only the approved attempt", async ({ page }) => {
  await page.evaluate((plan) => {
    plan.targets[0].trusted = true;
    window.devServerPlan = plan;
  }, samplePlan());
  await button(areas(page), "Code").click();
  await button(tools(page), "Code Connect").click();
  await expect(button(tools(page), "Iniciar Vite")).toBeVisible();
  const conflict = {
    status: "error", activeTargetId: "root:dev", url: null, port: null,
    error: "O Vite deste projeto já está em execução na porta 5173.",
    candidates: [{ id: "first", port: 5173, pid: 57044, url: null }],
  };
  await page.evaluate((patch) => window.emitDevServerUpdate(patch), conflict);
  const output = page.getByRole("region", { name: "Saída do servidor local" });
  const open = button(output, "Liberar porta…");
  await expect(open).toBeInViewport({ ratio: 1 });
  await open.click();
  const dialog = page.getByRole("dialog", { name: "Liberar a porta 5173?" });
  await expect(dialog).toContainText("PID 57044");
  await expect(dialog).toContainText("pnpm run dev");
  await button(dialog, "Cancelar").click();
  await expect(dialog).toBeHidden();
  expect(await page.evaluate(() => window.devServerRequests)).toEqual([]);

  await open.click();
  await page.evaluate(() => { window.devServerConflictError = "O processo ou o projeto mudou."; });
  await button(dialog, "Encerrar e iniciar").click();
  await expect(output.getByRole("alert")).toContainText("O processo ou o projeto mudou.");
  await expect(open).toBeHidden();

  conflict.candidates[0].id = "second";
  await page.evaluate((patch) => {
    window.devServerConflictError = null;
    window.emitDevServerUpdate(patch);
  }, conflict);
  await open.click();
  await button(dialog, "Encerrar e iniciar").click();
  await expect(dialog).toBeHidden();
  await expect(button(tools(page), "Vite · :5173")).toBeVisible();
  expect(await page.evaluate(() => window.devServerRequests)).toEqual([
    { command: "resolve_dev_server_conflict", conflictId: "first", action: "restart" },
    { command: "resolve_dev_server_conflict", conflictId: "second", action: "restart" },
  ]);
});

test("offers a verified external Vite, detaches without stopping it and confirms replacement separately", async ({ page }) => {
  await page.evaluate((plan) => {
    plan.targets[0].trusted = true;
    window.devServerPlan = plan;
    window.viteInstances = [{ id: "vite-existing", port: 5174, pid: 57044, url: "http://127.0.0.1:5174/" }];
  }, samplePlan());
  await button(areas(page), "Code").click();
  await button(tools(page), "Code Connect").click();
  const start = button(tools(page), "Iniciar Vite");
  const output = page.getByRole("region", { name: "Saída do servidor local" });
  await expect(output).toContainText("127.0.0.1:5174");
  await expect(output.getByRole("alert")).toHaveCount(0);
  await button(output, "Fechar saída do servidor").click();
  await button(tools(page), "Vite disponível").click();
  await button(output, "Conectar ao servidor").click();
  await expect(button(tools(page), "Reiniciar servidor local")).toHaveCount(0);
  await expect(button(tools(page), "Parar servidor local")).toHaveCount(0);
  await button(tools(page), "Vite · :5174 · externo").click();
  await expect(page.getByLabel("URL do servidor local")).toHaveValue("http://127.0.0.1:5174/");
  expect(await page.evaluate(() => window.browserRequests)).toEqual([]);
  await button(tools(page), "Desconectar do Vite").click();
  await expect(start).toBeVisible();
  await start.click();
  await button(output, "Encerrar e iniciar…").click();
  const dialog = page.getByRole("dialog", { name: "Liberar a porta 5174?" });
  await button(dialog, "Cancelar").click();
  await expect(button(output, "Conectar ao servidor")).toBeVisible();
  await button(output, "Encerrar e iniciar…").click();
  await button(dialog, "Encerrar e iniciar").click();
  await expect(button(tools(page), "Vite · :5173")).toBeVisible();
  await expect(button(tools(page), "Parar servidor local")).toBeVisible();
  const actions = await page.evaluate(() => window.devServerRequests.filter(r => r.command === "resolve_dev_server_conflict"));
  expect(actions).toEqual([
    { command: "resolve_dev_server_conflict", conflictId: "vite-existing", action: "connect" },
    { command: "resolve_dev_server_conflict", conflictId: "vite-existing", action: "restart" },
  ]);
});

test("discovers multiple ports on entry, refreshes the list and connects to the selected Vite only", async ({ page }) => {
  await page.evaluate((plan) => {
    plan.targets[0].trusted = true;
    window.devServerPlan = plan;
    window.viteInstances = [
      { id: "default", port: 5173, pid: 57044, url: "http://127.0.0.1:5173/" },
      { id: "alternate", port: 6210, pid: 57045, url: "http://[::1]:6210/" },
    ];
  }, samplePlan());
  await button(areas(page), "Code").click();
  const output = page.getByRole("region", { name: "Saída do servidor local" });
  await expect(button(tools(page), "Vite · 2 instâncias")).toBeVisible();
  await expect(output.getByRole("radio", { name: /5173.*Porta configurada/ })).toBeChecked();
  const alternate = output.getByRole("radio", { name: /6210.*57045/ });
  await alternate.check();
  await button(output, "Encerrar e iniciar…").click();
  const confirmation = page.getByRole("dialog", { name: "Liberar a porta 6210?" });
  await expect(confirmation).toContainText("PID 57045");
  await button(confirmation, "Cancelar").click();
  await page.evaluate(() => {
    window.viteInstances.push({ id: "third", port: 6790, pid: 57046, url: "http://127.0.0.1:6790/" });
  });
  await button(output, "Atualizar instâncias do Vite").click();
  await expect(output.getByRole("radio")).toHaveCount(3);
  await expect(alternate).toBeChecked();
  expect(await page.evaluate(() => window.devServerRequests)).toEqual([]);
  await button(output, "Conectar ao servidor").click();
  await button(tools(page), "Vite · :6210 · externo").click();
  await expect(page.getByLabel("URL do servidor local")).toHaveValue("http://[::1]:6210/");
  expect(await page.evaluate(() => window.devServerRequests)).toEqual([
    { command: "resolve_dev_server_conflict", conflictId: "alternate", action: "connect" },
  ]);
});

test("refreshes external instances on focus and never launches the script when the list empties", async ({ page }) => {
  await page.evaluate((plan) => {
    plan.targets[0].trusted = true;
    window.devServerPlan = plan;
  }, samplePlan());
  await button(areas(page), "Code").click();
  await expect(button(tools(page), "Iniciar Vite")).toBeVisible();
  await page.evaluate(() => {
    window.viteInstances = [{ id: "new", port: 7890, pid: 5231, url: "http://127.0.0.1:7890/" }];
    window.dispatchEvent(new Event("focus"));
  });
  const output = page.getByRole("region", { name: "Saída do servidor local" });
  await expect(output).toContainText("127.0.0.1:7890");
  await page.evaluate(() => { window.viteInstances = []; });
  await button(output, "Atualizar instâncias do Vite").click();
  await expect(output).toContainText("Nenhuma instância do Vite disponível");
  await expect(button(tools(page), "Iniciar Vite")).toBeVisible();
  expect(await page.evaluate(() => window.devServerRequests)).toEqual([]);
});

const primaryVite = { id: "primary", port: 5173, pid: 10001, url: "http://127.0.0.1:5173/" };
const alternateVite = { id: "alternate", port: 6210, pid: 10002, url: "http://[::1]:6210/" };

async function enterWithInstances(page, instances, recommendedId = "root:dev") {
  await page.evaluate(({ plan, instances, recommendedId }) => {
    plan.targets[0].trusted = true;
    plan.recommendedId = recommendedId;
    window.devServerPlan = plan;
    window.viteInstances = instances;
  }, { plan: samplePlan(), instances, recommendedId });
  await button(areas(page), "Code").click();
}

test("restores the chosen Vite after reopening and keeps manual disconnect paused across reloads", async ({ page }) => {
  await enterWithInstances(page, [primaryVite, alternateVite]);
  const output = page.getByRole("region", { name: "Saída do servidor local" });
  await output.getByRole("radio", { name: /6210/ }).check();
  await button(output, "Conectar ao servidor").click();
  const connected = button(tools(page), "Vite · :6210 · externo");
  await expect(connected).toBeVisible();

  const instances = [primaryVite, { ...alternateVite, id: "new-ticket", pid: 10003 }];
  await page.reload();
  await button(page, "Abrir projeto").click();
  await enterWithInstances(page, instances, "apps/web:dev");
  await expect(connected).toBeVisible();
  await expect(output).toBeHidden();
  expect(await page.evaluate(() => window.devServerRequests)).toEqual([
    { command: "resolve_dev_server_conflict", conflictId: "new-ticket", action: "connect" },
  ]);
  expect(await page.evaluate(() => window.browserRequests)).toEqual([]);

  await button(tools(page), "Desconectar do Vite").click();
  await expect(button(tools(page), "Iniciar Vite")).toBeVisible();
  await page.reload();
  await button(page, "Abrir projeto").click();
  await enterWithInstances(page, instances);
  await expect(output.getByRole("radio", { name: /6210.*Última conexão/ })).toBeChecked();
  const reconnect = output.getByRole("checkbox", { name: "Reconectar automaticamente à porta 6210" });
  await expect(reconnect).not.toBeChecked();
  expect(await page.evaluate(() => window.devServerRequests)).toEqual([]);
  // Reconnecting closes the panel and unmounts the checkbox.
  await reconnect.click();
  await expect(connected).toBeVisible();
  await expect(output).toBeHidden();
});

test("waits for the saved endpoint after loss, recovers from stale tickets and never starts another server", async ({ page }) => {
  await page.clock.install();
  await enterWithInstances(page, [alternateVite]);
  await button(page, "Conectar ao servidor").click();
  const connected = button(tools(page), "Vite · :6210 · externo");
  await expect(connected).toBeVisible();
  await page.evaluate((other) => {
    window.viteInstances = [other];
    window.emitDevServerUpdate({
      status: "stopped", external: false, activeTargetId: null, url: null, port: null,
      error: "A conexão com o Vite externo foi perdida.",
    });
  }, primaryVite);
  await expect(page.getByText("Aguardando o Vite deste projeto.")).toBeVisible();
  await page.clock.fastForward(5500);
  await expect(button(tools(page), "Vite disponível")).toBeVisible();
  expect(await page.evaluate(() => window.devServerRequests)).toHaveLength(1);

  await page.evaluate((instance) => {
    window.viteInstances.push({ ...instance, id: "stale" });
    window.devServerConflictError = "O processo mudou.";
  }, alternateVite);
  await page.clock.fastForward(5500);
  await expect(page.getByRole("alert")).toContainText("O processo mudou.");
  await page.evaluate((instance) => {
    window.viteInstances = [{ ...instance, id: "returned", pid: 10004 }];
    window.devServerConflictError = null;
  }, alternateVite);
  await page.clock.fastForward(5500);
  await expect(connected).toBeVisible();
  expect(await page.evaluate(() => window.devServerRequests)).toEqual(
    ["alternate", "stale", "returned"].map(conflictId => ({
      command: "resolve_dev_server_conflict", conflictId, action: "connect",
    })),
  );
});

test("does not reconnect a remembered Vite if the script needs approval again", async ({ page }) => {
  await enterWithInstances(page, [primaryVite]);
  await button(page, "Conectar ao servidor").click();
  await expect(button(tools(page), "Vite · :5173 · externo")).toBeVisible();
  await page.reload();
  await button(page, "Abrir projeto").click();
  await page.evaluate(({ plan, instance }) => {
    plan.targets[0].revision = "new-script";
    window.devServerPlan = plan;
    window.viteInstances = [instance];
  }, { plan: samplePlan(), instance: primaryVite });
  await button(areas(page), "Code").click();
  await button(tools(page), "Iniciar Vite").click();
  const dialog = page.getByRole("dialog", { name: /Iniciar servidor de desenvolvimento/ });
  await expect(dialog).toBeVisible();
  await button(dialog, "Cancelar").click();
  expect(await page.evaluate(() => window.devServerRequests)).toEqual([]);
});

// Until Code asks for the install itself, its commands are called as the interface will.
const invoke = (page, command, args) => page.evaluate(
  ([name, input]) => window.__TAURI_INTERNALS__.invoke(name, input), [command, args],
);
const runArgs = {
  targetId: "root:dev", revision: "rev-vite-1", installRevision: "install-1", approve: true, forceInstall: false,
};
async function enterWithoutDependencies(page, steps) {
  await page.evaluate(([plan, installSteps]) => {
    plan.targets[0].install = {
      state: "missing", packages: [], displayCommand: "pnpm install",
      trusted: false, created: false, revision: "install-1",
    };
    window.devServerPlan = plan;
    window.installSteps = installSteps;
  }, [samplePlan(), steps]);
  await button(areas(page), "Code").click();
}

test("shows a running install, never offers to start over it, and cancels it", async ({ page }) => {
  await enterWithoutDependencies(page, ["wait", "wait"]);
  expect((await invoke(page, "run_project", runArgs)).status).toBe("installing");
  await expect(tools(page)).toContainText("Instalando dependências…");
  await expect(button(tools(page), "Iniciar Vite")).toHaveCount(0);

  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  await expect(browser).toContainText("Instalando dependências…");
  await expect(browser.getByRole("button", { name: /^Iniciar / })).toHaveCount(0);
  await button(browser, "Cancelar instalação").click();
  await expect(button(tools(page), "Iniciar Vite")).toBeVisible();

  expect((await invoke(page, "run_project", { ...runArgs, approve: false })).status).toBe("installing");
  await button(tools(page), "Cancelar instalação").click();
  await expect(button(tools(page), "Iniciar Vite")).toBeVisible();
  await page.evaluate(() => window.finishInstall());
  await expect(button(tools(page), "Iniciar Vite")).toBeVisible();
});

test("starts the server after the install and shows why an install failed", async ({ page }) => {
  await enterWithoutDependencies(page, [{ error: "Não há espaço em disco para instalar as dependências." }, "wait"]);
  await invoke(page, "run_project", runArgs);
  await expect(page.getByRole("alert")).toContainText("Não há espaço em disco");
  await invoke(page, "run_project", { ...runArgs, approve: false });
  await expect(tools(page)).toContainText("Instalando dependências…");
  await page.evaluate(() => window.finishInstall());
  await expect(button(tools(page), "Vite · :5173")).toBeVisible();
});

const shop = "/projects/Loja";
const blog = "/projects/Blog";

function trustedPlan(repoPath, target = {}) {
  const plan = samplePlan();
  plan.repoPath = repoPath;
  plan.targets = [{ ...plan.targets[0], trusted: true, ...target }];
  return plan;
}

// `Blog` uses the same script id as `Loja`, so only the project tells them apart.
const usePlans = (page, target = {}) => page.evaluate((plans) => {
  window.devServerPlans = plans;
  window.devServerPlan = plans["/projects/Loja"];
}, {
  [shop]: trustedPlan(shop, target),
  [blog]: trustedPlan(blog, { framework: "next", frameworkLabel: "Next.js", defaultPort: 3000 }),
});

async function openProject(page, path) {
  await button(page, "Projetos").click();
  await page.evaluate((value) => { window.dialogPath = value; }, path);
  await button(page, "Abrir projeto").click();
  await expect(page.getByTitle(`Trocar repositório de código · ${path}`)).toBeVisible();
}

const countCommands = (page) => page.evaluate(() => {
  const tauri = window.__TAURI_INTERNALS__;
  const invoke = tauri.invoke;
  window.commandCounts = {};
  tauri.invoke = (command, ...args) => {
    window.commandCounts[command] = (window.commandCounts[command] ?? 0) + 1;
    return invoke(command, ...args);
  };
});
const commandCount = (page, command) => page.evaluate((name) => window.commandCounts[name] ?? 0, command);

// Computes the next answer of `command` right away, but only delivers it when the returned
// `release` is called. `held` waits until the interface has asked for it.
async function holdAnswer(page, command) {
  const gate = await page.evaluateHandle((held) => {
    const tauri = window.__TAURI_INTERNALS__;
    const invoke = tauri.invoke;
    const gate = { asked: false };
    const released = new Promise((resolve) => { gate.release = resolve; });
    tauri.invoke = async (name, ...args) => {
      const answer = invoke(name, ...args);
      if (name !== held || gate.asked) return answer;
      gate.asked = true;
      await answer.catch(() => {});
      await released;
      return answer;
    };
    return gate;
  }, command);
  return {
    held: () => expect.poll(() => gate.evaluate(({ asked }) => asked)).toBe(true),
    // Two frames let every follow-up of the answer reach the screen.
    release: async () => {
      await gate.evaluate(({ release }) => release());
      await twoFrames(page);
    },
  };
}
const twoFrames = (page) => page.evaluate(async () => {
  for (let i = 0; i < 2; i++) await new Promise((resolve) => requestAnimationFrame(resolve));
});
const savedPreferences = (page) => page.evaluate(() => Object.fromEntries(
  Object.entries(localStorage).filter(([key]) => key.startsWith("figmify.vite.")),
));

// Also finds the controls while Canvas is showing.
const hiddenTools = (page) => page.locator("nav[aria-label='Ferramentas de Code']");
const toast = (page) => page.locator("[aria-live=polite].fixed");
const serverOutput = (page) => page.getByRole("region", { name: "Saída do servidor local", includeHidden: true });

async function expectOnlyBlog(page) {
  await expect(button(tools(page), "Iniciar Next.js")).toBeEnabled();
  await expect(tools(page)).not.toContainText("Vite");
  await expect(button(tools(page), "Saída do servidor local")).toHaveCount(0);
  await expect(serverOutput(page)).toHaveCount(0);
  await expect(page.locator("dialog[open]")).toHaveCount(0);
  // A toast goes away by itself, so waiting for an empty one would hide a leak.
  expect(await toast(page).textContent()).toBe("");
}

test("switching projects reloads the remembered server without leaking the previous one", async ({ page }) => {
  await usePlans(page);
  await page.evaluate((instance) => { window.viteInstances = [instance]; }, alternateVite);
  await button(areas(page), "Code").click();
  await button(page, "Conectar ao servidor").click();
  const connected = button(tools(page), "Vite · :6210 · externo");
  await expect(connected).toBeVisible();
  const saved = await savedPreferences(page);
  expect(Object.keys(saved)).toHaveLength(1);

  // Every committed frame counts, including the ones before effects run.
  await page.evaluate(() => {
    window.leakedFrames = [];
    new MutationObserver(() => {
      const repository = document.querySelector("[title$='/projects/Blog']");
      const controls = document.querySelector("nav[aria-label='Ferramentas de Code']")?.textContent ?? "";
      if (repository && controls.includes("Vite")) window.leakedFrames.push(controls);
    }).observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true });
  });
  await openProject(page, blog);
  await button(areas(page), "Code").click();
  await expectOnlyBlog(page);
  expect(await page.evaluate(() => window.leakedFrames)).toEqual([]);
  expect(await savedPreferences(page)).toEqual(saved);

  await openProject(page, shop);
  await button(areas(page), "Code").click();
  await expect(connected).toBeVisible();
  await expect(serverOutput(page)).toHaveCount(0);
  expect(await savedPreferences(page)).toEqual(saved);
  expect(await page.evaluate(() => window.devServerRequests)).toEqual(Array(2).fill(
    { command: "resolve_dev_server_conflict", conflictId: "alternate", action: "connect" },
  ));
  expect(await page.evaluate(() => window.browserRequests)).toEqual([]);
});

const start = (page) => button(tools(page), "Iniciar Vite").click();
const startFirst = async (page) => {
  await start(page);
  await expect(button(tools(page), "Vite · :5173")).toBeVisible();
};
const lateAnswers = [
  { name: "start", command: "start_dev_server", act: start },
  {
    name: "refused start", command: "start_dev_server", act: start,
    before: (page) => page.evaluate(() => { window.devServerStartError = "Invalid input: O script mudou."; }),
  },
  {
    name: "confirmed start", command: "start_dev_server", target: { trusted: false },
    act: async (page) => {
      await start(page);
      await button(page.getByRole("dialog"), "Confiar e iniciar").click();
    },
    // The dialog covers the page until the answer arrives. Close it to reach the other project.
    leave: (page) => page.evaluate(() => document.querySelector("dialog[open]").close()),
  },
  {
    name: "connection", command: "resolve_dev_server_conflict", instances: [alternateVite],
    act: (page) => button(page, "Conectar ao servidor").click(),
  },
  {
    name: "refused connection", command: "resolve_dev_server_conflict", instances: [alternateVite],
    before: (page) => page.evaluate(() => { window.devServerConflictError = "O processo mudou."; }),
    act: (page) => button(page, "Conectar ao servidor").click(),
  },
  {
    name: "stop", command: "stop_dev_server", before: startFirst,
    act: (page) => button(tools(page), "Parar servidor local").click(),
  },
  {
    name: "refused stop", command: "stop_dev_server",
    before: async (page) => {
      await startFirst(page);
      await page.evaluate(() => { window.devServerStopError = "O processo não respondeu."; });
    },
    act: (page) => button(tools(page), "Parar servidor local").click(),
  },
  {
    name: "restart", command: "restart_dev_server", before: startFirst,
    act: (page) => button(tools(page), "Reiniciar servidor local").click(),
  },
  {
    name: "refused restart", command: "restart_dev_server",
    before: async (page) => {
      await startFirst(page);
      await page.evaluate(() => { window.devServerPlan.targets = []; });
    },
    act: (page) => button(tools(page), "Reiniciar servidor local").click(),
  },
  {
    name: "cleared output", command: "clear_dev_server_logs",
    before: async (page) => {
      await startFirst(page);
      await button(tools(page), "Saída do servidor local").click();
    },
    act: (page) => button(page, "Limpar saída do servidor").click(),
  },
  {
    name: "refused cleared output", command: "clear_dev_server_logs",
    before: async (page) => {
      await startFirst(page);
      await button(tools(page), "Saída do servidor local").click();
      await page.evaluate(() => { window.devServerClearError = "A saída não pôde ser limpa."; });
    },
    act: (page) => button(page, "Limpar saída do servidor").click(),
  },
  {
    name: "discovery", command: "dev_server_state",
    act: (page) => page.evaluate(() => window.dispatchEvent(new Event("focus"))),
  },
];

for (const { name, command, target, instances = [], before, act, leave } of lateAnswers) {
  test(`drops the late answer of a ${name} from the previous project`, async ({ page }) => {
    await usePlans(page, target);
    await page.evaluate((list) => { window.viteInstances = list; }, instances);
    await button(areas(page), "Code").click();
    await expect(tools(page)).toContainText("Vite");
    await before?.(page);
    const late = await holdAnswer(page, command);
    await act(page);
    await late.held();
    await leave?.(page);

    await openProject(page, blog);
    await button(areas(page), "Code").click();
    await expectOnlyBlog(page);
    const saved = await savedPreferences(page);
    // A request of the new project stays pending when the old one ends.
    await page.evaluate(() => { window.devServerStartError = null; });
    const current = await holdAnswer(page, "start_dev_server");
    await button(tools(page), "Iniciar Next.js").click();
    await current.held();
    await late.release();
    await expect(button(tools(page), "Next.js · :3000")).toBeVisible();
    await expect(button(tools(page), "Parar servidor local")).toBeDisabled();
    await expect(tools(page)).not.toContainText("Vite");
    await expect(serverOutput(page)).toHaveCount(0);
    await expect(page.locator("dialog[open]")).toHaveCount(0);
    expect(await toast(page).textContent()).toBe("");
    expect(await savedPreferences(page)).toEqual(saved);
    await current.release();
    await expect(button(tools(page), "Parar servidor local")).toBeEnabled();
  });
}

test("a late refusal does not cancel the discovery of the new project", async ({ page }) => {
  await usePlans(page);
  await button(areas(page), "Code").click();
  await page.evaluate(() => { window.devServerStartError = "Invalid input: O script mudou."; });
  const refusal = await holdAnswer(page, "start_dev_server");
  await start(page);
  await refusal.held();
  const discovery = await holdAnswer(page, "dev_server_state");
  await openProject(page, blog);
  await discovery.held();
  await refusal.release();
  await discovery.release();
  await expect(hiddenTools(page)).toContainText("Iniciar Next.js");
});

test("drops an answer from the first visit when the same project opens again", async ({ page }) => {
  await usePlans(page);
  await button(areas(page), "Code").click();
  const first = await holdAnswer(page, "start_dev_server");
  await start(page);
  await first.held();
  await openProject(page, blog);
  await openProject(page, shop);
  await button(areas(page), "Code").click();
  await expect(button(tools(page), "Iniciar Vite")).toBeEnabled();

  const second = await holdAnswer(page, "stop_dev_server");
  await start(page);
  await button(tools(page), "Parar servidor local").click();
  await second.held();
  await expect(button(tools(page), "Iniciar Vite")).toBeDisabled();
  await first.release();
  await expect(button(tools(page), "Iniciar Vite")).toBeDisabled();
  await second.release();
  await expect(button(tools(page), "Iniciar Vite")).toBeEnabled();
});

test("keeps apart two projects that use the same repository", async ({ page }) => {
  await usePlans(page);
  await page.evaluate((plans) => {
    window.devServerPlans = plans;
  }, { [shop]: trustedPlan(shop), [blog]: trustedPlan(blog) });
  await button(areas(page), "Code").click();
  await page.evaluate((path) => { window.dialogPath = path; }, blog);
  await page.getByTitle(/^Trocar repositório de código/).click();
  await expect(page.getByTitle(`Trocar repositório de código · ${blog}`)).toBeVisible();
  await page.evaluate((instance) => {
    window.viteInstances = [instance];
    window.dispatchEvent(new Event("focus"));
  }, alternateVite);
  await button(page, "Conectar ao servidor").click();
  await expect(button(tools(page), "Vite · :6210 · externo")).toBeVisible();
  await button(tools(page), "Desconectar do Vite").click();
  await expect(button(tools(page), "Iniciar Vite")).toBeVisible();
  const saved = await savedPreferences(page);
  expect(Object.keys(saved)).toHaveLength(1);

  // Opening the repository itself as a project keeps the backend state, not the preference.
  await page.evaluate(() => { window.devServerStartError = "Falha antiga."; window.viteInstances = []; });
  const refusal = await holdAnswer(page, "start_dev_server");
  await start(page);
  await refusal.held();
  await openProject(page, blog);
  await button(areas(page), "Code").click();
  await expect(button(tools(page), "Iniciar Vite")).toBeEnabled();
  await refusal.release();
  expect(await toast(page).textContent()).toBe("");
  await page.evaluate((instance) => {
    window.viteInstances = [instance];
    window.dispatchEvent(new Event("focus"));
  }, alternateVite);
  await expect(serverOutput(page)).toContainText("[::1]:6210");
  await expect(page.getByRole("checkbox", { name: /Reconectar automaticamente/ })).toHaveCount(0);
  expect(await savedPreferences(page)).toEqual(saved);
});

test("choosing the same repository again looks for a server", async ({ page }) => {
  await button(areas(page), "Code").click();
  await expect(tools(page).getByRole("button", { name: /^Iniciar / })).toHaveCount(0);
  await usePlans(page);
  await page.getByTitle(/^Trocar repositório de código/).click();
  await expect(button(tools(page), "Iniciar Vite")).toBeVisible();
});

test("discovers the server once in Canvas and leaves polling and reconnection to Code", async ({ page }) => {
  await page.clock.install();
  await usePlans(page);
  await page.evaluate((instance) => { window.viteInstances = [instance]; }, alternateVite);
  await button(areas(page), "Code").click();
  await button(page, "Conectar ao servidor").click();
  await expect(button(tools(page), "Vite · :6210 · externo")).toBeVisible();
  await openProject(page, blog);
  await page.evaluate(() => { window.devServerRequests = []; });

  await countCommands(page);
  await openProject(page, shop);
  await expect.poll(() => commandCount(page, "dev_server_state")).toBe(1);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await page.clock.fastForward(20_000);
  expect(await commandCount(page, "dev_server_state")).toBe(1);
  expect(await page.evaluate(() => window.devServerRequests)).toEqual([]);

  // The instance found on opening may be long gone: Code only tries a fresh one.
  await page.evaluate((instance) => { window.viteInstances = [{ ...instance, id: "fresh" }]; }, alternateVite);
  await button(areas(page), "Code").click();
  await expect(button(tools(page), "Vite · :6210 · externo")).toBeVisible();
  expect(await page.evaluate(() => window.devServerRequests)).toEqual([
    { command: "resolve_dev_server_conflict", conflictId: "fresh", action: "connect" },
  ]);
  const checks = await commandCount(page, "dev_server_state");
  await button(areas(page), "Canvas & IR").click();
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  expect(await commandCount(page, "dev_server_state")).toBe(checks);
  expect(await page.evaluate(() => window.browserRequests)).toEqual([]);
});

test("looks for the server again after a Code turn, but not when its conversation is cleared", async ({ page }) => {
  await button(areas(page), "Code").click();
  await usePlans(page);
  await countCommands(page);
  const input = page.getByRole("textbox", { name: "Pedido ao agente" });
  await input.fill("Crie o projeto");
  await input.press("Enter");
  await expect(page.getByRole("log")).toContainText("Resposta de code");
  await expect(button(tools(page), "Iniciar Vite")).toBeVisible();
  expect(await commandCount(page, "dev_server_state")).toBe(1);

  await openProject(page, blog);
  await expect(hiddenTools(page)).toContainText("Iniciar Next.js");
  expect(await commandCount(page, "dev_server_state")).toBe(2);
});

test("an error or an available Vite waits for Code and stays closed once dismissed", async ({ page }) => {
  await usePlans(page);
  await page.evaluate((instance) => { window.viteInstances = [instance]; }, alternateVite);
  await openProject(page, blog);
  await countCommands(page);
  await openProject(page, shop);
  await expect.poll(() => commandCount(page, "dev_server_state")).toBe(1);
  await expect(serverOutput(page)).toHaveCount(0);

  const failure = hiddenTools(page).getByTitle(/^Última execução falhou/);
  const visits = [
    async () => {},
    async () => {
      await page.evaluate(() => {
        window.viteInstances = [];
        window.emitDevServerUpdate({ status: "error", activeTargetId: "root:dev", candidates: [], error: "O processo parou." });
      });
      await expect(failure).toHaveCount(1);
    },
    // The same message again is a new failure if the server recovered in between.
    async () => {
      await page.evaluate(() => window.emitDevServerUpdate({ status: "stopped", error: null }));
      await expect(failure).toHaveCount(0);
      await page.evaluate(() => window.emitDevServerUpdate({ status: "error", error: "O processo parou." }));
      await expect(failure).toHaveCount(1);
    },
  ];
  for (const change of visits) {
    await change();
    await expect(serverOutput(page)).toHaveCount(0);
    await button(areas(page), "Code").click();
    await button(serverOutput(page), "Fechar saída do servidor").click();
    await button(areas(page), "Canvas & IR").click();
    await button(areas(page), "Code").click();
    await expect(button(tools(page), "Saída do servidor local")).toBeVisible();
    await expect(serverOutput(page)).toHaveCount(0);
    await button(areas(page), "Canvas & IR").click();
  }
});

test("an announcement of the opened project never erases what was found in it", async ({ page }) => {
  // Without the two frames, the check below could still see the screen from before it.
  const announce = async () => {
    await page.evaluate(() => {
      const plan = window.devServerPlan;
      window.devServerPlan = null;
      window.emitDevServerUpdate({});
      window.devServerPlan = plan;
    });
    await twoFrames(page);
  };
  await usePlans(page);
  await countCommands(page);
  await openProject(page, blog);
  await expect.poll(() => commandCount(page, "dev_server_state")).toBe(1);
  await button(areas(page), "Code").click();
  await expect(button(tools(page), "Iniciar Next.js")).toBeVisible();
  await announce();
  await expect(button(tools(page), "Iniciar Next.js")).toBeVisible();

  // The same announcement while the project is still being read.
  const discovery = await holdAnswer(page, "dev_server_state");
  await openProject(page, shop);
  await discovery.held();
  await announce();
  await discovery.release();
  await expect(hiddenTools(page)).toContainText("Iniciar Vite");
});

test("keeps following a live server whose project became unreadable", async ({ page }) => {
  await usePlans(page);
  await button(areas(page), "Code").click();
  await startFirst(page);
  await page.evaluate(() => {
    window.devServerPlan = null;
    window.emitDevServerUpdate({ status: "error", url: null, port: null, error: "O processo parou." });
  });
  await expect(serverOutput(page).getByRole("alert")).toContainText("O processo parou.");
  await expect(button(tools(page), "Vite · :5173")).toHaveCount(0);
});

// React gives an element new props on every render, even when nothing changed on screen.
const watchCanvasRenders = (page) => page.evaluate(() => {
  const layers = document.querySelector("aside[aria-label^='Arquivos Figma']");
  const key = Object.keys(layers).find((name) => name.startsWith("__reactProps$"));
  let last = layers[key];
  window.canvasRenders = 0;
  window.countCanvasRender = () => {
    if (layers[key] !== last) window.canvasRenders++;
    last = layers[key];
  };
});

test("server output never renders the Canvas again", async ({ page }) => {
  await usePlans(page);
  await countCommands(page);
  await openProject(page, blog);
  await openProject(page, shop);
  await expect(hiddenTools(page)).toContainText("Iniciar Vite");
  const emit = (patches) => page.evaluate(async (list) => {
    for (const patch of list) {
      window.emitDevServerUpdate(patch);
      for (let i = 0; i < 2; i++) await new Promise((resolve) => requestAnimationFrame(resolve));
      window.countCanvasRender();
    }
    return window.canvasRenders;
  }, patches);
  const line = (id) => ({ id, stream: "stdout", text: `linha ${id}` });
  const installing = { status: "installing", activeTargetId: "root:dev", logs: [line(1)] };
  await watchCanvasRenders(page);
  // The status is news for the whole screen, and proves that the count works.
  expect(await emit([installing])).toBe(1);
  expect(await emit(Array.from({ length: 20 }, (_, i) => ({ logs: [line(i + 1), line(i + 2)] })))).toBe(1);
  // The other way around: a change that is not output still arrives.
  expect(await emit([{ status: "error", error: "O processo parou." }])).toBe(2);

  await button(areas(page), "Code").click();
  await expect(serverOutput(page)).toContainText("linha 20");
  await expect(serverOutput(page)).toContainText("linha 21");
  await page.evaluate((next) => window.emitDevServerUpdate({ logs: [next] }), line(22));
  await expect(serverOutput(page)).toContainText("linha 22");
  await expect(serverOutput(page)).not.toContainText("linha 21");
});

// The controller that the last committed frame gave to Code.
const exposeController = (page) => page.evaluate(() => {
  const root = document.getElementById("root");
  const container = root[Object.keys(root).find((name) => name.startsWith("__reactContainer$"))];
  const find = (fiber) => {
    for (let item = fiber; item; item = item.sibling) {
      const found = item.memoizedProps?.devServer ?? find(item.child);
      if (found) return found;
    }
  };
  window.serverController = () => find(container.stateNode.current);
});

test("the output of the previous repository is gone from the first frame of the next one", async ({ page }) => {
  await usePlans(page);
  await button(areas(page), "Code").click();
  await startFirst(page);
  await button(tools(page), "Saída do servidor local").click();
  await expect(serverOutput(page)).toContainText("Iniciando Vite");
  await exposeController(page);
  await page.evaluate(() => {
    window.leakedFrames = [];
    new MutationObserver(() => {
      if (!document.querySelector("[title$='/projects/Blog']")) return;
      window.frames++;
      const output = document.querySelector("[aria-label='Saída do servidor local']");
      if (output) window.leakedFrames.push(output.outerHTML);
      window.leakedFrames.push(...window.serverController().logs.read());
    }).observe(document.body, { subtree: true, childList: true, characterData: true, attributes: true });
    window.frames = 0;
    window.dialogPath = "/projects/Blog";
  });
  // Stays in Code, so nothing hides the output but the change of repository.
  await page.getByTitle(/^Trocar repositório de código/).click();
  await expect(button(tools(page), "Iniciar Next.js")).toBeVisible();
  expect(await page.evaluate(() => window.frames)).toBeGreaterThan(0);
  expect(await page.evaluate(() => window.leakedFrames)).toEqual([]);
});

test("a control kept from the previous project asks for nothing", async ({ page }) => {
  await usePlans(page);
  await page.evaluate((instance) => { window.viteInstances = [instance]; }, alternateVite);
  await button(areas(page), "Code").click();
  // The interface drops these controls. A request waiting for the agent may keep one.
  await exposeController(page);
  const keepController = () => page.evaluate(() => {
    (window.keptControllers ??= []).push(window.serverController());
  });
  await expect(button(page, "Conectar ao servidor")).toBeVisible();
  await keepController();
  await button(page, "Conectar ao servidor").click();
  await expect(button(tools(page), "Vite · :6210 · externo")).toBeVisible();
  await expect(button(tools(page), "Desconectar do Vite")).toBeEnabled();
  await keepController();
  await page.evaluate(() => { window.viteInstances = []; });
  await button(tools(page), "Desconectar do Vite").click();
  await expect(button(tools(page), "Iniciar Vite")).toBeEnabled();
  await keepController();
  // With the question open, the kept controller also holds an approval ready to be given.
  await page.evaluate(() => {
    const live = window.serverController();
    live.requestStart({ ...live.snapshot.plan.targets[0], trusted: false });
  });
  await expect(page.getByRole("dialog")).toBeVisible();
  await keepController();
  expect(await page.evaluate(() => window.keptControllers[3].confirmTarget.id)).toBe("root:dev");
  await page.evaluate(() => window.serverController().dismissConfirm());
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await openProject(page, blog);
  await button(areas(page), "Code").click();
  await expectOnlyBlog(page);
  const saved = await savedPreferences(page);
  await page.evaluate(() => { window.devServerRequests = []; });
  await countCommands(page);
  for (const index of [0, 1, 2, 3]) {
    for (const action of ["start", "confirm", "approve", "stop", "restart", "conflict", "clear", "reconnect", "select", "refresh", "output"]) {
      await page.evaluate(([kept, name]) => {
        const old = window.keptControllers[kept];
        const target = old.snapshot.plan.targets[0];
        ({
          start: () => old.requestStart(target),
          confirm: () => old.requestStart({ ...target, trusted: false }),
          approve: () => old.confirmAndStart(),
          stop: () => old.stop(),
          restart: () => old.restart(),
          conflict: () => old.resolveConflict("alternate", "restart"),
          clear: () => old.clearLogs(),
          reconnect: () => old.setReconnect(true),
          select: () => old.selectTarget("apps/web:dev"),
          refresh: () => old.refresh(),
          output: () => old.setLogsOpen(true),
        })[name]();
      }, [index, action]);
      await twoFrames(page);
      expect(await page.evaluate(() => window.devServerRequests), action).toEqual([]);
      expect(await commandCount(page, "dev_server_state"), action).toBe(0);
      expect(await savedPreferences(page), action).toEqual(saved);
      await expectOnlyBlog(page);
    }
  }

  // The other way around: neither may close what the new project has open.
  await button(tools(page), "Iniciar Next.js").click();
  await expect(button(tools(page), "Next.js · :3000")).toBeVisible();
  await button(tools(page), "Saída do servidor local").click();
  await page.evaluate(() => {
    const live = window.serverController();
    live.requestStart({ ...live.snapshot.plan.targets[0], trusted: false });
  });
  const question = page.getByRole("dialog", { name: /Iniciar servidor de desenvolvimento/ });
  await expect(question).toBeVisible();
  await page.evaluate(() => {
    for (const old of window.keptControllers) {
      old.setLogsOpen(false);
      old.dismissConfirm();
    }
  });
  await twoFrames(page);
  await expect(question).toBeVisible();
  await expect(serverOutput(page)).toHaveCount(1);
});
