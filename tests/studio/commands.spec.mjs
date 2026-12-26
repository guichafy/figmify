import { test, expect, origin, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (scope, name) => scope.getByRole("button", { name, exact: true });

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

test("command palette switches workspaces, filters accents and respects modal focus", async ({ page }) => {
  await page.keyboard.press("Control+k");
  const search = page.getByRole("combobox", { name: "Buscar comando" });
  await expect(search).toBeFocused();
  await search.fill("prototipo canvas");
  await search.press("Enter");
  await expect(button(page, "Protótipo")).toHaveAttribute("aria-current", "page");
  await button(page, "Paleta de comandos").click();
  await search.fill("navegador");
  await expect(page.getByRole("option").first()).toContainText("5");
  await search.press("Enter");
  await expect(button(page, "Navegador")).toHaveAttribute("aria-current", "page");
  await page.keyboard.press("Control+3");
  await expect(button(page, "Tokens")).toHaveAttribute("aria-current", "page");
  await page.keyboard.press("Meta+k");
  await search.fill("configurar");
  await search.press("Enter");
  const dialog = page.getByRole("dialog", { name: "Agente e contexto do projeto" });
  await expect(dialog).toBeVisible();
  await page.keyboard.press("Control+k");
  await expect(search).toBeHidden();
  await button(dialog, "Diagnóstico").click();
  await expect(dialog.getByText(/Ponte MCP ·/)).toContainText("leitura confirmada");
  await expect(dialog.getByText(/Pastas de busca/)).toContainText("/usr/local/bin");
  await dialog.getByRole("radio", { name: /Claude Code/ }).check();
  await expect(dialog.getByText(/Ponte MCP ·/)).toBeHidden();
  await button(dialog, "Diagnóstico").click();
  await expect(dialog.getByText(/Aprove o pacote npx/)).toBeVisible();
  expect(await page.evaluate(() => window.savedConfigs)).toHaveLength(0);
});

test("three-step prompt is opt-in and does not cross the two chat sessions", async ({ page }) => {
  await button(page, "Criar em três etapas").first().click();
  const input = page.getByRole("textbox", { name: "Pedido ao agente" });
  await input.fill("Crie uma tela para relatórios");
  await input.press("Enter");
  await expect.poll(() => page.evaluate(() => window.prompts[0]?.taskKind)).toBe("multi_pass");
  await button(page, "Code").click();
  await expect(button(page, "Remover etapas")).toHaveCount(0);
  await button(page, "Implementar em três etapas").first().click();
  await button(page, "Remover etapas").click();
  await input.press("Enter");
  await expect.poll(() => page.evaluate(() => window.prompts.at(-1)?.taskKind)).toBe("general");
});
