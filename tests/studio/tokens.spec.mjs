import { test, expect, origin, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const areas = (page) => page.getByRole("navigation", { name: "Áreas do projeto" });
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
  await expect(button(page.getByRole("navigation", { name: "Ferramentas de Code" }), "Tokens")).toHaveAttribute("aria-current", "page");

  // Advanced manual configuration starts hidden for a cleaner experience
  await expect(page.getByRole("region", { name: "Configuração avançada de tokens" })).toBeHidden();
  await button(page, "Avançado").click();
  const advanced = page.getByRole("region", { name: "Configuração avançada de tokens" });
  await expect(advanced).toBeVisible();
  await button(advanced, "Detectar no repositório").click();
  await expect(advanced.getByText(/Detecção local: 1 token\(s\) no repositório/)).toBeVisible();

  // Trigger agent ACP guided flow side-by-side inside Tokens
  await button(page, "Configurar com agente").click();
  const chat = page.getByRole("region", { name: "Chat de Code" });
  await expect(chat).toBeVisible();
  await expect(chat).toContainText("Configure tokens com o agente");
  await expect(chat).toContainText("Modo Tokens · Sugestão somente leitura");
  await expect(button(page.getByRole("navigation", { name: "Ferramentas de Code" }), "Tokens")).toHaveAttribute("aria-current", "page");
  await chat.getByRole("button", { name: "Enviar pedido" }).click();

  expect(await page.evaluate(() => window.prompts.at(-1))).toMatchObject({
    mode: "code",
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

  await button(areas(page), "Code").click();
  await button(page.getByRole("navigation", { name: "Ferramentas de Code" }), "Tokens").click();
  // Automatically focuses observed values when no formal Variables/Styles exist
  await expect(page.getByText("#0F172A")).toBeVisible();

  await button(page, "Analisar e sugerir").click();
  const chat = page.getByRole("region", { name: "Chat de Code" });
  await expect(chat).toContainText("Configure tokens com o agente");
  await chat.getByRole("button", { name: "Enviar pedido" }).click();

  const proposalBanner = page.getByRole("region", { name: "Proposta de tokens do agente" });
  await expect(proposalBanner).toContainText("Inferido das camadas");
  await expect(proposalBanner).toContainText("--foreground");
});
