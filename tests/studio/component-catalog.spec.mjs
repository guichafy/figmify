import { readFile, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import { withReactPreview } from "./live-react.mjs";
import { test, expect, holdAnswer, origin, readPixels, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (container, name) => container.getByRole("button", { name, exact: true });
const areas = (page) => page.getByRole("navigation", { name: "Áreas do projeto" });
const tools = (page) => page.getByRole("navigation", { name: "Ferramentas de Code" });
const explorer = (page) => page.getByRole("region", { name: "Componentes React" });
const views = (page) => page.getByRole("group", { name: "Visão do Code Connect" });
const sections = (page) => page.getByRole("group", { name: "Seções de Componentes" });

// The React components live in Code Connect, beside the Figma links.
async function explore(page) {
  await button(tools(page), "Code Connect").click();
  await button(views(page), "Componentes React").click();
}

const sampleCatalog = () => ({
  localComponents: [
    {
      id: "repo-app-0",
      name: "App",
      filePath: "src/App.tsx",
      importPath: "@/App",
      exportType: "default",
      description: null,
      props: [],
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
  approvalLasts: true,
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
  await page.goto(origin);
});

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

test("keeps Design System button preview unchanged after starting live preview, opens Props in a modal, and uses real-app React inspector for project components", async ({ page }) => {
  await page.evaluate(({ catalog, plan }) => {
    window.projectDocuments = { componentCatalog: catalog };
    window.workbenchPreviewPlan = plan;
  }, { catalog: sampleCatalog(), plan: samplePreviewPlan() });

  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await explore(page);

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
  await expect(page.getByText("Prévia simulada", { exact: true })).toBeVisible();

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
  await expect(page.getByText("Prévia simulada", { exact: true })).toBeVisible();
  // Opt-in toggle lets user inspect Button in the running app only if requested.
  const dsToggle = page.getByRole("group", { name: "Prévia do Design System" });
  await expect(button(dsToggle, "Design System")).toHaveAttribute("aria-pressed", "true");
  await button(dsToggle, "No app").click();
  await expect(page.getByText("Prévia real (App + Inspetor React)")).toBeVisible();
  await button(dsToggle, "Design System").click();
  await expect(page.getByText("Prévia simulada", { exact: true })).toBeVisible();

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
    window.projectDocuments = { componentCatalog: catalog };
  }, sampleCatalog());

  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await explore(page);

  // 1. Repository component jumps to Code → Arquivos and displays the file.
  const projectList = page.getByRole("list", { name: /Componentes do projeto/ });
  await projectList.getByRole("button", { name: /ChristmasScene/ }).click();
  await button(page, "Abrir código em Code").click();

  await expect(page.getByRole("region", { name: "Arquivos do repositório" })).toBeVisible();
  await expect(page.getByRole("region", { name: "Conteúdo do arquivo" })).toContainText(
    "export function ChristmasScene()",
  );

  // 2. Dependency component (@mui/material Chip) jumps to Code → Arquivos and shows node_modules code!
  await button(areas(page), "Code").click();
  await explore(page);
  const dsList = page.getByRole("list", { name: /Design System/ });
  await dsList.getByRole("button", { name: /Chip/ }).click();
  await button(page, "Abrir código em Code").click();

  await expect(page.getByText("Dependência · node_modules")).toBeVisible();
  await expect(page.getByRole("region", { name: "Conteúdo do arquivo" })).toContainText(
    "export declare function Chip()",
  );
});

test("previews a card that takes only children without inventing a value", async ({ page }) => {
  await page.evaluate((catalog) => {
    window.projectDocuments = { componentCatalog: catalog };
  }, {
    localComponents: [
      {
        id: "profile-mui-card",
        name: "Card",
        filePath: "",
        importPath: "@mui/material/Card",
        exportType: "default",
        description: null,
        props: [
          { name: "children", propType: "ReactNode", required: true, options: [], defaultValue: "Pedidos no mês" },
        ],
        sourcePreview: "",
      },
    ],
  });
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await explore(page);
  await page.getByRole("list", { name: /Design System/ }).getByRole("button", { name: /Card/ }).click();
  await expect(page.getByRole("article")).toHaveText("Pedidos no mês");
});

test("saves a composition with edited props and restores its imports from the catalog", async ({ page }) => {
  await page.evaluate((catalog) => {
    window.projectDocuments = { componentCatalog: catalog };
  }, sampleCatalog());
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await explore(page);
  await button(page, "Adicionar ao template").click();
  // Adding stays with the components, and Componentes opens on the template next.
  await expect(page.getByRole("heading", { name: "<Button />" })).toBeVisible();
  await expect(page.getByText(/Button adicionado ao template/)).toBeVisible();
  await button(tools(page), "Componentes").click();
  await expect(button(sections(page), "Templates")).toHaveAttribute("aria-pressed", "true");
  await page.getByLabel("Nome do template").fill("Ofertas");
  await page.getByLabel("children", { exact: true }).fill("Ver ofertas");

  // The template being edited survives a visit to the components.
  await button(page, "Ver componentes").click();
  await expect(explorer(page)).toBeVisible();
  await button(tools(page), "Componentes").click();
  await expect(page.getByLabel("Nome do template")).toHaveValue("Ofertas");

  await page.getByLabel("Componente do template").selectOption("sample-metric-card");
  await button(page, "Adicionar").click();
  await button(page, "Subir MetricCard").click();
  await button(page, "Salvar template").click();
  await expect(page.getByText("Template salvo.")).toBeVisible();
  await button(tools(page), "Arquivos").click();
  await button(tools(page), "Componentes").click();
  await button(page, "Novo template").click();
  await page.getByRole("button", { name: /^Ofertas/ }).click();
  const composition = page.getByRole("region", { name: "Composição do template" });
  await expect(composition.locator("pre")).toContainText('import { Button } from "@/components/ui/Button";');
  await expect(composition.locator("pre")).toContainText(/<MetricCard \/>\s+<Button>Ver ofertas<\/Button>/);
});

test("Componentes keeps Registries, Templates and Skills e MCPs, in that order", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await button(tools(page), "Componentes").click();
  await expect(sections(page).getByRole("button")).toHaveText(["Registries", "Templates", "Skills e MCPs"]);
  await expect(button(sections(page), "Registries")).toHaveAttribute("aria-pressed", "true");
});

async function setupColorProject(page) {
  await page.evaluate((catalog) => {
    const layer = {
      docId: "a", id: "1:1", nodeType: "SYMBOL", name: "Button/Primary", width: 136, height: 42, x: 0, y: 0, rotation: 0,
      opacity: 1, visible: true, strokes: [], effects: [], children: [], boundVariables: {}, variantProperties: {},
      fills: [{ paintType: "SOLID", visible: true, opacity: 1, color: { r: 0.8, g: 0, b: 0, a: 1 }, boundVariable: "Brand/Primary" }],
    };
    window.projectDocuments = {
      componentCatalog: catalog,
      codeConnect: { version: "1.0", framework: "react", styling: "tailwind", entries: [{
        id: "button", figmaNamePattern: "Button/Primary", componentName: "Button", importPath: "@/components/ui/Button",
        exportType: "named", slots: [], propMappings: [], notes: "", source: "manual",
      }] },
      documents: [{
        id: "a", name: "Telas.fig", role: "screen", images: {}, components: [], variableCollections: [], variables: [], nodeCount: 2,
        pages: [{ ...layer, id: "1:0", nodeType: "CANVAS", name: "Telas", children: [layer] }],
      }],
    };
    window.mockTokensBundle = {
      tokens: [{ id: "p", name: "Brand/Primary", cssVar: "--brand-primary", collection: "Brand", tokenType: "color",
        sourceKind: "figma_variable", sourceDoc: "Telas.fig", value: "#CC0000", modeValues: { Light: "#CC0000" } }],
      observedTokens: [], dtcgJson: "{}", cssVariables: "", tailwindTheme: "",
    };
    window.mockRepoTokensScan = { repoTokens: [
      { name: "--primary", value: "#6366F1", tokenType: "color", filePath: "src/index.css", mode: "Light" },
      { name: "--action", value: "#c00", tokenType: "color", filePath: "src/index.css", mode: "Light" },
    ] };
  }, sampleCatalog());
}

test("keeps token checks separate when Vite is unavailable and preserves drafts across Tokens", async ({ page }) => {
  await setupColorProject(page);
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await button(tools(page), "Code Connect").click();
  const picker = page.getByLabel("Token de cor no código");
  await picker.selectOption("0");
  await expect(page.getByText("Token diferente do Figma")).toBeVisible();
  await expect(page.getByText(/Prévia indisponível/)).toBeVisible();
  await expect(page.getByRole("region", { name: "Cores medidas no React" })).toHaveCount(0);
  await expect(button(page, "Continue")).toHaveCount(0);
  await picker.selectOption("1");
  await expect(page.getByText("Token igual ao Figma")).toBeVisible();
  await button(page, "Vincular cor").click();
  await expect.poll(() => page.evaluate(() => window.tokenConfigRequests.at(-1)?.input.tokenConfig.mappings[0].codeToken)).toBe("--action");
  await page.getByLabel("Notas de uso para o agente").fill("Manter este rascunho");
  await button(page, "Ver em Tokens").click();
  await expect(page.getByRole("navigation", { name: "Ferramentas de Canvas & IR" }).getByRole("button", { name: "Tokens", exact: true })).toHaveAttribute("aria-current", "page");
  await expect(page.getByLabel("Filtrar tokens")).toHaveValue("Brand/Primary");
  await button(areas(page), "Code").click();
  await button(tools(page), "Code Connect").click();
  await expect(page.getByLabel("Notas de uso para o agente")).toHaveValue("Manter este rascunho");
  await expect(page.getByText("Token igual ao Figma")).toBeVisible();
  await button(page, "Pedir ajuste ao agente").click();
  await expect(page.getByRole("textbox", { name: "Pedido ao agente" })).toHaveValue(/#CC0000.*--action/s);
});

test("creates a local reference for a raw fill only after confirming its matching token", async ({ page }) => {
  await setupColorProject(page);
  await page.evaluate(() => {
    window.projectDocuments.documents[0].pages[0].children[0].fills[0].boundVariable = null;
    window.mockTokensBundle.tokens = [];
    window.mockRepoTokensScan.repoTokens[1].value = "#cc0000";
  });
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await button(tools(page), "Code Connect").click();
  await button(page, "Usar --action · mesma cor").click();
  expect(await page.evaluate(() => window.tokenConfigRequests)).toEqual([]);
  await button(page, "Criar referência e vincular").click();
  await expect.poll(() => page.evaluate(() => window.tokenConfigRequests[0]?.input)).toMatchObject({
    referenceTokens: [{ value: "#CC0000", sourceKind: "profile", name: "Observed/cc0000" }],
    tokenConfig: { mappings: [{ codeToken: "--action", figmaTokenName: "Observed/cc0000" }] },
  });
});

test("promises to remember the approval only when the configuration can be checked", async ({ page }) => {
  for (const approvalLasts of [true, false]) {
    await page.reload();
    await page.evaluate(({ catalog, plan }) => {
      window.projectDocuments = { componentCatalog: catalog };
      window.workbenchPreviewPlan = plan;
    }, { catalog: sampleCatalog(), plan: { ...samplePreviewPlan(), approvalLasts } });
    await button(page, "Abrir projeto").click();
    await button(areas(page), "Code").click();
    await explore(page);
    await page.getByRole("list", { name: /Componentes do projeto/ }).getByRole("button", { name: /ChristmasScene/ }).click();
    await page.getByRole("button", { name: "Iniciar prévia real" }).first().click();
    const dialog = page.getByRole("dialog");
    await expect(dialog).toContainText("o servidor da prévia é encerrado automaticamente");
    await expect(dialog.getByText("O Figmify lembra esta aprovação")).toHaveCount(approvalLasts ? 1 : 0);
  }
});

test("a refused start shows the current plan, which can then be confirmed", async ({ page }) => {
  await page.evaluate(({ catalog, plan }) => {
    window.projectDocuments = { componentCatalog: catalog };
    window.workbenchPreviewPlan = plan;
  }, { catalog: sampleCatalog(), plan: samplePreviewPlan() });
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await explore(page);
  await page.getByRole("list", { name: /Componentes do projeto/ }).getByRole("button", { name: /ChristmasScene/ }).click();
  const start = page.getByRole("button", { name: "Iniciar prévia real" }).first();
  const dialog = page.getByRole("dialog");
  const change = (patch) => page.evaluate((value) => {
    window.workbenchPreviewPlan = { ...window.workbenchPreviewPlan, ...value };
  }, patch);

  await start.click();
  await change({ revision: "rev-wb-3", viteConfigFile: "vite.config.js" });
  await button(dialog, "Confiar e iniciar").click();
  await expect(dialog.getByRole("alert")).toContainText("A configuração do projeto mudou.");
  await expect(dialog).toContainText("vite.config.js");
  await button(dialog, "Cancelar").click();

  // An approval that the change ended asks again instead of failing with the previous plan.
  await change({ trusted: true });
  await button(tools(page), "Arquivos").click();
  await explore(page);
  await page.getByRole("list", { name: /Componentes do projeto/ }).getByRole("button", { name: /ChristmasScene/ }).click();
  await change({ revision: "rev-wb-4", trusted: false });
  await start.click();
  await expect(dialog.getByRole("alert")).toContainText("A configuração do projeto mudou.");
  await button(dialog, "Confiar e iniciar").click();
  await expect(page.getByText("Prévia real (App + Inspetor React)")).toBeVisible();
  expect((await page.evaluate(() => window.workbenchPreviewRequests)).map(({ revision, trust }) => [revision, trust]))
    .toEqual([["rev-wb-2", true], ["rev-wb-3", false], ["rev-wb-4", true]]);
});

test("counts only the instances of each component, whatever file created them", async ({ page }) => {
  const catalog = sampleCatalog();
  const listed = catalog.localComponents.find((item) => item.name === "Button");
  catalog.localComponents.push({ ...listed, id: "repo-other", filePath: "Other.tsx", importPath: "@/Other" });
  await page.evaluate(({ catalog, plan }) => {
    window.projectDocuments = { componentCatalog: catalog };
    window.workbenchPreviewPlan = plan;
  }, { catalog, plan: samplePreviewPlan() });
  await withReactPreview(page, catalog, async () => {
    await button(page, "Abrir projeto").click();
    await button(areas(page), "Code").click();
    await explore(page);
    await page.getByRole("list", { name: /Componentes do projeto/ }).getByRole("button", { name: /ChristmasScene/ }).click();
    await page.getByRole("button", { name: "Iniciar prévia real" }).first().click();
    await button(page.getByRole("dialog"), "Confiar e iniciar").click();
    const item = (path) => page.getByRole("listitem").filter({ hasText: path });
    await expect(item("@/components/ui/Button")).toContainText("×2", { timeout: 12000 });
    await expect(item("@/Other")).toContainText("×1");
  });
});

test("measures the exact Vite export, tracks theme changes and invalidates stale colors", async ({ page }) => {
  await setupColorProject(page);
  await page.evaluate((plan) => {
    window.workbenchPreviewPlan = plan;
    const doc = window.projectDocuments;
    doc.codeConnect.entries[0].propMappings = [{
      figmaProp: "variant", codeProp: "variant", fixedValue: "primary", propType: "enum", defaultValue: null,
    }];
    const layer = doc.documents[0].pages[0].children[0];
    layer.strokeWeight = 1;
    layer.strokes = [{ ...layer.fills[0], color: { r: 0, g: 0, b: 0, a: 1 } }];
    layer.children.push({ ...layer, children: [], nodeType: "TEXT", id: "1:2", name: "Label",
      fills: [{ ...layer.fills[0], color: { r: 1, g: 1, b: 1, a: 1 } }] });
  }, samplePreviewPlan());
  await withReactPreview(page, sampleCatalog(), async () => {
    await button(page, "Abrir projeto").click();
    await button(areas(page), "Code").click();
    await button(tools(page), "Code Connect").click();
    await button(page, "Iniciar prévia real").click();
    await button(page.getByRole("dialog"), "Cancelar").click();
    expect(await page.evaluate(() => window.workbenchPreviewRequests)).toEqual([]);
    await button(page, "Iniciar prévia real").click();
    await button(page.getByRole("dialog"), "Confiar e iniciar").click();
    const readings = page.getByRole("region", { name: "Cores medidas no React" });
    await expect(readings).toContainText("#6366F1", { timeout: 12000 });
    await expect(readings).toContainText("#CC0000");
    await expect(readings.getByText("Diferente")).toHaveCount(1);
    await expect(readings.getByText("Igual")).toHaveCount(2);
    const instances = page.getByLabel("Instância React");
    await expect(instances.locator("option:checked")).toHaveText("Auto · 2/2");
    await page.getByLabel("Token de cor no código").selectOption("1");
    await expect(page.getByText("Token igual ao Figma")).toBeVisible();
    await expect(readings.getByText("Diferente")).toBeVisible();
    await instances.selectOption("0");
    await expect(page.getByText(/As props visuais/)).toBeVisible();
    await expect(readings).toHaveCount(0);
    await instances.selectOption("1");
    await expect(readings).toBeVisible();
    const app = page.frameLocator('iframe[title="Prévia real do app: Button"]');
    await app.locator("html").evaluate(() => history.pushState(null, "", "/checkout"));
    await button(page, "Pedir ajuste ao agente").click();
    await expect(page.getByRole("textbox", { name: "Pedido ao agente" })).toHaveValue(/Fundo no Figma #CC0000 e no React #6366F1/);
    await button(areas(page), "Code").click();
    await button(tools(page), "Code Connect").click();
    await expect(readings).toContainText("#6366F1");
    await expect(instances).toHaveValue("1");
    expect(await app.locator("html").evaluate(() => location.pathname)).toBe("/checkout");
    // A CSSOM update bypasses MutationObserver, as can a change to a media query.
    await app.locator("html").evaluate(() => {
      const sheet = new CSSStyleSheet();
      document.adoptedStyleSheets = [sheet];
      sheet.insertRule("html { --action: #CC0000 !important }");
    });
    await expect(readings.getByText("Igual")).toHaveCount(3);
    await button(page, "Sobreposição").click();
    await expect(page.getByRole("slider", { name: /Opacidade React/ })).toBeVisible();
    await expect(readings.getByText("Igual")).toHaveCount(3);
    await button(page, "Lado a Lado").click();
    await app.locator("#primary").evaluate((el) => el.style.background = "linear-gradient(red, blue)");
    await expect(readings.getByText("Sem comparação")).toBeVisible();
    await app.locator("#primary").evaluate((el) => {
      el.style.removeProperty("background");
      el.style.opacity = "0.5";
    });
    await expect(readings).toHaveCount(0);
    await expect(page.getByText(/único elemento opaco/)).toBeVisible();
    await app.locator("html").evaluate(() => window.renderButtons(false));
    await expect(page.getByText(/não está montado/)).toBeVisible();
    await expect(readings).toHaveCount(0);
    await app.locator("html").evaluate(() => window.renderButtons(true));
    await expect(readings.getByText("Igual")).toHaveCount(3);
    await button(page, "Parar prévia").click();
    await expect(readings).toHaveCount(0);
    await expect(button(page, "Iniciar prévia real")).toBeVisible();
  });
});

// A component set whose React export the app never renders.
async function setupSelectProject(page) {
  await setupColorProject(page);
  const catalog = sampleCatalog();
  catalog.localComponents.push({ id: "repo-Select", name: "Select", filePath: "Select.tsx", importPath: "@/Select",
    exportType: "named", props: [], description: null, sourcePreview: "" });
  await page.evaluate(({ catalog, plan }) => {
    window.workbenchPreviewPlan = plan;
    const project = window.projectDocuments;
    project.componentCatalog = catalog;
    const layers = project.documents[0].pages[0].children;
    const variant = (state) => ({ ...layers[0], id: "select-" + state, name: "state=" + state, width: 240, height: 36,
      variantProperties: { state }, children: [] });
    layers[0] = { ...layers[0], id: "select", name: "Select", nodeType: "FRAME", isComponentSet: true,
      componentKey: "shadcn:select", width: 560, height: 36, fills: [],
      componentPropDefs: [{ id: "p", name: "placeholder", propType: "TEXT", defaultValue: "Escolha um estado", preferredValues: [] }],
      children: [variant("default"), variant("disabled")] };
    project.codeConnect.entries = [{ ...project.codeConnect.entries[0], id: "select", figmaNamePattern: "Select",
      componentName: "Select", importPath: "@/Select",
      propMappings: [{ figmaProp: "disabled", codeProp: "disabled", propType: "boolean", defaultValue: "false" }] }];
  }, { catalog, plan: samplePreviewPlan() });
  return catalog;
}

async function startPreview(page) {
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await button(tools(page), "Code Connect").click();
  await button(page, "Iniciar prévia real").click();
  await button(page.getByRole("dialog"), "Confiar e iniciar").click();
}

const isolatedDocument = (page, name) => page.frameLocator(`iframe[title="Prévia real do app: ${name}"]`)
  // A preview that mounts again keeps the old drawing until the new one, appended last, is ready.
  .locator("#__figmify-inspector-host iframe").last().contentFrame();

test("previews the Figma variant of a component the app never renders", async ({ page }) => {
  const catalog = await setupSelectProject(page);
  await withReactPreview(page, catalog, async () => {
    await button(page, "Abrir projeto").click();
    await button(areas(page), "Code").click();
    await button(tools(page), "Code Connect").click();
    await button(page, "Iniciar prévia real").click();
    await button(page.getByRole("dialog"), "Confiar e iniciar").click();

    const trigger = page.frameLocator('iframe[title="Prévia real do app: Select"]')
      .locator("#__figmify-inspector-host iframe").last().contentFrame().getByRole("button");
    await expect(trigger).toHaveText("Escolha um estado", { timeout: 12000 });
    await expect(trigger).toBeEnabled();
    await expect(page.getByText("Isolado via Vite")).toBeVisible();
    await expect(page.getByText(/não está montado/)).toHaveCount(0);
    await expect(page.getByRole("region", { name: "Cores medidas no React" })).toContainText("#123456");

    const variants = page.getByLabel("Variante do Figma");
    await expect(variants.locator("option")).toHaveText(["state: default", "state: disabled"]);
    await variants.selectOption({ label: "state: disabled" });
    await expect(trigger).toBeDisabled();
    // A preview that mounts again never takes the focus away from Figmify.
    await variants.focus();
    await variants.selectOption({ label: "state: default" });
    await expect(trigger).toBeEnabled();
    await expect(variants).toBeFocused();
    await variants.selectOption({ label: "state: disabled" });

    // The report compares a variant too: the frame of the set has no colors of its own.
    await button(page, "Analisar todos (1)").click();
    const row = page.getByRole("dialog").getByRole("region", { name: "Select", exact: true });
    await expect(row).toContainText("Isolado via Vite", { timeout: 12000 });
    await expect(row).toContainText("#123456");
    await expect(row).toContainText("#CC0000");
  });
});

test("gives an isolated inline element the size that a flex parent would", async ({ page }) => {
  await setupColorProject(page);
  const catalog = sampleCatalog();
  catalog.localComponents.push({ id: "repo-Checkbox", name: "Checkbox", filePath: "Checkbox.tsx",
    importPath: "@/Checkbox", exportType: "named", props: [], description: null, sourcePreview: "" });
  await page.evaluate(({ catalog, plan }) => {
    window.workbenchPreviewPlan = plan;
    window.projectDocuments.componentCatalog = catalog;
    Object.assign(window.projectDocuments.codeConnect.entries[0], { componentName: "Checkbox", importPath: "@/Checkbox" });
  }, { catalog, plan: samplePreviewPlan() });
  await withReactPreview(page, catalog, async () => {
    await button(page, "Abrir projeto").click();
    await button(areas(page), "Code").click();
    await button(tools(page), "Code Connect").click();
    await button(page, "Iniciar prévia real").click();
    await button(page.getByRole("dialog"), "Confiar e iniciar").click();
    const box = page.frameLocator('iframe[title="Prévia real do app: Checkbox"]')
      .locator("#__figmify-inspector-host iframe").contentFrame().getByRole("checkbox");
    await expect(box).toBeAttached({ timeout: 12000 });
    await expect.poll(() => box.evaluate((el) => [el.getBoundingClientRect().width, el.getBoundingClientRect().height]))
      .toEqual([16, 16]);
  });
});

test("finds an instance that leaves the default variant unwritten", async ({ page }) => {
  await setupColorProject(page);
  await page.evaluate((plan) => {
    window.workbenchPreviewPlan = plan;
    window.projectDocuments.codeConnect.entries[0].propMappings = [
      { figmaProp: "label", codeProp: "children", propType: "string", defaultValue: "Continuar" },
      { figmaProp: "variant", codeProp: "variant", propType: "enum", defaultValue: "default" },
      { figmaProp: "checked", codeProp: "checked", propType: "boolean", defaultValue: "false" },
    ];
  }, samplePreviewPlan());
  await withReactPreview(page, sampleCatalog(), async () => {
    await button(page, "Abrir projeto").click();
    await button(areas(page), "Code").click();
    await button(tools(page), "Code Connect").click();
    await button(page, "Iniciar prévia real").click();
    await button(page.getByRole("dialog"), "Confiar e iniciar").click();
    const app = page.frameLocator('iframe[title="Prévia real do app: Button"]');
    await expect(page.getByText("Isolado via Vite")).toBeVisible({ timeout: 12000 });
    await app.locator("html").evaluate(() => window.renderDefaultButton());
    await expect(page.getByLabel("Instância React").locator("option:checked")).toHaveText("Auto · 1/1");
    await expect(page.getByText("Isolado via Vite")).toHaveCount(0);
    await expect(app.locator("#__figmify-inspector-host iframe")).toHaveCount(0);
  });
});

test("opens the link of the component chosen in the chat context picker", async ({ page }) => {
  await setupColorProject(page);
  await page.evaluate(() => {
    const project = window.projectDocuments;
    const layers = project.documents[0].pages[0].children;
    for (const [id, name, componentName] of [["card", "Card/Metric", "MetricCard"], ["badge", "Badge/New", "Badge"]]) {
      layers.push({ ...layers[0], id, name });
      project.codeConnect.entries.push({ ...project.codeConnect.entries[0], id, figmaNamePattern: name, componentName });
    }
  });
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await button(tools(page), "Code Connect").click();
  const name = page.getByRole("textbox", { name: "Nome ou padrão no Figma" });
  const pick = async (layer) => {
    await page.getByRole("button", { name: /Seleção enviada ao agente/ }).click();
    await page.getByRole("combobox", { name: "Buscar em todos os arquivos" }).fill(layer);
    await page.keyboard.press("Enter");
  };
  // Code Connect stays mounted while the person chooses a layer in Canvas & IR.
  await button(areas(page), "Canvas & IR").click();
  await page.getByRole("tab", { name: "Chat" }).click();
  await pick("Card/Metric");
  await button(areas(page), "Code").click();
  await expect(name).toHaveValue("Card/Metric");
  // An unsaved edit is never replaced.
  const notes = page.getByRole("textbox", { name: "Notas de uso para o agente" });
  await notes.fill("Em edição");
  await button(areas(page), "Canvas & IR").click();
  await pick("Button/Primary");
  await button(areas(page), "Code").click();
  await expect(name).toHaveValue("Card/Metric");
  await expect(notes).toHaveValue("Em edição");
  // A saved link does not pin the screen once another layer is chosen.
  await button(page, "Atualizar vínculo").click();
  await button(areas(page), "Canvas & IR").click();
  await pick("Badge/New");
  await button(areas(page), "Code").click();
  await expect(name).toHaveValue("Badge/New");
});

test("links a React component to a Figma layer and opens each one from the other", async ({ page }) => {
  await setupColorProject(page);
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await explore(page);
  const list = page.getByRole("list", { name: /Design System/ });
  await expect(list.getByRole("button", { name: /^Button/ })).toContainText("Vinculado");
  await expect(list.getByRole("button", { name: /^MetricCard/ })).not.toContainText("Vinculado");
  await list.getByRole("button", { name: /^MetricCard/ }).click();
  await button(page, "Vincular ao Figma").click();

  await expect(button(views(page), "Vínculos Figma")).toHaveAttribute("aria-pressed", "true");
  const name = page.getByRole("textbox", { name: "Nome ou padrão no Figma" });
  await expect(name).toHaveValue("");
  await expect(page.getByRole("textbox", { name: "Componente React" })).toHaveValue("MetricCard");
  await name.fill("Card/Metric");
  await button(page, "Salvar vínculo").click();

  await button(page, "Ver componente").click();
  await expect(page.getByRole("heading", { name: "<MetricCard />" })).toBeVisible();
  await button(views(page), "Vínculos Figma").click();
  await page.getByRole("button", { name: /^Button\/Primary/ }).click();
  await button(views(page), "Componentes React").click();
  await list.getByRole("button", { name: /^MetricCard/ }).click();
  await button(page.getByRole("group", { name: "Vínculos do componente" }), "Card/Metric").click();
  await expect(name).toHaveValue("Card/Metric");
});

test("keeps an unsaved link across both views and asks before replacing it", async ({ page }) => {
  await setupColorProject(page);
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await button(tools(page), "Code Connect").click();
  const notes = page.getByRole("textbox", { name: "Notas de uso para o agente" });
  await notes.fill("Em edição");
  await button(views(page), "Componentes React").click();
  await page.getByRole("list", { name: /Design System/ }).getByRole("button", { name: /^MetricCard/ }).click();
  await button(page, "Adicionar ao template").click();

  page.once("dialog", (dialog) => dialog.dismiss());
  await button(page, "Vincular ao Figma").click();
  await expect(explorer(page)).toBeVisible();
  await button(views(page), "Vínculos Figma").click();
  await expect(notes).toHaveValue("Em edição");

  await button(views(page), "Componentes React").click();
  await page.getByRole("list", { name: /Design System/ }).getByRole("button", { name: /^MetricCard/ }).click();
  page.once("dialog", (dialog) => dialog.accept());
  await button(page, "Vincular ao Figma").click();
  await expect(page.getByRole("textbox", { name: "Componente React" })).toHaveValue("MetricCard");
  await expect(notes).toHaveValue("");
});

test("keeps an unsaved link while the person visits Templates, the chat and the code", async ({ page }) => {
  await setupColorProject(page);
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await button(tools(page), "Code Connect").click();
  const notes = page.getByRole("textbox", { name: "Notas de uso para o agente" });
  await notes.fill("Em edição");
  const unchanged = async () => {
    await button(views(page), "Vínculos Figma").click();
    await expect(notes).toHaveValue("Em edição");
    await button(views(page), "Componentes React").click();
  };

  await button(views(page), "Componentes React").click();
  await button(page, "Adicionar ao template").click();
  await button(tools(page), "Componentes").click();
  await button(page, "Ver componentes").click();
  await unchanged();

  await button(page, "Usar em Code").click();
  await expect(button(tools(page), "Code Connect")).not.toHaveAttribute("aria-current", "page");
  await button(tools(page), "Code Connect").click();
  await unchanged();

  await button(page, "Abrir código em Code").click();
  await expect(page.getByRole("region", { name: "Arquivos do repositório" })).toBeVisible();
  await button(tools(page), "Code Connect").click();
  await unchanged();

  // Once saved, nothing is left to restore over it.
  await button(views(page), "Vínculos Figma").click();
  await button(page, "Atualizar vínculo").click();
  await notes.fill("Segunda edição");
  await button(tools(page), "Arquivos").click();
  await button(tools(page), "Code Connect").click();
  await expect(notes).toHaveValue("Segunda edição");
});

test("fills the Figma layer that was waiting for a component", async ({ page }) => {
  await setupColorProject(page);
  await page.evaluate(() => {
    window.projectDocuments.documents[0].components = [{ name: "Badge/New", componentKey: "badge" }];
  });
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await button(tools(page), "Code Connect").click();
  await page.getByRole("button", { name: /^Badge\/New/ }).click();
  await button(views(page), "Componentes React").click();
  await page.getByRole("list", { name: /Design System/ }).getByRole("button", { name: /^MetricCard/ }).click();
  await button(page, "Vincular a “Badge/New”").click();
  await expect(page.getByRole("textbox", { name: "Nome ou padrão no Figma" })).toHaveValue("Badge/New");
  await expect(page.getByRole("textbox", { name: "Componente React" })).toHaveValue("MetricCard");
});

test("the links counter of Code returns to the Figma links", async ({ page }) => {
  await setupColorProject(page);
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await explore(page);
  await page.getByTitle("Revisar os vínculos do Design System").click();
  await expect(button(views(page), "Vínculos Figma")).toHaveAttribute("aria-pressed", "true");
  await expect(explorer(page)).toHaveCount(0);
});

test("starting the preview from the components does not open a hidden comparison", async ({ page }) => {
  await setupColorProject(page);
  await page.evaluate((plan) => { window.workbenchPreviewPlan = plan; }, samplePreviewPlan());
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await explore(page);
  await page.getByRole("list", { name: /Componentes do projeto/ }).getByRole("button", { name: /ChristmasScene/ }).click();
  await page.getByRole("button", { name: "Iniciar prévia real" }).first().click();
  await button(page.getByRole("dialog"), "Confiar e iniciar").click();
  await expect(page.getByText("Prévia real (App + Inspetor React)")).toBeVisible();
  await expect(page.locator('iframe[title^="Prévia real do app:"]')).toHaveCount(1);
});

test("applies a suggested DS token to the real Vite component and undoes the change", async ({ page }) => {
  await setupColorProject(page);
  await page.evaluate((plan) => {
    window.workbenchPreviewPlan = plan;
    window.projectDocuments.codeConnect.entries[0].propMappings = [{
      figmaProp: "variant", codeProp: "variant", fixedValue: "primary", propType: "enum", defaultValue: null,
    }];
    window.mockComponentStylePlan = {
      filePath: "src/components/ui/Button.tsx", revision: "a",
      tokens: ["--brand-action", "--other", "--action"],
      metricTokens: {},
      edits: [{ channel: "background", tag: "button", property: "background", before: "var(--action)", line: 4 }],
    };
  }, samplePreviewPlan());
  await withReactPreview(page, sampleCatalog(), async (file) => {
    const source = await readFile(file, "utf8");
    const edits = [];
    await page.exposeFunction("testStyleChange", async (input) => {
      edits.push(input);
      if (edits.length > 1) throw new Error("O arquivo mudou. Releia as sugestões antes de aplicar.");
      await writeFile(file, source.replace("var(--action)", "var(--brand-action)"));
      return "undo-first";
    });
    await page.exposeFunction("testStyleUndo", async (id) => {
      if (id !== "undo-first") throw new Error("Unexpected undo id");
      await writeFile(file, source);
    });

    await button(page, "Abrir projeto").click();
    await button(areas(page), "Code").click();
    await button(tools(page), "Code Connect").click();
    await button(page, "Iniciar prévia real").click();
    await button(page.getByRole("dialog"), "Confiar e iniciar").click();
    const readings = page.getByRole("region", { name: "Cores medidas no React" });
    await expect(readings).toContainText("#6366F1", { timeout: 12000 });
    await expect(readings).toContainText("Nenhum token CSS");
    const apply = button(page, "Aplicar token de fundo");
    await expect(apply).toHaveCount(0);
    const app = page.frameLocator('iframe[title="Prévia real do app: Button"]');
    await app.locator("html").evaluate((root) => {
      root.style.setProperty("--brand-action", "#CC0000");
      root.style.setProperty("--other", "#CC0000");
    });
    const selector = page.getByLabel("Token para fundo");
    await expect(selector).toHaveValue("");
    await expect(apply).toHaveCount(0);
    await app.locator("html").evaluate((root) => root.style.removeProperty("--other"));
    await expect(selector).toHaveValue("--brand-action");
    await expect(readings).toContainText("src/components/ui/Button.tsx:4");
    await expect(readings).toContainText("var(--brand-action)");
    expect(edits).toHaveLength(0);
    await apply.click();
    await expect(readings.getByText("Igual")).toBeVisible();
    await expect(page.getByText("Cor conferida no React.")).toBeVisible();
    expect(edits).toEqual([{ componentId: "repo-button-1", revision: "a", edits: [{ edit: 0, token: "--brand-action" }] }]);
    expect(await readFile(file, "utf8")).toContain("var(--brand-action)");
    await button(page, "Desfazer").click();
    await expect(readings.getByText("Diferente")).toBeVisible();
    expect(await readFile(file, "utf8")).toEqual(source);
    await apply.click();
    await expect(page.getByRole("alert")).toContainText("O arquivo mudou");
    await expect(apply).toHaveCount(0);
    await button(page, "Reler sugestões").click();
    await expect(apply).toBeVisible();
    expect(await readFile(file, "utf8")).toEqual(source);
  });
});

async function withStyleProject(page, run) {
  await setupColorProject(page);
  await page.evaluate((plan) => {
    window.workbenchPreviewPlan = plan;
    const layer = window.projectDocuments.documents[0].pages[0].children[0];
    layer.cornerRadius = 12;
    layer.autoLayout = { mode: "HORIZONTAL", spacing: 8, paddingTop: 8, paddingRight: 16, paddingBottom: 8, paddingLeft: 16 };
    layer.children = [
      { ...layer, autoLayout: null, nodeType: "TEXT", name: "Label", id: "1:2", fills: [], text: {
        characters: "Comprar", fontFamily: "Arial", fontSize: 16, fontWeight: 400, lineHeight: 24, letterSpacing: 0,
      } },
      { ...layer, autoLayout: null, nodeType: "RECTANGLE", id: "1:3", name: "Icon", fills: [] },
    ];
    const edit = (property, before, kind, affects, numeric = true, slot = 0) => ({
      tag: "button", line: 5, channel: affects[0], property, before,
      metric: { kind, affects, numeric, slot, prefix: null, template: numeric ? '"var(--token)"' : "var(--token)" },
    });
    window.mockComponentStylePlan = {
      revision: "s1", filePath: "src/components/ui/Button.tsx", tokens: ["--brand-action", "--other"],
      metricTokens: { "--font-size-body": "fontSize", "--space-md": "spacing", "--space-sm": "spacing", "--radius-lg": "radius" },
      edits: [
        edit("fontSize", "14", "fontSize", ["fontSize"]),
        edit("padding", "10px", "spacing", ["paddingRight", "paddingLeft"], false, 1),
        edit("gap", "4", "spacing", ["rowGap", "columnGap"]),
        edit("borderRadius", "6", "radius", ["borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius"]),
        { channel: "background", tag: "button", property: "background", before: "var(--action)", line: 4 },
      ],
    };
  }, samplePreviewPlan());
  await withReactPreview(page, sampleCatalog(), async (file) => {
    const source = await readFile(file, "utf8");
    const cases = [
      ["Tipografia", "tamanho da fonte", "--font-size-body", "fontSize: 14", 'fontSize: "var(--font-size-body)"'],
      ["Espaçamentos", "padding horizontal", "--space-md", "8px 10px", "8px var(--space-md)"],
      ["Espaçamentos", "distância horizontal", "--space-sm", "gap: 4", 'gap: "var(--space-sm)"'],
      ["Raio dos cantos", "raio", "--radius-lg", "borderRadius: 6", 'borderRadius: "var(--radius-lg)"'],
    ];
    const history = { previous: source, requests: [], undos: 0 };
    await page.exposeFunction("testStyleChange", async (input) => {
      history.requests.push(input);
      expect(input.componentId).toBe("repo-button-1");
      expect(input.revision).toBe("s1");
      history.previous = await readFile(file, "utf8");
      let next = history.previous;
      for (const { edit, token } of input.edits) {
        if (edit === 4) {
          expect(token).toBe("--brand-action");
          next = next.replace("var(--action)", "var(--brand-action)");
        } else {
          const [, , expected, before, after] = cases[edit];
          expect(token).toBe(expected);
          next = next.replace(before, after);
        }
      }
      await writeFile(file, next);
      return "undo-style";
    });
    await page.exposeFunction("testStyleUndo", async (id) => {
      expect(id).toBe("undo-style");
      history.undos++;
      await writeFile(file, history.previous);
    });
    await button(page, "Abrir projeto").click();
    await button(areas(page), "Code").click();
    await button(tools(page), "Code Connect").click();
    await button(page, "Iniciar prévia real").click();
    await button(page.getByRole("dialog"), "Confiar e iniciar").click();
    const panel = page.getByRole("region", { name: "Medidas do componente" });
    await expect(panel).toContainText("14px", { timeout: 12000 });
    const app = page.frameLocator('iframe[title="Prévia real do app: Button"]');
    await app.locator("html").evaluate((el) => {
      el.style.setProperty("--font-size-body", "1rem");
      el.style.setProperty("--space-md", "16px");
      el.style.setProperty("--space-sm", "0.5rem");
      el.style.setProperty("--radius-lg", "12px");
    });
    for (const [, label, token] of cases) {
      await expect(panel.getByLabel("Token para " + label)).toHaveValue(token);
    }
    await run({ app, panel, file, source, cases, history });
  });
}

test("compares live typography, spacing and radii and verifies each applied token in Vite", async ({ page }) => {
  await withStyleProject(page, async ({ app, panel, file, source, cases, history }) => {
    const icons = app.locator("button i");
    await icons.evaluateAll((items) => items.forEach((item) => item.hidden = true));
    await expect(panel.getByLabel("Token para distância horizontal")).toHaveCount(0);
    await expect(panel.getByRole("region", { name: "Espaçamentos" })).toContainText("Sem comparação");
    await icons.evaluateAll((items) => items.forEach((item) => item.hidden = false));
    await expect(panel.getByLabel("Token para distância horizontal")).toHaveValue("--space-sm");
    await panel.scrollIntoViewIfNeeded();
    expect(await readFile(file, "utf8")).toEqual(source);
    for (const [, label, , , after] of cases) {
      const apply = button(panel, "Aplicar token de " + label);
      await apply.click();
      await expect(apply).toHaveCount(0);
      await expect(page.getByText("Medida conferida no React.")).toBeVisible();
      expect(await readFile(file, "utf8")).toContain(after);
    }
    await expect(panel.getByText("Tudo igual")).toHaveCount(3);
    await button(page, "Desfazer").click();
    await expect(button(panel, "Aplicar token de raio")).toBeVisible();
    expect(await readFile(file, "utf8")).toBe(history.previous);
  });
});

test("reviews selected style changes and restores the whole batch in one undo", async ({ page }) => {
  await withStyleProject(page, async ({ app, file, source, cases, history }) => {
    const theme = app.locator("html");
    await theme.evaluate((el) => {
      el.style.setProperty("--brand-action", "#CC0000");
      el.style.setProperty("--other", "#CC0000");
    });
    const token = page.getByLabel("Token para fundo");
    await expect(token).toHaveValue("");
    const review = button(page, "Revisar lote");
    const dialog = page.getByRole("dialog", { name: /Revisar correções/ });
    await review.click();
    await expect(dialog.getByRole("checkbox")).toHaveCount(4);
    await expect(dialog).toContainText("Fundo");
    await button(dialog, "Cancelar").click();
    await token.selectOption("--brand-action");
    await review.click();
    await expect(dialog).toContainText("src/components/ui/Button.tsx");
    await expect(dialog).toContainText("var(--brand-action)");
    await expect(dialog).toContainText("var(--space-md)");
    await expect(dialog).toContainText("5 de 5 selecionadas");
    await button(dialog, "Limpar seleção").click();
    await expect(button(dialog, "Aplicar 0 correções")).toBeDisabled();
    await button(dialog, "Selecionar todas").click();
    await theme.evaluate((el) => el.style.setProperty("--space-md", "28px"));
    await expect(dialog.getByRole("alert")).toContainText("A prévia mudou");
    await expect(button(dialog, "Aplicar 5 correções")).toBeDisabled();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    expect(history.requests).toHaveLength(0);
    expect(await readFile(file, "utf8")).toEqual(source);
    await theme.evaluate((el) => {
      el.style.setProperty("--space-md", "16px");
      el.style.setProperty("--space-sm", "0.57142857em");
    });
    await expect(page.getByLabel("Token para padding horizontal")).toHaveValue("--space-md");
    await review.click();
    await expect(dialog.getByRole("alert")).toContainText("--space-sm");
    await expect(button(dialog, "Aplicar 5 correções")).toBeDisabled();
    await dialog.getByRole("checkbox", { name: "Distância horizontal" }).uncheck();
    await button(dialog, "Aplicar 4 correções").click();
    await expect(page.getByText("4 de 4 conferidas no React.")).toBeVisible();
    expect(history.requests).toHaveLength(1);
    expect(history.requests[0].edits.map(({ edit }) => edit)).toEqual([4, 0, 1, 3]);
    const applied = await readFile(file, "utf8");
    expect(applied).toContain("var(--brand-action)");
    expect(applied).toContain("gap: 4");
    for (const i of [0, 1, 3]) expect(applied).toContain(cases[i][4]);
    await button(page, "Desfazer tudo").click();
    await expect(page.getByLabel("Token para tamanho da fonte")).toHaveValue("--font-size-body");
    expect(history.undos).toBe(1);
    expect(await readFile(file, "utf8")).toEqual(source);
    await expect(button(page, "Desfazer tudo")).toHaveCount(0);
  });
});

test("audits saved links in one Vite page and applies and undoes a reviewed multi-file batch", async ({ page }) => {
  await setupColorProject(page);
  await page.evaluate((plan) => {
    window.workbenchPreviewPlan = plan;
    const { componentCatalog, codeConnect, documents } = window.projectDocuments;
    const entries = codeConnect.entries;
    const layers = documents[0].pages[0].children;
    const button = componentCatalog.localComponents.find((c) => c.name === "Button");
    componentCatalog.localComponents.push({ ...button, id: "repo-other", filePath: "Other.tsx", importPath: "@/Other" });
    entries[0].propMappings = [{ figmaProp: "variant", codeProp: "variant", propType: "enum", fixedValue: "primary" }];
    for (const [name, component, path] of [
      ["Button/Other", "Button", "@/Other"],
      ["Christmas", "ChristmasScene", "@/components/landing/ChristmasScene"],
      ["Lost layer", "Button", "@/Other"],
      ["Unknown", "Missing", "@/Missing"],
      ["Button/Secondary", "Button", "@/components/ui/Button"],
    ]) {
      entries.push({ ...entries[0], id: name, figmaNamePattern: name, componentName: component, importPath: path,
        propMappings: name === "Button/Secondary" ? [{ ...entries[0].propMappings[0], fixedValue: "secondary" }] : [] });
      if (name !== "Lost layer") layers.push({ ...layers[0], id: name, name });
    }
    const stylePlan = (filePath, before) => ({
      revision: filePath, filePath, tokens: ["--brand-action"], metricTokens: {},
      edits: [{ channel: "background", tag: "button", property: "background", before, line: 4 }],
    });
    window.mockLinkedPlans = {
      "repo-button-1": stylePlan(button.filePath, "var(--action)"),
      "repo-other": stylePlan("Other.tsx", "#ff0000"),
    };
  }, samplePreviewPlan());
  await withReactPreview(page, sampleCatalog(), async (first, second) => {
    const a = await readFile(first, "utf8");
    const b = await readFile(second, "utf8");
    const writes = [];
    await page.exposeFunction("testLinkedChanges", async (inputs) => {
      writes.push(inputs);
      await writeFile(first, a.replace("var(--action)", "var(--brand-action)"));
      await writeFile(second, b.replace("#ff0000", "var(--brand-action)"));
      return "multi-undo";
    });
    await page.exposeFunction("testStyleUndo", async (id) => {
      expect(id).toBe("multi-undo");
      await writeFile(first, a);
      await writeFile(second, b);
    });
    await button(page, "Abrir projeto").click();
    await button(areas(page), "Code").click();
    await button(tools(page), "Code Connect").click();
    const analyze = button(page, "Analisar todos (6)");
    const dialog = page.getByRole("dialog");
    await analyze.click();
    await expect(dialog).toContainText("Inicie a prévia real");
    await expect(dialog).toContainText("Camada não encontrada");
    await button(dialog, "Iniciar prévia real").click();
    await button(dialog, "Confiar e iniciar").click();
    await expect(page.getByRole("region", { name: "Cores medidas no React" })).toContainText("#6366F1", { timeout: 12000 });
    const html = page.frameLocator('iframe[title="Prévia real do app: Button"]').locator("html");
    await html.evaluate((el) => el.style.setProperty("--brand-action", "#CC0000"));
    await analyze.click();
    await expect(dialog).toContainText("Divergentes (3)");
    await expect(dialog).toContainText("Incompletos (3)");
    await expect(dialog).toContainText("Não montado nesta página");
    await expect(dialog).toContainText("TSX fora do catálogo");
    await expect(dialog.getByRole("region", { name: "Button/Other" })).toContainText("#FF0000");
    await expect(dialog.getByRole("region", { name: "Button/Primary" })).toContainText("#6366F1");
    await button(dialog, "Divergentes (3)").click();
    await expect(dialog.getByRole("region")).toHaveCount(3);
    await dialog.getByLabel("Filtrar relatório").fill("Other.tsx");
    await expect(dialog.getByRole("region")).toHaveCount(1);
    await dialog.getByLabel("Filtrar relatório").clear();
    const review = button(dialog, "Revisar lote completo (2)");
    await review.click();
    await expect(dialog).toContainText("2 de 2 selecionadas · 2 arquivos");
    await expect(dialog).toContainText("Button/Primary · Button/Secondary");
    await button(dialog, "Limpar seleção").click();
    await expect(button(dialog, "Aplicar 0 correções")).toBeDisabled();
    await button(dialog, "Selecionar todas").click();
    await button(dialog, "Voltar").click();
    expect(writes).toHaveLength(0);
    await review.click();
    await html.evaluate((el) => el.style.setProperty("--brand-action", "#FFFFFF"));
    await button(dialog, "Aplicar 2 correções").click();
    await expect(dialog.getByRole("alert")).toContainText("prévia mudou");
    expect(writes).toHaveLength(0);
    await html.evaluate((el) => el.style.setProperty("--brand-action", "#CC0000"));
    await button(dialog, "Analisar novamente").click();
    await review.click();
    await button(dialog, "Aplicar 2 correções").click();
    await expect(dialog).toContainText("Sem diferenças (3)", { timeout: 12000 });
    await expect(dialog).toContainText("2 de 2 correções confirmadas no React");
    expect(writes).toEqual([[
      { componentId: "repo-button-1", revision: "src/components/ui/Button.tsx", edits: [{ edit: 0, token: "--brand-action" }] },
      { componentId: "repo-other", revision: "Other.tsx", edits: [{ edit: 0, token: "--brand-action" }] },
    ]]);
    await button(dialog, "Desfazer tudo").click();
    await expect(dialog).toContainText("Divergentes (3)");
    expect(await readFile(first, "utf8")).toBe(a);
    expect(await readFile(second, "utf8")).toBe(b);
    await button(dialog, "Fechar relatório").click();
    await expect(dialog).toHaveCount(0);
    await html.evaluate(() => history.pushState(null, "", "/active-theme"));
    await page.getByRole("button", { name: /^Unknown/ }).click();
    await analyze.click();
    await expect(dialog).toContainText("Divergentes (3)");
    await expect(review).toBeVisible();
    expect(await page.frameLocator('iframe[title^="Prévia real do app:"]').locator("html")
      .evaluate(() => location.pathname)).toBe("/active-theme");
  });
});

test("measures unmounted exports and variants in isolated Vite frames with mapped props and the active theme", async ({ page }) => {
  await setupColorProject(page);
  const catalog = sampleCatalog();
  for (const name of ["Lazy", "WithProvider"]) {
    catalog.localComponents.push({
      id: "repo-" + name, name, filePath: "Lazy.tsx", importPath: "@/Lazy",
      exportType: name === "Lazy" ? "default" : "named", props: [], description: null, sourcePreview: "",
    });
  }
  await page.evaluate(({ catalog, plan }) => {
    window.workbenchPreviewPlan = plan;
    window.projectDocuments.componentCatalog = catalog;
    const { codeConnect, documents } = window.projectDocuments;
    const layers = documents[0].pages[0].children;
    const fixed = (codeProp, fixedValue, propType = "string") => ({ codeProp, fixedValue, figmaProp: codeProp, propType });
    codeConnect.entries[0].propMappings = [fixed("variant", "primary")];
    for (const name of ["Lazy", "WithProvider", "Button"]) {
      const item = catalog.localComponents.find((c) => c.name === name);
      const label = name === "Button" ? "Button/Ghost" : name;
      codeConnect.entries.push({ ...codeConnect.entries[0], id: label, figmaNamePattern: label, componentName: name,
        importPath: item.importPath, exportType: item.exportType,
        propMappings: name === "Lazy" ? [fixed("children", "Comprar"), fixed("count", "3", "number"),
          fixed("active", "false", "boolean"), { codeProp: "tone", figmaProp: "Tone", propType: "enum" }]
          : [fixed("variant", "ghost"), fixed("children", "Comprar")] });
      layers.push({ ...layers[0], id: label, name: label, variantProperties: { Tone: "sale" },
        ...(name === "Lazy" && { cornerRadius: 8 }) });
    }
    window.mockLinkedPlans = { "repo-Lazy": {
      revision: "r1", filePath: "Lazy.tsx", tokens: ["--brand-action"], metricTokens: {},
      edits: [{ channel: "background", tag: "button", property: "background", before: "var(--sale)", line: 7 }],
    } };
  }, { catalog, plan: samplePreviewPlan() });
  await withReactPreview(page, catalog, async (_, __, file) => {
    const before = await readFile(file, "utf8");
    await page.exposeFunction("testLinkedChanges", async (inputs) => {
      expect(inputs).toEqual([{ componentId: "repo-Lazy", revision: "r1", edits: [{ edit: 0, token: "--brand-action" }] }]);
      await writeFile(file, before.replace("var(--sale)", "var(--brand-action)"));
      return "lazy-undo";
    });
    await page.exposeFunction("testStyleUndo", async () => writeFile(file, before));
    await button(page, "Abrir projeto").click();
    await button(areas(page), "Code").click();
    await button(tools(page), "Code Connect").click();
    const dialog = page.getByRole("dialog");
    await button(page, "Iniciar prévia real").first().click();
    await button(dialog, "Confiar e iniciar").click();
    await expect(page.getByRole("region", { name: "Cores medidas no React" })).toContainText("#6366F1", { timeout: 12000 });
    const html = page.frameLocator('iframe[title="Prévia real do app: Button"]').locator("html");
    await html.evaluate((el) => {
      history.pushState(null, "", "/offers");
      document.head.appendChild(document.createElement("style")).textContent =
        '[data-theme="dark"] #root { --sale: #123456 } [data-theme="light"] #root { --sale: #654321 }';
      el.dataset.theme = "dark";
      el.style.setProperty("--brand-action", "#CC0000");
    });
    const analyze = button(page, "Analisar todos (4)");
    const frames = page.frameLocator('iframe[title="Prévia real do app: Button"]').locator("#__figmify-inspector-host iframe");
    // Keep one React commit suspended independently of Vite's module cache.
    await html.evaluate(() => { window.holdLazyRender = true; });
    await analyze.click();
    await expect(frames.first()).toBeAttached();
    await expect(dialog.getByRole("status")).toContainText("Medindo vínculos no Vite");
    await button(dialog, "Fechar relatório").click();
    await expect(frames).toHaveCount(0);
    await html.evaluate(() => { window.holdLazyRender = false; });
    await analyze.click();
    const row = (name) => dialog.getByRole("region", { name, exact: true });
    await expect(row("Button/Primary")).toContainText("Na página", { timeout: 12000 });
    await expect(row("WithProvider")).toContainText("Falha ao renderizar");
    await expect(row("Button/Ghost")).toContainText("Isolado via Vite");
    await expect(row("Button/Ghost")).toContainText("#6366F1");
    await expect(row("Lazy")).toContainText("Isolado via Vite");
    await expect(row("Lazy")).toContainText("#123456");
    await expect(row("Lazy")).toContainText("17px");
    await html.evaluate((el) => el.dataset.theme = "light");
    await button(dialog, "Analisar novamente").click();
    await expect(row("Lazy")).toContainText("#654321");
    await button(dialog, "Revisar lote completo (1)").click();
    await dialog.getByRole("button", { name: /^Aplicar 1 corre/ }).click();
    await expect(dialog).toContainText("Correção confirmada no React", { timeout: 12000 });
    await button(dialog, "Desfazer tudo").click();
    await expect(row("Lazy")).toContainText("#654321");
    expect(await readFile(file, "utf8")).toBe(before);
    expect(await html.evaluate(() => [location.pathname, getComputedStyle(document.body).getPropertyValue("--isolated-only"),
      document.querySelector("#__figmify-inspector-host").shadowRoot.querySelectorAll("iframe").length]))
      .toEqual(["/offers", "", 0]);
  });
});

test("configures ordered React providers and distinguishes inherited values and centered content from confirmed findings", async ({ page }) => {
  await setupColorProject(page);
  const catalog = sampleCatalog();
  for (const name of ["WithProvider", "ProjectProvider", "ThemeProvider"]) {
    catalog.localComponents.push({
      id: "repo-" + name, name, filePath: "Lazy.tsx", importPath: "@/Lazy",
      exportType: "named", props: [], description: null, sourcePreview: "",
    });
  }
  await page.evaluate(({ catalog, plan }) => {
    window.workbenchPreviewPlan = plan;
    const project = window.projectDocuments;
    project.componentCatalog = catalog;
    const { entries } = project.codeConnect;
    entries[0].propMappings = [{ figmaProp: "label", codeProp: "children", propType: "string", fixedValue: "Comprar" }];
    entries.push({ ...entries[0], id: "dependent", figmaNamePattern: "Offers", componentName: "WithProvider", importPath: "@/Lazy" });
    const layers = project.documents[0].pages[0].children;
    layers.push({ ...layers[0], id: "offers", name: "Offers",
      autoLayout: { mode: "HORIZONTAL", paddingTop: 10, paddingBottom: 10, paddingLeft: 0, paddingRight: 0 },
      children: [{ ...layers[0], nodeType: "TEXT", name: "Label", id: "label", fills: [], text: {
        characters: "Offers", fontSize: 14, fontWeight: 600, fontFamily: "Arial", lineHeight: 20,
      } }] });
  }, { catalog, plan: samplePreviewPlan() });
  await withReactPreview(page, catalog, async () => {
    await button(page, "Abrir projeto").click();
    await button(areas(page), "Code").click();
    await button(tools(page), "Code Connect").click();
    const dialog = page.getByRole("dialog");
    await button(page, "Iniciar prévia real").click();
    await button(dialog, "Confiar e iniciar").click();
    await expect(page.getByRole("region", { name: "Cores medidas no React" })).toContainText("#6366F1", { timeout: 12000 });
    const html = page.frameLocator('iframe[title="Prévia real do app: Button"]').locator("html");
    await html.evaluate((el) => {
      el.style.font = "400 16px/24px Arial";
      document.querySelector("#secondary").style.background = "#00FF00";
    });
    await button(page, "Analisar todos (2)").click();
    const offers = dialog.getByRole("region", { name: "Offers" });
    const primary = dialog.getByRole("region", { name: "Button/Primary" });
    await expect(offers).toContainText("Falha ao renderizar");
    await expect(primary).toContainText("Instâncias com estilos diferentes");
    await expect(dialog).toContainText("Divergentes (0)");
    await button(dialog, "Contexto").click();
    await button(dialog, "Adicionar provider").click();
    await dialog.getByLabel("Provider 1", { exact: true }).selectOption({ label: "ProjectProvider · Lazy.tsx" });
    await dialog.getByLabel("Props do provider 1").fill("{");
    await button(dialog, "Salvar e analisar").click();
    await expect(dialog.getByRole("alert")).toContainText("JSON");
    await dialog.getByLabel("Props do provider 1").fill('{"initialEntries":["/shop"],"initialState":{"cart":[1,2]}}');
    await button(dialog, "Adicionar provider").click();
    await dialog.getByLabel("Provider 2", { exact: true }).selectOption({ label: "ThemeProvider · Lazy.tsx" });
    await dialog.getByLabel("Props do provider 2").fill('{"theme":"dark"}');
    await button(dialog, "Salvar e analisar").click();
    await expect(offers).toContainText("Confira a ordem");
    await button(dialog, "Contexto").click();
    await button(dialog, "Subir provider 2").click();
    await dialog.getByLabel("Isolar todos os vínculos").check();
    await button(dialog, "Salvar e analisar").click();
    await expect(primary).toContainText("Isolado via Vite");
    await expect(primary).toContainText("#6366F1");
    await expect(offers).toContainText("A conferir");
    await expect(offers).toContainText("5 medidas");
    await expect(offers).toContainText("Conteúdo centralizado");
    await expect(offers).toContainText("tipografia herdada");
    await expect(offers).not.toContainText("#111111");
    await expect(dialog).toContainText("Divergentes (1)");
    await expect(dialog).toContainText("Incompletos (1)");
    await button(dialog, "Contexto").click();
    await button(dialog, "Restaurar padrão").click();
    await button(dialog, "Cancelar").click();
    await expect(offers).toContainText("5 medidas");
    await button(offers, "Rever vínculo").click();
    await expect(dialog).toHaveCount(0);
    await button(tools(page), "Arquivos").click();
    await button(tools(page), "Code Connect").click();
    await button(page, "Contexto das prévias (2)").click();
    await expect(dialog.getByLabel("Props do provider 1")).toHaveValue('{"theme":"dark"}');
    await button(dialog, "Restaurar padrão").click();
    await button(dialog, "Salvar e analisar").click();
    await expect(offers).toContainText("Falha ao renderizar");
    await button(primary, "Abrir TSX").click();
    await expect(page.getByRole("region", { name: "Arquivos do repositório" })).toBeVisible();
  });
});

async function openRegistries(page) {
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await button(tools(page), "Componentes").click();
}

const requests = (page) => page.evaluate(() => window.shadcnRequests);
const shadcnProject = (page) => page.evaluate(() => {
  window.projectDocuments = {
    detectedShadcn: { uiAlias: "@app/ui", registries: ["@studio"], base: "base", style: "base-nova" },
  };
  window.shadcnPages = () => ({ total: 2, items: [
    { id: "@studio/login-01", kind: "block", description: "A login form." },
    { id: "@studio/menu", kind: "ui", description: "" },
  ] });
});
const registry = (page, name) => page.getByRole("group", { name: "Registries do projeto" }).getByRole("button", { name, exact: true });
const searchOf = (source, query = "", kind = null, offset = 0) => ({ command: "search_shadcn_items", source, query, kind, offset });

test("shadcn shows the code, base and files of an item, then installs it keeping existing files", async ({ page }) => {
  await shadcnProject(page);
  await page.evaluate(() => {
    window.shadcnDetail = {
      description: "Entrada com e-mail.", bases: ["radix"], dependencies: ["radix-ui"], registryDependencies: ["button"],
      files: [{ path: "login-form.tsx", content: "export const LoginForm = 1;" }, { path: "login.css", content: ".login {}" }],
    };
  });
  await openRegistries(page);
  expect(await requests(page)).toEqual([]);
  await registry(page, "@studio").click();
  await page.getByLabel("Componente ou descrição").fill("login");
  await button(page, "Buscar").click();
  await page.getByRole("button", { name: /^login-01/ }).click();
  const item = page.getByRole("article", { name: "@studio/login-01" });
  await expect(item.locator("pre")).toHaveText("export const LoginForm = 1;");
  await item.getByLabel("Arquivo do item").selectOption("login.css");
  await expect(item.locator("pre")).toHaveText(".login {}");
  await expect(item).toContainText("radix-ui");
  await expect(item).toContainText("Este item usa Radix, e o projeto usa Base UI.");
  await expect(item.getByRole("region", { name: "Arquivos no projeto" })).toContainText("Já existesrc/components/ui/button.tsx");
  await expect(item).toContainText("Se forem mantidos, o item usa a versão do projeto");
  await button(item, "Revisar instalação").click();
  const review = page.getByRole("region", { name: "Revisão da instalação" });
  await expect(review.getByRole("listitem")).toHaveText(["Criarsrc/components/login-form.tsx", "Já existesrc/components/ui/button.tsx"]);
  await expect(review.getByRole("checkbox")).not.toBeChecked();
  await page.evaluate(() => { window.shadcnAddError = "O projeto mudou"; });
  await button(review, "Instalar no projeto").click();
  await expect(page.getByRole("alert")).toContainText("O projeto mudou");
  await page.evaluate(() => { window.shadcnAddError = ""; });
  await button(review, "Instalar no projeto").click();
  await expect(page.getByRole("status").filter({ hasText: "Instalação concluída" })).toContainText("Mantidos: 1");
  await expect(review).toHaveCount(0);
  // The item stays open and its files are read again.
  await expect(item).toBeVisible();
  const add = { command: "add_shadcn_items", items: ["@studio/login-01"], overwrite: false, revision: "r1" };
  const view = { command: "view_shadcn_item", id: "@studio/login-01" };
  const plan = { command: "plan_shadcn_add", items: ["@studio/login-01"] };
  await expect.poll(() => requests(page)).toEqual([
    searchOf("@studio"), searchOf("@studio", "login"), view, plan, plan, add, add, view, plan,
  ]);
});

test("shadcn reviews items of several registries together", async ({ page }) => {
  await shadcnProject(page);
  await page.evaluate(() => {
    window.shadcnPages = ({ source, offset }) => source
      ? { total: 1, items: [{ id: `${source}/card`, kind: "ui", description: "" }] }
      : { total: 2, failed: ["@studio"], next: offset ? null : 50, items: [{ id: offset ? "@shadcn/b" : "@shadcn/a", kind: "ui", description: "" }] };
  });
  await openRegistries(page);
  await registry(page, "Todos").click();
  await expect(page.getByRole("alert")).toContainText("Sem resposta de @studio");
  // What is typed after the search does not change the next page.
  await page.getByLabel("Componente ou descrição").fill("outra coisa");
  await button(page, "Carregar mais").click();
  await expect(page.getByText("2 de 2 itens")).toBeVisible();
  await page.getByLabel("Selecionar @shadcn/b").check();
  await registry(page, "@studio").click();
  await page.getByLabel("Selecionar @studio/card").check();
  await button(page, "Revisar seleção (2)").click();
  await expect(page.getByRole("region", { name: "Revisão da instalação" })).toBeVisible();
  await button(page, "Cancelar").click();
  await expect(page.getByLabel("Selecionar @studio/card")).toBeChecked();
  await page.getByLabel("Tipo de item").selectOption("block");
  await expect.poll(() => requests(page)).toEqual([
    searchOf(null), searchOf(null, "", null, 50), searchOf("@studio"),
    { command: "plan_shadcn_add", items: ["@shadcn/b", "@studio/card"] }, searchOf("@studio", "", "block"),
  ]);
});

test("shadcn ignores late answers and opens what it can of a broken item", async ({ page }) => {
  await shadcnProject(page);
  await page.evaluate(() => {
    window.shadcnPages = ({ source, query }) => ({ total: 1, items: [{ id: `${source}/${query || "first"}`, kind: "ui", description: "" }] });
    window.shadcnSearchDelay = ({ query }) => query === "slow" && new Promise((done) => { window.answerSlow = done; });
    window.shadcnPlanError = "O item grava em um caminho protegido";
  });
  await openRegistries(page);
  await registry(page, "@studio").click();
  await expect(page.getByLabel("Selecionar @studio/first")).toBeVisible();
  await page.getByLabel("Componente ou descrição").fill("slow");
  await button(page, "Buscar").click();
  await expect(page.getByText("Consultando @studio…")).toBeVisible();
  await registry(page, "@shadcn").click();
  await expect(page.getByLabel("Selecionar @shadcn/first")).toBeVisible();
  await page.evaluate(() => window.answerSlow());
  await expect(page.getByLabel(/^Selecionar/)).toHaveCount(1);
  await page.getByRole("button", { name: /^first/ }).click();
  const item = page.getByRole("article", { name: "@shadcn/first" });
  await expect(item.getByRole("region", { name: "Instruções do registry" })).toHaveCount(0);
  await expect(item).toContainText("O registry não publicou código para este item.");
  await expect(item).toContainText("BaseNão declarada");
  await expect(item).toContainText("Não foi possível simular a instalação. O item grava em um caminho protegido");
  await expect(item).not.toContainText("Este item usa");
});

test("shadcn recovers from an offline directory and lets a registry be seen before it is chosen", async ({ page }) => {
  await shadcnProject(page);
  await page.evaluate(() => { window.directoryOffline = true; });
  await openRegistries(page);
  await button(page, "Adicionar registry").click();
  await expect(page.getByRole("alert")).toContainText("Diretório indisponível");
  await page.evaluate(() => { window.directoryOffline = false; });
  await button(page, "Atualizar diretório").click();
  const community = page.getByRole("listitem", { name: "@community" });
  await expect(page.getByText(/seleção inicial do Figmify no topo e os demais em ordem alfabética/)).toBeVisible();
  await expect(community).toContainText("Seleção inicial");
  await expect(community).toContainText("12 itens");
  await expect(page.getByRole("listitem", { name: "@offline" })).toContainText("Indisponível na última checagem");
  await page.getByLabel("Filtrar registries").fill("forms");
  await expect(page.getByText("1 de 2 registries")).toBeVisible();
  await button(community, "Ver itens").click();
  await button(page, "Usar no projeto").click();
  await expect(registry(page, "@community")).toBeVisible();
  await page.getByLabel("Componente ou descrição").fill("menu lateral");
  await button(page, "Pedir ao agente").click();
  await expect(page.getByRole("textbox", { name: "Pedido ao agente" })).toHaveValue(/@community.*menu lateral/);
  expect(await page.evaluate(() => window.prompts)).toEqual([]);
  const list = "list_shadcn_registries";
  expect(await requests(page)).toEqual([list, list, searchOf("@community"), { command: "use_shadcn_registry", name: "@community" }]);
});

test("shadcn keeps a long item inside the window and the typed names as they are", async ({ page }) => {
  await shadcnProject(page);
  await page.evaluate(() => {
    window.shadcnDetail = { files: [{ path: "menu.tsx", content: `const classes = "${"rounded-md ".repeat(200)}";` }] };
  });
  await openRegistries(page);
  await registry(page, "@studio").click();
  const literal = async (field) => {
    await expect(field).toHaveAttribute("autocorrect", "off");
    await expect(field).toHaveAttribute("autocapitalize", "none");
    await expect(field).toHaveAttribute("spellcheck", "false");
  };
  await literal(page.getByLabel("Componente ou descrição"));
  const list = page.getByRole("list", { name: "Itens encontrados" });
  const before = await list.boundingBox();
  await page.getByRole("button", { name: /^menu/ }).click();
  const code = page.getByRole("article", { name: "@studio/menu" }).locator("pre");
  await expect(code).toContainText("rounded-md");
  expect((await list.boundingBox()).width).toBe(before.width);
  const box = await code.boundingBox();
  expect(box.x + box.width).toBeLessThanOrEqual(page.viewportSize().width);
  await button(page, "Adicionar registry").click();
  await literal(page.getByLabel("Filtrar registries"));
  await page.getByText("Cadastrar outro endereço").click();
  await literal(page.getByLabel("Nome do registry"));
  await literal(page.getByLabel("Modelo de URL do registry"));
});

test("shadcn tells what is left to do by hand after an install", async ({ page }) => {
  await shadcnProject(page);
  await page.evaluate(() => {
    window.projectDocuments.detectedShadcn.tailwindCss = "src/styles/index.css";
    window.shadcnDetail = { docs: "Envolva o app com o TooltipProvider.\n<b>texto</b>" };
    // As in a second install: the first one left `macos.css`, and nobody imported it.
    window.shadcnPlanFiles = [
      { path: "src/app/macos.css", action: "skip" }, { path: "src/styles/extra.css", action: "create" },
      { path: "src/app/old.css", action: "overwrite" },
    ];
    window.shadcnUnimported = ["src/app/macos.css", "src/styles/extra.css"];
  });
  await openRegistries(page);
  await registry(page, "@studio").click();
  await page.getByRole("button", { name: /^menu/ }).click();
  const item = page.getByRole("article", { name: "@studio/menu" });
  await expect(item.getByRole("region", { name: "Instruções do registry" })).toContainText("<b>texto</b>");
  await expect(item).toContainText("acrescente em src/styles/index.css");
  await expect(item.getByText("@import \"")).toHaveText('@import "../app/macos.css";\n@import "./extra.css";');
  await button(item, "Revisar instalação").click();
  await button(page, "Instalar no projeto").click();
  await expect(page.getByRole("status").filter({ hasText: "Instalação concluída" })).toContainText('Falta acrescentar @import "../app/macos.css"; @import "./extra.css"; em src/styles/index.css.');
});

test("shadcn removes a registry only after a confirmation and explains a refusal", async ({ page }) => {
  await shadcnProject(page);
  await openRegistries(page);
  await registry(page, "@shadcn").click();
  await expect(button(page, "Remover")).toHaveCount(0);
  await registry(page, "@studio").click();
  await page.getByLabel("Selecionar @studio/menu").check();
  await button(page, "Remover").click();
  await button(page, "Cancelar").click();
  await button(page, "Remover").click();
  await page.evaluate(() => { window.shadcnConfigError = "Essa origem tem configuração própria"; });
  await button(page, "Remover registry").click();
  await expect(page.getByRole("alert")).toContainText("configuração própria");
  await expect(registry(page, "@studio")).toBeVisible();
  await page.evaluate(() => { window.shadcnConfigError = ""; });
  await button(page, "Remover registry").click();
  await expect(registry(page, "@studio")).toHaveCount(0);
  await expect(registry(page, "Todos")).toHaveCount(0);
  await expect(page.getByRole("group", { name: "Itens selecionados" })).toHaveCount(0);
  expect((await requests(page)).filter(({ command }) => command === "remove_shadcn_registry")).toHaveLength(2);
});

test("shadcn reflects external configuration changes automatically and keeps project origins separate", async ({ page }) => {
  await shadcnProject(page);
  await openRegistries(page);
  await button(page, "Configuração").click();
  await expect(page.getByText(/@app\/ui · base-nova/)).toBeVisible();
  await expect(button(page, "Atualizar projeto")).toHaveCount(0);
  await page.evaluate(() => window.emitCatalogUpdate({
    detectedShadcn: { uiAlias: "@app/ui", registries: ["@studio"], base: "radix", style: "radix-nova" },
  }));
  await expect(page.getByText(/@app\/ui · radix-nova/)).toBeVisible();
  await button(page, "Adicionar registry").click();
  await page.getByText("Cadastrar outro endereço").click();
  await page.getByLabel("Nome do registry").fill("@equipe");
  await page.getByLabel("Modelo de URL").fill("https://example.org/r/{name}.json");
  await button(page, "Salvar em components.json").click();
  await expect(page.getByRole("heading", { name: "@equipe" })).toBeVisible();
  await expect(registry(page, "@equipe")).toBeVisible();
  expect(await requests(page)).toEqual([
    "list_shadcn_registries", "add_shadcn_registry", searchOf("@equipe"),
  ]);
});

test("shadcn initializes a project and builds the registry that it publishes", async ({ page }) => {
  await page.evaluate(() => {
    window.shadcnProject.registry = {
      name: "studio", homepage: null, items: [{ name: "menu", kind: "ui" }], problems: ["Falta homepage"], built: false,
    };
  });
  await openRegistries(page);
  const own = page.getByRole("region", { name: "Registry deste projeto" });
  await expect(own.getByText("Falta homepage")).toBeVisible();
  await expect(button(own, "Gerar arquivos")).toBeDisabled();
  await expect(button(page, "Buscar")).toHaveCount(0);
  await page.evaluate(() => { window.shadcnProject.registry.problems = []; });
  await button(page, "Inicializar").click();
  await button(page, "Configuração").click();
  await expect(page.getByText(/@\/components\/ui · radix-nova/)).toBeVisible();
  await button(own, "Gerar arquivos").click();
  await expect(own.getByText(/Arquivos em public\/r/)).toBeVisible();
  expect(await requests(page)).toEqual([{ command: "init_shadcn_project" }, "build_shadcn_registry"]);
});

test("shadcn asks for the install consent of a project that has none, and sends what was shown", async ({ page }) => {
  await page.evaluate(() => { window.pendingInstall = { command: "pnpm add", revision: "i1" }; });
  await openRegistries(page);
  await expect(page.getByText(/A CLI usa pnpm add neste projeto/)).toBeVisible();
  await button(page, "Confiar e inicializar").click();
  await registry(page, "@shadcn").click();
  await expect(page.getByText("Nenhum item encontrado em @shadcn.")).toBeVisible();
  await page.evaluate(() => { window.shadcnPages = () => ({ total: 1, items: [{ id: "@shadcn/login-01", kind: "block", description: "" }] }); });
  await button(page, "Buscar").click();
  await page.getByLabel("Selecionar @shadcn/login-01").check();
  await button(page, "Revisar seleção (1)").click();
  const review = page.getByRole("region", { name: "Revisão da instalação" });
  await expect(review.getByText(/A CLI usa pnpm add neste projeto/)).toBeVisible();
  await button(review, "Confiar e instalar").click();
  await expect(review).toHaveCount(0);
  const sent = (await requests(page)).filter((request) => /init|add_shadcn/.test(request.command));
  expect(sent).toEqual([
    { command: "init_shadcn_project", confirmedInstall: "i1" },
    { command: "add_shadcn_items", items: ["@shadcn/login-01"], overwrite: false, revision: "r1", confirmedInstall: "i1" },
  ]);
});

test("each design system offers its own skills and MCP servers, always after a confirmation", async ({ page }) => {
  await page.evaluate(() => { window.localResources = { skills: [{ name: "shadcn", triggers: [] }] }; });
  await openRegistries(page);
  await button(page, "Skills e MCPs").click();
  const skill = page.getByRole("article", { name: "shadcn" }).first();
  await expect(skill).toContainText("Alerta de auditoria");
  await expect(page.getByRole("article", { name: "outra-skill" })).toHaveCount(0);
  await button(skill, "Instalar").click();
  expect(await requests(page)).toEqual([]);
  await button(skill, "Instalar skill").click();
  await expect(skill).toContainText("Instalada no projeto");
  await button(page, "Conectar com MCPs").click();
  await expect(page.getByRole("region", { name: "MCPs" }).getByText("Enviado à sessão")).toBeVisible();
  await button(page, "Verificar no agente").click();
  await expect(page.getByText(/Skill shadcn: encontrada/)).toBeVisible();
  await button(page, "Personalizar conjunto").click();
  const own = page.getByRole("region", { name: "Conjunto do perfil" });
  await own.getByLabel(/outra-skill/).check();
  await own.getByLabel(/^shadcn · MCP/).uncheck();
  await button(own, "Salvar conjunto").click();
  await expect(page.getByRole("article", { name: "outra-skill" })).toBeVisible();
  await expect(page.getByText("Nenhum MCP neste perfil.")).toBeVisible();
  // The session keeps the server that it already received.
  const mcps = page.getByRole("region", { name: "MCPs" });
  await expect(mcps.getByText(/Fora do conjunto do perfil/)).toBeVisible();
  await expect(button(mcps, "Desconectar agente")).toBeVisible();
  await button(own, "Voltar ao padrão").click();
  await expect(page.getByRole("article", { name: "outra-skill" })).toHaveCount(0);
  expect(await requests(page)).toEqual([
    { command: "install_design_skill", id: "shadcn" },
    { mode: "code", packages: ["shadcn@4.24.1"] },
    { command: "set_design_toolkit", choice: { skills: ["shadcn", "outra-skill"], servers: [] } },
    { command: "set_design_toolkit", choice: null },
  ]);
});

test("only shadcn profiles have registries, even before the project is configured for them", async ({ page }) => {
  const open = async (spec) => {
    await page.evaluate((spec) => {
      window.projectDocuments = {
        detectedShadcn: null,
        activeDesignSystemId: "minha-marca",
        designSystems: [{
          id: "minha-marca", name: "Minha marca", brandColor: "#007AFF", spec,
          packageScope: "@/components/ui", primitives: "base-ui", styling: "tailwind", isBuiltin: false,
          description: "", promptGuidelines: "", registryUrl: null, utilsImport: null, framework: "react",
          codeConnect: { version: "1.0", framework: "react", styling: "tailwind", entries: [] },
          referenceTokens: [], catalogComponents: [],
        }],
      };
    }, spec);
    await button(page, "Abrir projeto").click();
    await button(areas(page), "Code").click();
    await button(tools(page), "Componentes").click();
    await expect(button(page, "Templates")).toBeVisible();
  };
  await open("npm-package");
  await expect(button(page, "Registries")).toHaveCount(0);
  await expect(button(sections(page), "Templates")).toHaveAttribute("aria-pressed", "true");
  await page.reload();
  await open("shadcn-registry");
  await expect(button(page, "Registries")).toBeVisible();
});

test("follows a code change while the preview is isolated", async ({ page }) => {
  const catalog = await setupSelectProject(page);
  await withReactPreview(page, catalog, async (_button, _other, _lazy, selectPath) => {
    await startPreview(page);
    const trigger = isolatedDocument(page, "Select").getByRole("button");
    const readings = page.getByRole("region", { name: "Cores medidas no React" });
    await expect(readings).toContainText("#123456", { timeout: 12000 });
    const original = await readFile(selectPath, "utf8");
    await writeFile(selectPath, original.replace("#123456", "#654321"));
    await expect(trigger).toHaveCSS("background-color", "rgb(101, 67, 33)", { timeout: 12000 });
    await expect(readings).toContainText("#654321");
    await writeFile(selectPath, original);
    await expect(trigger).toHaveCSS("background-color", "rgb(18, 52, 86)", { timeout: 12000 });
    await expect(readings).toContainText("#123456");
  });
});

test("keeps clicks away from the app under the isolated preview, which the person can leave", async ({ page }) => {
  const catalog = await setupSelectProject(page);
  await withReactPreview(page, catalog, async () => {
    await startPreview(page);
    const app = page.frameLocator('iframe[title="Prévia real do app: Select"]');
    await expect(isolatedDocument(page, "Select").getByRole("button")).toBeAttached({ timeout: 12000 });
    const hitOverAppButton = () => app.getByRole("button", { name: "Other module" }).evaluate((el) => {
      const { left, top, width, height } = el.getBoundingClientRect();
      return document.elementFromPoint(left + width / 2, top + height / 2)?.id;
    });
    await expect.poll(hitOverAppButton).toBe("__figmify-inspector-host");

    await button(page, "Na página").click();
    await expect(app.locator("#__figmify-inspector-host iframe")).toHaveCount(0);
    await expect(page.getByText(/não está montado/)).toBeVisible();
    await expect.poll(hitOverAppButton).not.toBe("__figmify-inspector-host");

    await button(page, "Focar").click();
    await expect(page.getByText("Isolado via Vite")).toBeVisible();
  });
});

for (const { title, variant, mounted } of [
  { title: "reads an unwritten prop as the default that the link declares",
    variant: { defaultValue: "secondary" }, mounted: true },
  { title: "does not take an unwritten prop for a value that is not the declared default",
    variant: { defaultValue: "secondary", fixedValue: "default" }, mounted: false },
]) {
  test(title, async ({ page }) => {
    await setupColorProject(page);
    await page.evaluate(({ plan, variant }) => {
      window.workbenchPreviewPlan = plan;
      window.projectDocuments.codeConnect.entries[0].propMappings = [
        { figmaProp: "label", codeProp: "children", propType: "string", defaultValue: "Continuar" },
        { figmaProp: "variant", codeProp: "variant", propType: "enum", ...variant },
      ];
    }, { plan: samplePreviewPlan(), variant });
    await withReactPreview(page, sampleCatalog(), async () => {
      await startPreview(page);
      const app = page.frameLocator('iframe[title="Prévia real do app: Button"]');
      await expect(app.getByRole("button", { name: "Other module" })).toBeAttached({ timeout: 12000 });
      await app.locator("html").evaluate(() => window.renderDefaultButton());
      await expect(page.getByLabel("Instância React").locator("option:checked"))
        .toHaveText(mounted ? "Auto · 1/1" : "Auto · isolado", { timeout: 12000 });
    });
  });
}

test("gives an isolated vertical separator the height of the Figma layer", async ({ page }) => {
  await setupColorProject(page);
  const catalog = sampleCatalog();
  catalog.localComponents.push({ id: "repo-Separator", name: "Separator", filePath: "Separator.tsx",
    importPath: "@/Separator", exportType: "named", description: null, sourcePreview: "",
    props: [{ name: "orientation", propType: '"horizontal" | "vertical"', options: ["horizontal", "vertical"], required: false }] });
  await page.evaluate(({ catalog, plan }) => {
    window.workbenchPreviewPlan = plan;
    const project = window.projectDocuments;
    project.componentCatalog = catalog;
    Object.assign(project.documents[0].pages[0].children[0], { name: "Separator", width: 1, height: 48,
      variantProperties: { orientation: "vertical" } });
    Object.assign(project.codeConnect.entries[0], { figmaNamePattern: "Separator", componentName: "Separator",
      importPath: "@/Separator",
      propMappings: [{ figmaProp: "orientation", codeProp: "orientation", propType: "enum", defaultValue: "horizontal" }] });
  }, { catalog, plan: samplePreviewPlan() });
  await withReactPreview(page, catalog, async () => {
    await startPreview(page);
    const line = isolatedDocument(page, "Separator").getByRole("separator");
    await expect(line).toBeAttached({ timeout: 12000 });
    await expect.poll(() => line.evaluate((el) => [el.getBoundingClientRect().width, el.getBoundingClientRect().height]))
      .toEqual([1, 48]);
  });
});

test("reads the state a control is drawn in when the code leaves checked out", async ({ page }) => {
  await setupColorProject(page);
  const catalog = sampleCatalog();
  catalog.localComponents.push({ id: "repo-Checkbox", name: "Checkbox", filePath: "Checkbox.tsx",
    importPath: "@/Checkbox", exportType: "named", props: [], description: null, sourcePreview: "" });
  await page.evaluate(({ catalog, plan }) => {
    window.workbenchPreviewPlan = plan;
    const project = window.projectDocuments;
    project.componentCatalog = catalog;
    project.documents[0].pages[0].children[0].variantProperties = { checked: "false" };
    Object.assign(project.codeConnect.entries[0], { componentName: "Checkbox", importPath: "@/Checkbox",
      propMappings: [{ figmaProp: "checked", codeProp: "checked", propType: "boolean", defaultValue: "false" }] });
  }, { catalog, plan: samplePreviewPlan() });
  await withReactPreview(page, catalog, async () => {
    await startPreview(page);
    const app = page.frameLocator('iframe[title="Prévia real do app: Checkbox"]');
    const chosen = page.getByLabel("Instância React").locator("option:checked");
    await expect(page.getByText("Isolado via Vite")).toBeVisible({ timeout: 12000 });
    // As `<Checkbox defaultChecked />`: there is no `checked` prop, yet the control is on.
    await app.locator("html").evaluate(() => window.renderCheckbox(true));
    await expect(chosen).toHaveText("Auto · isolado");
    await app.locator("html").evaluate(() => window.renderCheckbox(false));
    await expect(chosen).toHaveText("Auto · 1/1");
  });
});

test("shows ambiguous exports, missing props, native scales and SVG contracts", async ({ page }) => {
  await page.evaluate(() => {
    window.mockGrounding = {
      components: [{
        name: "Button", match: { importPath: "@/button" }, matchedProps: ["Size"],
        unmatchedProps: ["State"], ambiguousWith: [{ importPath: "@/other" }], staleOverride: true,
      }],
      tokens: [{ name: "spacing/4", status: "framework-builtin", target: "p-4 / gap-4", ambiguousWith: [], ambiguousFrom: [] }],
      icons: [{ name: "search", matches: [{ source: "search.svg", color: "currentColor", import: "url" }] }],
    };
  });
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  await button(tools(page), "Code Connect").click();
  await button(page, "Sugerir vínculos").click();
  await expect(page.getByText("Props ausentes · State")).toBeVisible();
  await expect(page.getByText("Verifique também · @/other")).toBeVisible();
  await expect(page.getByText(/vínculo salvo aponta/)).toBeVisible();
  await page.getByText("Escalas e tokens (1)").click();
  await expect(page.getByText(/Nativo do Tailwind/)).toBeVisible();
  await page.getByText("Ícones (1)").click();
  await expect(page.getByText(/img não herda/)).toBeVisible();
});

test("react_theme_preview_is_transient", async ({ page }) => {
  await setupColorProject(page);
  const catalog = sampleCatalog();
  catalog.localComponents.push({ id: "repo-provider", name: "ThemeProvider", filePath: "Lazy.tsx",
    importPath: "@/Lazy", exportType: "named", props: [], description: null, sourcePreview: "" });
  await page.evaluate(({ catalog, plan }) => {
    window.workbenchPreviewPlan = plan;
    window.projectDocuments.componentCatalog = catalog;
    localStorage.setItem('figmify.previewContext.["/projects/Loja","shadcn"]', JSON.stringify({
      isolated: false, providers: [{ key: '["Lazy.tsx","ThemeProvider","named"]', props: '{"theme":"dark"}' }],
    }));
  }, { catalog, plan: samplePreviewPlan() });
  await withReactPreview(page, catalog, async (file) => {
    await startPreview(page);
    const original = await readFile(file, "utf8");
    const shared = page.frameLocator('iframe[title="Prévia real do app: Button"]');
    const primary = shared.locator("#primary");
    await expect(primary).toHaveCSS("background-color", "rgb(99, 102, 241)", { timeout: 12000 });
    await primary.evaluate(() => {
      history.pushState(null, "", "#loja");
      document.documentElement.classList.add("dark");
    });
    await button(areas(page), "Canvas & IR").click();
    await button(page, "Tema shadcn").first().click();
    const modal = page.getByRole("dialog", { name: "Tema shadcn/ui" });
    await expect(button(modal, "Canvas")).toHaveAttribute("aria-pressed", "true", { timeout: 2500 });
    await expect(modal.locator("iframe")).toHaveCount(0);
    await button(modal, "Claro").click();
    await button(modal, "Verde").click();
    const react = button(modal, "React do projeto");
    await react.click();
    const host = modal.frameLocator("iframe");
    const isolated = host.locator("#__figmify-inspector-host iframe").last().contentFrame();
    const real = isolated.locator("button");
    await expect(real).toHaveCSS("background-color", "rgb(22, 163, 74)", { timeout: 12000 });
    await expect(modal.locator("iframe")).toBeVisible();
    await expect(modal.getByRole("group", { name: "Amostra do Canvas" })).toHaveCount(0);
    await expect(real).toHaveCSS("height", "43px");
    await expect(real).toHaveCSS("border-radius", "8px");
    await expect(isolated.getByText("Outside the component")).toBeAttached();
    await expect(host.locator("#primary")).toHaveCSS("background-color", "rgb(99, 102, 241)");
    await expect(react).toBeFocused();
    await button(modal, "Escuro").click();
    await expect(real).toHaveCSS("background-color", "rgb(34, 197, 94)");
    await expect(isolated.locator("html")).toHaveClass(/dark/);
    await button(modal, "Atual").click();
    await expect(real).toHaveCSS("background-color", "rgb(250, 250, 250)");
    await button(modal, "Proposta").click();
    await button(modal, "Azul").click();
    await expect(real).toHaveCSS("background-color", "rgb(59, 130, 246)");
    expect(await readFile(file, "utf8")).toBe(original);
    await writeFile(file, original.replace("height: 43", "height: 47"));
    await expect(real).toHaveCSS("height", "47px", { timeout: 12000 });
    await expect(real).toHaveCSS("background-color", "rgb(59, 130, 246)");
    await expect(button(modal, "Azul")).toBeFocused();
    await page.keyboard.press("Escape");
    await button(modal, "Descartar ajustes").click();
    await expect(modal).toHaveCount(0);
    await button(areas(page), "Code").click();
    await expect(primary).toHaveCSS("background-color", "rgb(99, 102, 241)");
    expect(await primary.evaluate(() => [location.hash, document.documentElement.className])).toEqual(["#loja", "dark"]);
    expect(await page.evaluate(() => window.workbenchPreviewRequests.map((r) => r.command))).toEqual(["start_workbench_preview"]);
    expect(await page.evaluate(() => window.applyShadcnThemeRequests ?? [])).toEqual([]);
    expect(await readFile(file, "utf8")).toBe(original.replace("height: 43", "height: 47"));
  }, { themeButton: true });
});

test("theme preview checks the manifest and keeps Canvas available on missing exports", async ({ page }) => {
  await setupColorProject(page);
  const catalog = sampleCatalog();
  await page.evaluate((plan) => { window.workbenchPreviewPlan = plan; }, samplePreviewPlan());
  await withReactPreview(page, catalog, async () => {
    await button(page, "Abrir projeto").click();
    await button(page, "Tema shadcn").first().click();
    const modal = page.getByRole("dialog", { name: "Tema shadcn/ui" });
    await button(modal, "React do projeto").click({ timeout: 2500 });
    await modal.getByLabel("Componente do projeto").selectOption("repo-textlayer-3");
    await button(modal, "Iniciar prévia real").click();
    await button(page.getByRole("dialog", { name: /Iniciar prévia real/ }), "Confiar e iniciar").click();
    await expect(modal).toContainText("Prévia React indisponível");
    await expect(modal.getByLabel("Componente do projeto")).toBeFocused();
    await expect(modal.getByRole("group", { name: "Amostra do Canvas" })).toBeVisible();
    await modal.getByLabel("Componente do projeto").selectOption("repo-button-1");
    await expect(modal.frameLocator("iframe").locator("#__figmify-inspector-host iframe").last()
      .contentFrame().locator("button")).toHaveCSS("height", "43px", { timeout: 12000 });
    await page.evaluate(() => window.emitWorkspaceUpdate({ targetRepoPath: "/projects/Outro" }));
    await expect(modal).toHaveCount(0);
    await expect(page.locator("iframe")).toHaveCount(0);
  }, { themeButton: true });
});

async function openThemeReact(page) {
  await button(page, "Abrir projeto").click();
  await button(page, "Tema shadcn").first().click();
  const modal = page.getByRole("dialog", { name: "Tema shadcn/ui" });
  await button(modal, "React do projeto").click();
  await button(modal, "Iniciar prévia real").click();
  await button(page.getByRole("dialog", { name: /Iniciar prévia real/ }), "Confiar e iniciar").click();
  const frame = modal.locator("iframe");
  const doc = frame.contentFrame().locator("#__figmify-inspector-host iframe").last().contentFrame();
  await expect(frame).toBeVisible({ timeout: 12000 });
  return { modal, frame, doc };
}

for (const change of ["reindexed", "renamed"]) {
  test(`theme preview reads the refreshed manifest after an export is ${change}`, async ({ page }) => {
    await setupColorProject(page);
    const source = sampleCatalog().localComponents.find((item) => item.name === "Button");
    const catalog = { localComponents: [source, { ...source, name: "Badge", id: "repo-badge", filePath: "Badge.tsx" }] };
    await page.evaluate(({ plan, catalog }) => {
      window.workbenchPreviewPlan = plan;
      window.projectDocuments.componentCatalog = catalog;
    }, { plan: samplePreviewPlan(), catalog });
    await withReactPreview(page, catalog, async (_, other, _lazy, _select, updateManifest) => {
      const badge = join(dirname(other), "Badge.tsx");
      await writeFile(badge, 'import React from "react"; export function Badge() { return <span>Etiqueta</span>; }');
      await updateManifest(catalog.localComponents);
      const { modal, frame, doc } = await openThemeReact(page);
      const picker = modal.getByLabel("Componente do projeto");
      await expect(doc.locator("button")).toHaveText("Continuar");
      const app = await frame.elementHandle();
      const next = structuredClone(catalog);
      if (change === "reindexed") {
        await writeFile(join(dirname(other), "Card.tsx"), 'import React from "react"; export function Card() { return <article />; }');
        next.localComponents[0].id = "repo-button-2";
        next.localComponents.push({ ...source, name: "Card", id: "repo-card", filePath: "Card.tsx" });
      } else {
        next.localComponents[1].name = "Label";
        await writeFile(badge,
          'import React from "react"; export function Label() { return <label>Nova etiqueta</label>; }');
      }
      // Workbench refreshes its external manifest before the state request resolves.
      const gate = await holdAnswer(page, "workbench_preview_state");
      await page.evaluate((componentCatalog) => window.emitCatalogUpdate({ componentCatalog }), next);
      await gate.held();
      await updateManifest(next.localComponents);
      await gate.release();
      if (change === "reindexed") {
        await expect(picker).toHaveValue("repo-button-2");
        await expect(doc.locator("button")).toHaveText("Continuar");
      } else {
        await picker.selectOption("repo-badge");
        await expect(doc.locator("label")).toHaveText("Nova etiqueta");
      }
      await expect(frame).toBeVisible();
      expect(await app.evaluate((el) => el.isConnected)).toBe(true);
    }, { themeButton: true });
  });
}

test("the real theme preview shows the outline and shadow outside the button", async ({ page }) => {
  await setupColorProject(page);
  await page.evaluate((plan) => { window.workbenchPreviewPlan = plan; }, samplePreviewPlan());
  await withReactPreview(page, sampleCatalog(), async () => {
    const { modal, frame, doc } = await openThemeReact(page);
    await button(modal, "Claro").click();
    await button(modal, "Verde").click();
    await modal.getByRole("tab", { name: "Avançado" }).click();
    await modal.getByText("Tipografia e efeitos", { exact: true }).click();
    await modal.getByLabel("Sombras", { exact: true }).selectOption("3");
    await expect(doc.locator("button")).toHaveCSS("box-shadow", /6px 18px/);
    await expect(frame).toBeVisible();
    const stage = frame.locator("..");
    const { height } = await stage.boundingBox();
    // The unscaled TSX button is 43 px tall. Read its outer ring and the blur below that.
    const edges = async () => readPixels(page, (await stage.screenshot()).toString("base64"), [
      [0.5, 0.5 + 23 / height], [0.5, 0.5 + 29 / height],
    ]);
    const [outline, shadow] = await edges();
    expect(outline).toBe("22,163,74");
    expect(shadow).not.toBe("255,255,255");
    await modal.getByLabel("Sombras", { exact: true }).selectOption("0");
    await expect(doc.locator("button")).toHaveCSS("box-shadow", "none");
    await expect(frame).toBeVisible();
    expect(await edges()).toEqual([outline, "255,255,255"]);
  }, { themeButton: true });
});
