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
