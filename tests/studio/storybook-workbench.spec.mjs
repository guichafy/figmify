import { test, expect, origin, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (container, name) => container.getByRole("button", { name, exact: true });
const areas = (page) => page.getByRole("navigation", { name: "Áreas do projeto" });

const sampleCatalog = () => ({
  mode: "workbench",
  connectedUrl: null,
  externalStories: [],
  localComponents: [
    {
      id: "repo-app-0",
      name: "App",
      filePath: "src/App.tsx",
      importPath: "@/App",
      exportType: "default",
      description: null,
      props: [],
      storyFile: null,
      storybookId: null,
      sourcePreview: "export default function App() { return <main />; }",
    },
    {
      id: "repo-button-1",
      name: "Button",
      filePath: "src/components/ui/Button.tsx",
      importPath: "@/components/ui/Button",
      exportType: "named",
      description: null,
      props: [
        { name: "children", propType: "string", required: true, options: [], defaultValue: "Continuar" },
      ],
      storyFile: null,
      storybookId: null,
      sourcePreview: "export function Button() { return <button />; }",
    },
    {
      id: "repo-christmas-2",
      name: "ChristmasScene",
      filePath: "src/components/landing/ChristmasScene.tsx",
      importPath: "@/components/landing/ChristmasScene",
      exportType: "named",
      description: null,
      props: [],
      storyFile: null,
      storybookId: null,
      sourcePreview: "const ornaments = [{ x: 1048, y: 207 }];",
    },
    {
      id: "repo-textlayer-3",
      name: "TextLayer",
      filePath: "src/components/landing/TextLayer.tsx",
      importPath: "@/components/landing/TextLayer",
      exportType: "named",
      description: null,
      props: [],
      storyFile: null,
      storybookId: null,
      sourcePreview: "export function TextLayer({ text }) { return <span>{text}</span>; }",
    },
    {
      id: "sample-metric-card",
      name: "MetricCard",
      filePath: "src/components/ui/MetricCard.tsx",
      importPath: "@/components/ui/MetricCard",
      exportType: "named",
      description: null,
      props: [],
      storyFile: null,
      storybookId: null,
      sourcePreview: "export function MetricCard() { return <article />; }",
    },
    {
      id: "profile-mui-chip",
      name: "Chip",
      filePath: "",
      importPath: "@mui/material",
      exportType: "named",
      description: null,
      props: [],
      storyFile: null,
      storybookId: null,
      sourcePreview: "",
    },
  ],
});

const samplePreviewPlan = () => ({
  repoPath: "/projects/Loja",
  projectRootRelative: "",
  frameworkLabel: "Vite",
  viteConfigFile: "vite.config.ts",
  entryHtmlFile: "index.html",
  displayCommand: "node + Vite local (app real + inspetor React)",
  dependenciesInstalled: true,
  revision: "rev-wb-2",
  trusted: false,
  warnings: [],
});

const MOCK_INSPECTOR_APP_HTML = `<!doctype html>
<html>
  <body style="margin:0;background:#0b1120;color:#fff;font-family:sans-serif">
    <main id="app-root">
      <div id="hero">App real montado</div>
      <div id="christmas">Cena de Natal</div>
      <button id="cta">Comprar</button>
    </main>
    <script>
      const token = new URLSearchParams(location.search).get("__figmify_token") || "";
      const rects = {
        "repo-app-0": [{ left: 0, top: 0, width: 1440, height: 900 }],
        "repo-christmas-2": [{ left: 830, top: 150, width: 510, height: 216 }],
        "repo-textlayer-3": [
          { left: 500, top: 24, width: 80, height: 24 },
          { left: 590, top: 24, width: 60, height: 24 },
        ],
        "repo-button-1": [{ left: 120, top: 410, width: 168, height: 44 }],
      };
      const propsById = {
        "repo-textlayer-3": [
          [{ name: "text", value: '"Ofertas"' }, { name: "x", value: "500" }],
          [{ name: "text", value: '"Kits"' }, { name: "x", value: "590" }],
        ],
      };
      const counts = {
        "repo-app-0": 1,
        "repo-christmas-2": 1,
        "repo-textlayer-3": 2,
        "repo-button-1": 1,
      };
      let pickActive = false;
      window.addEventListener("message", (event) => {
        const d = event.data;
        if (!d || d.token !== token) return;
        if (d.type === "figmify:inspector-update") {
          pickActive = !!d.pickMode;
          const list = rects[d.componentId] || [];
          const idx = Math.max(0, Math.min(d.instanceIndex || 0, Math.max(0, list.length - 1)));
          const rProps = (propsById[d.componentId] || [])[idx] || [];
          window.parent.postMessage({
            type: "figmify:inspector-state",
            componentId: d.componentId,
            instanceIndex: idx,
            instanceCount: list.length,
            rect: list[idx] || null,
            viewportWidth: 1440,
            viewportHeight: 900,
            runtimeProps: rProps,
            mountedCounts: counts,
            currentPath: "/",
          }, "*");
        }
      });
      document.getElementById("cta").addEventListener("click", (e) => {
        if (!pickActive) return;
        e.preventDefault();
        pickActive = false;
        window.parent.postMessage({
          type: "figmify:inspector-pick",
          componentId: "repo-button-1",
          instanceIndex: 0,
        }, "*");
      });
      window.parent.postMessage({ type: "figmify:inspector-ready" }, "*");
    </script>
  </body>
</html>`;

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.route("http://127.0.0.1:54321/**", (route) =>
    route.fulfill({
      contentType: "text/html; charset=utf-8",
      body: MOCK_INSPECTOR_APP_HTML,
    }),
  );
  await page.route("http://localhost:6006/iframe.html**", (route) =>
    route.fulfill({
      contentType: "text/html; charset=utf-8",
      body: "<!doctype html><html><body><p>Story real do Button</p></body></html>",
    }),
  );
  await page.goto(origin);
});

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

test("keeps Design System button preview unchanged after starting live preview, opens Props in a modal, and uses real-app React inspector for project components", async ({ page }) => {
  await page.evaluate(({ catalog, plan }) => {
    window.projectDocuments = { storybook: catalog };
    window.workbenchPreviewPlan = plan;
  }, { catalog: sampleCatalog(), plan: samplePreviewPlan() });

  await button(page, "Abrir projeto").click();
  await button(areas(page), "Storybook").click();

  // Simplified screen removes bottom Props and JSX/source cards.
  await expect(page.getByText("JSX e código-fonte")).toHaveCount(0);

  const dsList = page.getByRole("list", { name: /Design System/ });
  const projectList = page.getByRole("list", { name: /Componentes do projeto/ });

  await expect(dsList).toContainText("Button");
  await expect(dsList).toContainText("MetricCard");
  await expect(dsList).not.toContainText("ChristmasScene");
  await expect(projectList).toContainText("App");
  await expect(projectList).toContainText("ChristmasScene");
  await expect(projectList).toContainText("TextLayer");

  // Repo Button shows its Design System preview initially.
  await expect(page.getByText("Prévia simulada")).toBeVisible();

  // Start real preview on ChristmasScene (project component).
  await projectList.getByRole("button", { name: /ChristmasScene/ }).click();
  await expect(page.getByText("Sem prévia estática")).toBeVisible();

  await page.getByRole("button", { name: "Iniciar prévia real" }).first().click();
  const dialog = page.getByRole("dialog", { name: /Iniciar prévia real com inspetor React/ });
  await expect(dialog).toContainText("/projects/Loja");
  await button(dialog, "Cancelar").click();
  await expect(dialog).toBeHidden();
  expect(await page.evaluate(() => window.workbenchPreviewRequests)).toEqual([]);

  await page.getByRole("button", { name: "Iniciar prévia real" }).first().click();
  await button(dialog, "Confiar e iniciar").click();
  await expect(dialog).toBeHidden();

  await expect(page.getByText("Prévia real (App + Inspetor React)")).toBeVisible();
  await expect(page.getByText("510 × 216 px")).toBeVisible();
  await expect(
    page.frameLocator('iframe[title="Prévia real do app: ChristmasScene"]').getByText("App real montado"),
  ).toBeVisible();

  // Selecting Button under Design System MUST preserve its Design System preview (not switch to full app)!
  await dsList.getByRole("button", { name: /Button/ }).click();
  await expect(page.getByText("Prévia simulada")).toBeVisible();
  // Opt-in toggle lets user inspect Button in the running app only if requested.
  const dsToggle = page.getByRole("group", { name: "Prévia do Design System" });
  await expect(button(dsToggle, "Design System")).toHaveAttribute("aria-pressed", "true");
  await button(dsToggle, "No app").click();
  await expect(page.getByText("Prévia real (App + Inspetor React)")).toBeVisible();
  await button(dsToggle, "Design System").click();
  await expect(page.getByText("Prévia simulada")).toBeVisible();

  // Multi-instance TextLayer shows live DOM props inside the Props modal!
  await projectList.getByRole("button", { name: /TextLayer/ }).click();
  const instanceGroup = page.getByRole("group", { name: "Instância no DOM" });
  await expect(instanceGroup).toContainText("1 / 2");
  await button(page, "Props do componente").click();
  const propsDialog = page.getByRole("dialog", { name: /Props · <TextLayer \/>/ });
  await expect(propsDialog).toBeVisible();
  await expect(propsDialog).toContainText("Props em execução no DOM");
  await expect(propsDialog).toContainText('"Ofertas"');
  await button(propsDialog, "Fechar").click();
  await expect(propsDialog).toBeHidden();

  // Switch to instance #2 and verify updated runtime props in modal.
  await instanceGroup.getByRole("button", { name: "Próxima instância" }).click();
  await expect(instanceGroup).toContainText("2 / 2");
  await button(page, "Props do componente").click();
  await expect(propsDialog).toContainText('"Kits"');
  await button(propsDialog, "Fechar").click();

  // Element picker mode selects Button in live view when clicked inside iframe.
  await page.getByRole("button", { name: "Inspecionar", exact: true }).click();
  await page
    .frameLocator('iframe[title="Prévia real do app: TextLayer"]')
    .locator("#cta")
    .click();
  await expect(page.getByRole("heading", { name: "<Button />" })).toBeVisible();
  await expect(page.getByText("Prévia real (App + Inspetor React)")).toBeVisible();

  // Stopping and restarting remembers trust without re-prompting.
  await button(page, "Parar prévia").click();
  await projectList.getByRole("button", { name: /ChristmasScene/ }).click();
  await page.getByRole("button", { name: "Iniciar prévia real" }).first().click();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(page.getByText("Prévia real · :54321")).toBeVisible();
});

test("opens repository component code and node_modules dependency code directly in Code → Arquivos", async ({ page }) => {
  await page.evaluate((catalog) => {
    window.projectDocuments = { storybook: catalog };
  }, sampleCatalog());

  await button(page, "Abrir projeto").click();
  await button(areas(page), "Storybook").click();

  // 1. Repository component jumps to Code → Arquivos and displays the file.
  const projectList = page.getByRole("list", { name: /Componentes do projeto/ });
  await projectList.getByRole("button", { name: /ChristmasScene/ }).click();
  await button(page, "Abrir código em Code").click();

  await expect(page.getByRole("region", { name: "Arquivos do repositório" })).toBeVisible();
  await expect(page.getByRole("region", { name: "Conteúdo do arquivo" })).toContainText(
    "export function ChristmasScene()",
  );

  // 2. Dependency component (@mui/material Chip) jumps to Code → Arquivos and shows node_modules code!
  await button(areas(page), "Storybook").click();
  const dsList = page.getByRole("list", { name: /Design System/ });
  await dsList.getByRole("button", { name: /Chip/ }).click();
  await button(page, "Abrir código em Code").click();

  await expect(page.getByText("Dependência · node_modules")).toBeVisible();
  await expect(page.getByRole("region", { name: "Conteúdo do arquivo" })).toContainText(
    "export declare function Chip()",
  );
});

test("renders connected Storybook story inside the Componentes tab and toggles with Workbench", async ({ page }) => {
  await page.evaluate((catalog) => {
    window.projectDocuments = { storybook: catalog };
    window.externalStories = [
      {
        id: "components-button--primary",
        title: "Components/Button",
        name: "Primary",
        entryType: "story",
        importPath: "./src/components/ui/Button.stories.tsx",
        tags: [],
        iframeUrl: "http://localhost:6006/iframe.html?id=components-button--primary&viewMode=story",
      },
    ];
  }, sampleCatalog());

  await button(page, "Abrir projeto").click();
  await button(areas(page), "Storybook").click();

  await button(page, "Conectar").click();
  await button(page, "Componentes (6)").click();

  await expect(page.getByText("Prévia real (Storybook)")).toBeVisible();
  await expect(
    page.frameLocator('iframe[title="Storybook preview: Components/Button - Primary"]').getByText("Story real do Button"),
  ).toBeVisible();

  const sourceGroup = page.getByRole("group", { name: "Origem da prévia" });
  await button(sourceGroup, "Workbench").click();
  await expect(page.getByText("Prévia simulada")).toBeVisible();
});
