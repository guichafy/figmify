import { test, expect, origin, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const areas = (page) => page.getByRole("navigation", { name: "Áreas do projeto" });
const canvasTools = (page) => page.getByRole("navigation", { name: "Ferramentas de Canvas & IR" });
const codeTools = (page) => page.getByRole("navigation", { name: "Ferramentas de Code" });
const button = (scope, name) => scope.getByRole("button", { name, exact: true });

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.goto(origin);
});

test.afterEach(async ({ page }) => {
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

test("scans repository tokens, requests agent ACP suggestion side-by-side in Tokens, and applies mappings to the active DS", async ({ page }) => {
  await page.evaluate(() => {
    window.mockTokensBundle = {
      tokens: [
        {
          id: "var-primary",
          name: "Brand/Primary",
          cssVar: "--brand-primary",
          collection: "Semantic",
          tokenType: "color",
          value: "#4F46E5",
          sourceDoc: "DS.fig",
          sourceDocId: "doc-lib",
          collectionId: "10:1",
          rawValueType: "COLOR",
          sourceKind: "figma_variable",
          modeValues: { Light: "#4F46E5", Dark: "#818CF8" },
          aliasOf: "palette/indigo-600",
        },
        {
          id: "style-heading",
          name: "Heading/H1",
          cssVar: "--heading-h1",
          collection: "Estilos de texto",
          tokenType: "typography",
          value: '700 24px/32px "Inter"',
          sourceDoc: "DS.fig",
          sourceKind: "figma_style",
          modeValues: {},
        },
      ],
      observedTokens: [],
      dtcgJson: "{}",
      cssVariables: ":root {\n  --brand-primary: #4F46E5;\n}",
      tailwindTheme: "@theme {\n  --color-brand-primary: #4F46E5;\n}",
    };
    window.mockTokenProposal = {
      summary: "Mapeamento sugerido para shadcn/ui em src/index.css",
      format: "shadcn-css-vars",
      targetFiles: ["src/index.css"],
      cssPrefix: "--",
      modeStrategy: "class-dark",
      notes: "Usa :root e .dark no src/index.css",
      mappings: [
        {
          figmaTokenName: "Brand/Primary",
          figmaCollection: "Semantic",
          tokenType: "color",
          codeToken: "--primary",
          usageHint: "bg-primary",
          modeValues: { Light: "#4F46E5", Dark: "#818CF8" },
          action: "map_existing",
          reason: "Token --primary existente em src/index.css",
          inferredFromLayers: false,
        },
      ],
      plannedCodeChanges: ["Atualizar --primary em src/index.css"],
      warnings: [],
    };
  });
  await button(page, "Abrir projeto").click();

  // Open Design Systems dialog and jump directly to Tokens
  await page.getByTitle("Trocar Design System do projeto").click();
  await page.getByRole("button", { name: /Criar \/ Gerenciar Design Systems/ }).click();
  const dsDialog = page.getByRole("dialog", { name: "Design Systems" });
  await expect(dsDialog).toContainText("Tokens do Design System");
  await button(dsDialog, "Gerenciar tokens com o agente").click();
  await expect(dsDialog).toBeHidden();
  await expect(button(areas(page), "Canvas & IR")).toHaveAttribute("aria-current", "page");
  await expect(button(canvasTools(page), "Tokens")).toHaveAttribute("aria-current", "page");

  // Advanced manual configuration starts hidden for a cleaner experience
  await expect(page.getByRole("region", { name: "Configuração avançada de tokens" })).toBeHidden();
  await button(page, "Avançado").click();
  const advanced = page.getByRole("region", { name: "Configuração avançada de tokens" });
  await expect(advanced).toBeVisible();
  await button(advanced, "Detectar no repositório").click();
  await expect(advanced.getByText(/Detecção local: 1 token\(s\) no repositório/)).toBeVisible();

  // Trigger agent ACP guided flow side-by-side inside Canvas & IR -> Tokens
  await button(page, "Configurar com agente").click();
  const chat = page.getByRole("region", { name: "Chat do Canvas" });
  await expect(chat).toBeVisible();
  await expect(chat).toContainText("Canvas & IR · repositório somente para leitura");
  await expect(chat).toContainText("Configure tokens com o agente");
  await expect(chat).toContainText("Modo Tokens · Sugestão somente leitura");
  await expect(button(canvasTools(page), "Tokens")).toHaveAttribute("aria-current", "page");
  await chat.getByRole("button", { name: "Enviar pedido" }).click();

  expect(await page.evaluate(() => window.prompts.at(-1))).toMatchObject({
    mode: "design",
    taskKind: "tokens_suggest",
    attachFrameDocId: null,
  });

  // Proposal banner appears in TokensView while raw JSON stays hidden in chat
  const proposalBanner = page.getByRole("region", { name: "Proposta de tokens do agente" });
  await expect(proposalBanner).toBeVisible();
  await expect(proposalBanner).toContainText("Mapeamento sugerido para shadcn/ui em src/index.css");
  await expect(chat.getByRole("log")).not.toContainText('"inferredFromLayers"');

  // Apply proposal into active Design System
  await button(proposalBanner, "Aplicar ao Design System").click();
  await expect(proposalBanner).toBeHidden();

  const saved = await page.evaluate(() => window.tokenConfigRequests);
  expect(saved.at(-1)).toMatchObject({
    command: "update_ds_token_config",
    input: {
      tokenConfig: {
        format: "shadcn-css-vars",
        targetFiles: ["src/index.css"],
        modeStrategy: "class-dark",
      },
    },
  });
  await expect(page.getByText("Exportação (src/index.css)")).toBeVisible();
  await expect(page.getByText("--primary", { exact: true }).first()).toBeVisible();
});

test("supports observed-layer fallback when .fig has no Variables or Styles", async ({ page }) => {
  await page.evaluate(() => {
    window.mockTokensBundle = {
      tokens: [],
      observedTokens: [
        {
          kind: "color",
          value: "#0F172A",
          count: 9,
          roles: ["text"],
          sampleLayers: ["Title", "Subtitle"],
          suggestedCssVar: "--observed-text-1",
        },
      ],
      dtcgJson: "{}",
      cssVariables: ":root {\n}",
      tailwindTheme: "@theme {\n}",
    };
    window.mockTokenProposal = {
      summary: "Sugestões inferidas a partir das camadas observadas",
      format: "shadcn-css-vars",
      targetFiles: ["src/index.css"],
      cssPrefix: "--",
      modeStrategy: "class-dark",
      mappings: [
        {
          figmaTokenName: "color/observed-text-1",
          tokenType: "color",
          codeToken: "--foreground",
          usageHint: "text-foreground",
          modeValues: { Light: "#0F172A" },
          action: "map_existing",
          reason: "Cor predominante nos títulos",
          inferredFromLayers: true,
        },
      ],
      plannedCodeChanges: [],
      warnings: ["Sem Figma Variables no arquivo; sugestões inferidas das camadas."],
    };
  });
  await button(page, "Abrir projeto").click();

  await expect(button(codeTools(page), "Tokens")).toHaveCount(0);
  await button(canvasTools(page), "Tokens").click();
  // Automatically focuses observed values when no formal Variables/Styles exist
  await expect(page.getByText("#0F172A")).toBeVisible();

  await button(page, "Analisar e sugerir").click();
  const chat = page.getByRole("region", { name: "Chat do Canvas" });
  await expect(chat).toContainText("Configure tokens com o agente");
  await chat.getByRole("button", { name: "Enviar pedido" }).click();

  const proposalBanner = page.getByRole("region", { name: "Proposta de tokens do agente" });
  await expect(proposalBanner).toContainText("Inferido das camadas");
  await expect(proposalBanner).toContainText("--foreground");
});

test("edits Figma variables live by mode with alias warning, Undo/Redo, and explicit code sync banner", async ({ page }) => {
  await page.evaluate(() => {
    window.mockTokensBundle = {
      tokens: [
        {
          id: "var-primary",
          name: "Brand/Primary",
          cssVar: "--brand-primary",
          collection: "Theme",
          collectionId: "10:1",
          tokenType: "color",
          rawValueType: "COLOR",
          value: "#4F46E5",
          sourceDoc: "Biblioteca.ds.fig",
          sourceDocId: "doc-lib",
          sourceKind: "figma_variable",
          modeValues: { Light: "#4F46E5", Dark: "#818CF8" },
          aliasOf: "palette/indigo-600",
        },
        {
          id: "var-radius",
          name: "radius/control",
          cssVar: "--radius-control",
          collection: "Style",
          collectionId: "10:2",
          tokenType: "dimension",
          rawValueType: "FLOAT",
          value: "8px",
          sourceDoc: "Biblioteca.ds.fig",
          sourceDocId: "doc-lib",
          sourceKind: "figma_variable",
          modeValues: { Vega: "8px", Lyra: "0px" },
        },
        {
          id: "var-compact",
          name: "feature/compact",
          cssVar: "--feature-compact",
          collection: "Style",
          collectionId: "10:2",
          tokenType: "boolean",
          rawValueType: "BOOLEAN",
          value: "false",
          sourceDoc: "Biblioteca.ds.fig",
          sourceDocId: "doc-lib",
          sourceKind: "figma_variable",
          modeValues: {},
        },
        {
          id: "style-heading",
          name: "Heading/H1",
          cssVar: "--heading-h1",
          collection: "Estilos de texto",
          tokenType: "typography",
          value: '700 24px/32px "Inter"',
          sourceDoc: "Biblioteca.ds.fig",
          sourceDocId: "doc-lib",
          sourceKind: "figma_style",
          modeValues: {},
        },
      ],
      observedTokens: [],
      dtcgJson: "{}",
      cssVariables: ":root {\n  --brand-primary: #4F46E5;\n}",
      tailwindTheme: "@theme {\n  --brand-primary: #4F46E5;\n}",
      shadcnCss: ":root {\n  --brand-primary: #4F46E5;\n}",
    };
  });

  await button(page, "Abrir projeto").click();
  await button(canvasTools(page), "Tokens").click();

  // Style tokens cannot have their .fig value edited directly; variables can.
  await expect(page.getByRole("button", { name: "Editar valor de Heading/H1" })).toHaveCount(0);

  // 1. Edit aliased COLOR variable in Light mode -> shows alias conversion warning, updates live
  await page.getByRole("button", { name: "Editar valor de Brand/Primary" }).click();
  await expect(page.getByText(/Alias de palette\/indigo-600 — salvar converte em valor direto/)).toBeVisible();
  const colorInput = page.getByLabel("Valor de Brand/Primary");
  await colorInput.fill("invalido");
  await button(page, "Aplicar").click();
  await expect(page.getByRole("alert")).toContainText("cor hexadecimal válida");

  await colorInput.fill("#22c55e");
  await button(page, "Aplicar").click();

  expect(await page.evaluate(() => window.editorRequests.at(-1))).toMatchObject({
    docId: "doc-lib",
    ops: [
      {
        op: "update_document_variables",
        createMissing: false,
        updates: [
          {
            collectionName: "10:1",
            variableName: "Brand/Primary",
            valueType: "COLOR",
            modeValues: { Light: "#22C55E" },
          },
        ],
      },
    ],
  });
  await expect(page.getByText("#22C55E").first()).toBeVisible();
  await expect(page.locator("pre")).toContainText("--brand-primary: #22C55E;");

  // Pending code sync banner appears without writing to disk silently
  const syncBanner = page.getByRole("status").filter({ hasText: "Tokens alterados no Figma" });
  await expect(syncBanner).toBeVisible();

  // 2. Edit FLOAT and BOOLEAN variables
  await page.getByRole("button", { name: "Editar valor de radius/control" }).click();
  await page.getByLabel("Valor de radius/control").fill("14px");
  await button(page, "Aplicar").click();
  expect(await page.evaluate(() => window.editorRequests.at(-1))).toMatchObject({
    docId: "doc-lib",
    ops: [{ op: "update_document_variables", updates: [{ variableName: "radius/control", valueType: "FLOAT", modeValues: { Vega: 14 } }] }],
  });

  await page.getByRole("button", { name: "Editar valor de feature/compact" }).click();
  const boolToggle = page.getByRole("switch", { name: "Valor de feature/compact" });
  await expect(boolToggle).toHaveAttribute("aria-checked", "false");
  await boolToggle.click();
  await expect(boolToggle).toHaveAttribute("aria-checked", "true");
  await button(page, "Aplicar").click();
  expect(await page.evaluate(() => window.editorRequests.at(-1))).toMatchObject({
    docId: "doc-lib",
    ops: [{ op: "update_document_variables", updates: [{ variableName: "feature/compact", valueType: "BOOLEAN", modeValues: { default: true } }] }],
  });

  // 3. Undo & Redo directly from Tokens header
  await page.getByRole("button", { name: "Desfazer alteração de token" }).click();
  expect(await page.evaluate(() => window.undoRedoRequests.at(-1))).toEqual({ command: "undo_document_edit", docId: "doc-lib" });
  await page.getByRole("button", { name: "Refazer alteração de token" }).click();
  expect(await page.evaluate(() => window.undoRedoRequests.at(-1))).toEqual({ command: "redo_document_edit", docId: "doc-lib" });

  // 4. Explicit export clears the pending code sync banner
  await syncBanner.getByRole("button", { name: /^Exportar/ }).click();
  await expect(syncBanner).toHaveCount(0);
  expect(await page.evaluate(() => window.writtenGeneratedFiles.at(-1)?.content)).toContain("--brand-primary: #22C55E;");
});

test("editing a calculated color loads the current mode and submits IDs for Mix", async ({ page }) => {
  await page.evaluate(() => {
    const variables = ["Fundo", "Texto", "Borda"].map((name, i) => ({
      id: "1:" + (10 + i), docId: "doc-lib", name, valueType: "COLOR", collectionId: "1:1", collectionName: "Tema",
      value: i === 0 ? "#000000" : "#FFFFFF", modeValues: { "1:2": i === 0 ? "#000000" : "#FFFFFF", "1:3": "#FFFFFF" },
      colorFormulas: i === 2 ? { "1:2": { kind: "alpha", base: "1:11", percent: 75 } } : {},
    }));
    window.projectDocuments = { documents: [{
      id: "doc-lib", name: "Biblioteca.ds.fig", role: "design_system", filePath: null, pages: [], images: {}, components: [], nodeCount: 0, variables,
      variableCollections: [{ id: "1:1", name: "Tema", defaultModeId: "1:2", modes: [{ name: "Light", modeId: "1:2" }, { name: "Dark", modeId: "1:3" }] }],
    }] };
    window.mockTokensBundle = {
      tokens: variables.map((v) => ({
        id: v.id, name: v.name, cssVar: "--" + v.name.toLowerCase(), collection: v.collectionName,
        collectionId: v.collectionId, tokenType: "color", rawValueType: v.valueType, value: v.value, sourceDoc: "Biblioteca.ds.fig",
        sourceDocId: v.docId, sourceKind: "figma_variable", modeValues: { Light: v.value, Dark: "#FFFFFF" },
      })),
      observedTokens: [], dtcgJson: "{}", cssVariables: "", tailwindTheme: "", shadcnCss: "",
    };
  });
  await button(page, "Abrir projeto").click();
  await button(canvasTools(page), "Tokens").click();
  await button(page, "Editar valor de Borda").click();
  const kind = page.getByLabel("Tipo de cor");
  await expect(kind).toHaveValue("alpha");
  await expect(page.getByLabel("Cor de origem")).toHaveValue("1:11");
  await expect(page.getByRole("spinbutton", { name: /Opacidade/ })).toHaveValue("75");
  await page.getByLabel("Modo de Borda").selectOption("Dark");
  await expect(kind).toHaveValue("fixed");
  await kind.selectOption("mix");
  await page.getByRole("spinbutton", { name: /Segunda cor/ }).fill("30");
  await button(page, "Aplicar").click();
  await expect.poll(() => page.evaluate(() => window.editorRequests.at(-1)?.ops[0].updates[0])).toMatchObject({
    collectionName: "1:1", variableName: "Borda", valueType: "COLOR",
    modeValues: { Dark: { formula: { kind: "mix", base: "1:10", other: "1:11", percent: 30 } } },
  });
  await button(page, "Editar valor de Borda").click();
  await page.getByLabel("Modo de Borda").selectOption("Dark");
  await expect(kind).toHaveValue("mix");
  await expect(page.getByRole("spinbutton", { name: /Segunda cor/ })).toHaveValue("30");
  await page.getByLabel("Modo de Borda").selectOption("Light");
  await expect(kind).toHaveValue("alpha");
  expect(await page.pageErrors()).toEqual([]);
});

test("starts with the tokens of the screens, links the suggested names at once and exports only what is used", async ({ page }) => {
  await page.evaluate(() => {
    const token = (name, value, inUse) => ({
      id: name, name, cssVar: `--${name.toLowerCase().replace(/[^a-z0-9]+/g, "-")}`, collection: "Tokens", tokenType: "color",
      value, sourceDoc: "Template.fig", sourceDocId: "doc-1", rawValueType: "COLOR", sourceKind: "figma_variable", modeValues: {}, inUse,
    });
    window.mockTokensBundle = {
      tokens: [
        token("Gray/50", "#FAFAFA", false),
        token("Gray/900", "#111111", false),
        token("Surface/surface-default", "#FFFFFF", true),
        token("Text/Title", "#1C1917", true),
        token("Text/Subtitle", "#78716C", false),
      ],
      observedTokens: [], dtcgJson: "{}", cssVariables: "", tailwindTheme: "", shadcnCss: ":root { /* used */ }",
    };
    window.mockEveryToken = { shadcnCss: ":root { /* everything */ }" };
  });
  await button(page, "Abrir projeto").click();
  await button(canvasTools(page), "Tokens").click();

  // What no screen uses is one click away, and the total is always there.
  await expect(button(page, "Em uso (2)")).toHaveAttribute("aria-pressed", "true");
  await expect(button(page, "Todos (5)")).toBeVisible();
  const table = page.getByRole("table");
  await expect(table.getByRole("row")).toHaveCount(3);
  await page.getByRole("searchbox", { name: "Filtrar tokens" }).fill("gray");
  await button(page, "Buscar em todos os 5").click();
  await expect(table).toContainText("Gray/900");
  await page.getByRole("searchbox", { name: "Filtrar tokens" }).fill("");

  const suggested = page.getByRole("region", { name: "Vínculos sugeridos" });
  await expect(suggested).toContainText("3 vínculos com o shadcn/ui");
  await button(suggested, "Revisar").click();
  await suggested.getByRole("checkbox", { name: /Text\/Subtitle/ }).uncheck();
  await button(suggested, "Aceitar 2").click();
  await expect(suggested).toBeHidden();
  const mappings = await page.evaluate(() => window.tokenConfigRequests.at(-1).input.tokenConfig.mappings);
  expect(mappings.map((entry) => [entry.figmaTokenName, entry.codeToken])).toEqual([
    ["Surface/surface-default", "--background"],
    ["Text/Title", "--foreground"],
  ]);
  await expect(button(page, "Mapeados (2)")).toBeVisible();

  const code = page.locator("pre");
  await expect(code).toContainText("used");
  await page.getByRole("checkbox", { name: "Incluir os tokens que nenhuma tela usa" }).check();
  await expect(code).toContainText("everything");
  await button(page, "Exportar").click();
  expect(await page.evaluate(() => window.writtenGeneratedFiles.at(-1)?.content)).toContain("everything");
});

test("a token request without an answer continues as the same task and its short proposal is completed", async ({ page }) => {
  await page.evaluate(() => {
    // Reading the project for tokens does not need the live MCP, neither to ask nor to continue.
    window.mcpDown = true;
    window.emptyResponses = 1;
    window.agentThinking = new Promise((resolve) => { window.finishThinking = resolve; });
    const token = (figmaTokenName, codeToken) => ({
      figmaTokenName, codeToken, figmaCollection: "Theme", tokenType: "color", differs: false,
      modeValues: { Light: "#FFFFFF" }, usageHint: null, inferredFromLayers: false,
    });
    window.mockTokenBaseline = {
      format: "tailwind-v4", targetFiles: ["src/index.css"],
      tokens: [token("color/background", "--color-background"), token("color/success", null)],
    };
    window.mockTokenProposal = {
      summary: "Só falta o verde", modeStrategy: "class-dark",
      mappings: [{ figmaTokenName: "color/success", codeToken: "--color-success", action: "create_in_code" }],
    };
  });
  await button(page, "Abrir projeto").click();
  await button(canvasTools(page), "Tokens").click();
  await button(page, "Analisar e sugerir").click();
  const chat = page.getByRole("region", { name: "Chat do Canvas" });
  await chat.getByRole("button", { name: "Enviar pedido" }).click();

  // The wait says what is going on, for how long, and at which level of reasoning.
  await expect(chat.getByRole("status").filter({ hasText: "Pensando…" })).toBeVisible();
  await expect(chat.getByTitle("Tempo desde o envio")).toHaveText(/^\d+ s$/);
  await expect(chat.getByTitle("Configurar agente")).toContainText("· Médio");
  await page.evaluate(() => { window.agentThinking = null; window.finishThinking(); });

  await expect(chat.getByRole("alert")).toContainText("O modelo encerrou o pedido sem escrever uma resposta.");
  await expect(chat).not.toContainText("ACP protocol error");
  await expect(chat.getByTitle("Tempo desde o envio")).toHaveCount(0);
  await button(chat, "Continuar").click();
  expect(await page.evaluate(() => window.prompts.map((prompt) => prompt.taskKind))).toEqual(["tokens_suggest", "tokens_suggest"]);

  const banner = page.getByRole("region", { name: "Proposta de tokens do agente" });
  await expect(banner).toContainText("Só falta o verde");
  await expect(banner).toContainText("--color-success");
  await expect(banner).toContainText("--color-background");
  // Only the last turn can go on, and the first one can still be edited as the same task.
  await expect(button(chat, "Continuar")).toHaveCount(0);
  await button(chat, "Editar pedido").click();
  await expect(chat).toContainText("Modo Tokens · Sugestão somente leitura");
});
