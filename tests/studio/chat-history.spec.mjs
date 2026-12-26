import { test, expect, origin, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (container, name) => container.getByRole("button", { name, exact: true });
const areas = (page) => page.getByRole("navigation", { name: "Áreas do projeto" });
const prompt = (page) => page.getByRole("textbox", { name: "Pedido ao agente" });

test.beforeEach(async ({ page }) => {
  await serveApp(page);
  await page.addInitScript(installTauri);
  await page.goto(origin);
});

test.afterEach(async ({ page }) => {
  expect(await page.pageErrors()).toEqual([]);
  expect(await page.evaluate(() => window.unexpectedCommands)).toEqual([]);
});

test("separates Canvas & IR and Code chat histories, supports rename/delete, and injects summary on reopen", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await expect(button(areas(page), "Canvas & IR")).toHaveAttribute("aria-current", "page");

  const canvasChat = page.getByRole("region", { name: "Chat do Canvas" });
  const canvasLog = canvasChat.getByRole("log");

  // 1. Create two separate chats in Canvas & IR.
  await prompt(page).fill("Crie uma tela de login");
  await prompt(page).press("Enter");
  await expect(canvasLog).toContainText("Resposta de design");

  await button(canvasChat, "Novo chat").click();
  await expect(canvasLog).not.toContainText("Resposta de design");
  await expect(canvasLog).toContainText("Conversas recentes (Canvas & IR)");

  await prompt(page).fill("Crie uma tela de checkout");
  await prompt(page).press("Enter");
  await expect(canvasLog).toContainText("Resposta de design");

  // 2. Switch to Code and create a Code chat.
  await areas(page).getByRole("button", { name: /^Code/ }).click();
  const codeChat = page.getByRole("region", { name: "Chat de Code" });
  const codeLog = codeChat.getByRole("log");
  await prompt(page).fill("Implemente o botão principal");
  await prompt(page).press("Enter");
  await expect(codeLog).toContainText("Resposta de code");

  // 3. Verify Code history contains ONLY Code chats.
  await codeChat.getByTitle("Histórico de chats de Code").click();
  await expect(codeChat.getByRole("heading", { name: /Histórico · Code/ })).toBeVisible();
  const codeList = codeChat.getByRole("list", { name: "Conversas salvas em Code" });
  await expect(codeList).toContainText("Implemente o botão principal");
  await expect(codeList).not.toContainText("Crie uma tela de login");
  await expect(codeList).not.toContainText("Crie uma tela de checkout");
  await codeChat.getByRole("button", { name: "Voltar à conversa" }).click();

  // 4. Switch back to Canvas & IR and verify ONLY Canvas chats appear in its history.
  await areas(page).getByRole("button", { name: /^Canvas & IR/ }).click();
  await canvasChat.getByTitle("Histórico de chats de Canvas & IR").click();
  await expect(canvasChat.getByRole("heading", { name: /Histórico · Canvas & IR/ })).toBeVisible();
  const canvasList = canvasChat.getByRole("list", { name: "Conversas salvas em Canvas & IR" });
  await expect(canvasList).toContainText("Crie uma tela de login");
  await expect(canvasList).toContainText("Crie uma tela de checkout");
  await expect(canvasList).not.toContainText("Implemente o botão principal");

  // 5. Search inside Canvas history.
  const search = canvasChat.getByRole("searchbox", { name: "Buscar chats de Canvas & IR" });
  await search.fill("login");
  await expect(canvasList).toContainText("Crie uma tela de login");
  await expect(canvasList).not.toContainText("Crie uma tela de checkout");
  await search.press("Escape");
  await expect(search).toHaveValue("");

  // 6. Rename the login chat and verify title updates.
  await canvasChat.getByRole("button", { name: "Renomear Crie uma tela de login" }).click();
  const renameInput = canvasChat.getByRole("textbox", { name: "Novo título da conversa" });
  await renameInput.fill("Fluxo de Login v1");
  await button(canvasChat, "Salvar").click();
  await expect(canvasList).toContainText("Fluxo de Login v1");

  // 7. Open the renamed Canvas chat from history -> shows reopened notice and injects historyContext on first follow-up.
  await canvasList.getByRole("button", { name: /^Fluxo de Login v1/ }).click();
  await expect(canvasLog).toContainText("Crie uma tela de login");
  await expect(canvasChat.getByRole("status")).toContainText("Conversa recuperada do histórico");
  await expect(canvasChat.getByTitle("Histórico de chats de Canvas & IR")).toContainText("Fluxo de Login v1");

  await prompt(page).fill("Adicione botão de recuperar senha");
  await prompt(page).press("Enter");
  await expect(canvasLog.getByText("Resposta de design")).toHaveCount(2);
  const continuedPrompt = await page.evaluate(() => window.prompts.at(-1));
  expect(continuedPrompt.mode).toBe("design");
  expect(continuedPrompt.historyContext).toContain("Crie uma tela de login");
  expect(continuedPrompt.historyContext).toContain("Resposta de design");

  // Second follow-up in the now-live session must NOT re-inject historyContext.
  await prompt(page).fill("Ajuste o espaçamento do formulário");
  await prompt(page).press("Enter");
  await expect(canvasLog.getByText("Resposta de design")).toHaveCount(3);
  expect(await page.evaluate(() => window.prompts.at(-1).historyContext)).toBeNull();

  // 8. Delete with inline cancel and then confirm.
  await canvasChat.getByTitle("Histórico de chats de Canvas & IR").click();
  await canvasChat.getByRole("button", { name: "Excluir Fluxo de Login v1" }).click();
  await expect(canvasChat.getByText("Excluir esta conversa?")).toBeVisible();
  await button(canvasChat, "Cancelar").click();
  await expect(canvasList).toContainText("Fluxo de Login v1");

  await canvasChat.getByRole("button", { name: "Excluir Fluxo de Login v1" }).click();
  await button(canvasChat, "Confirmar").click();
  await expect(canvasList).not.toContainText("Fluxo de Login v1");
  await expect(canvasList).toContainText("Crie uma tela de checkout");
});

test("shows persisted recent chats on welcome screen per area and locks switching while busy", async ({ page }) => {
  await page.evaluate(() => {
    window.seedChatHistory([
      {
        id: "seed-design-1",
        mode: "design",
        title: "Landing de Natal",
        createdAt: "2026-12-24T01:00:00.000Z",
        updatedAt: "2026-12-24T01:10:00.000Z",
        taskKind: null,
        turns: [
          {
            id: "t-d1",
            mode: "design",
            request: "Crie uma landing de Natal",
            target: { docId: "doc-1", nodeId: "1:1", name: "Landing / Natal" },
            mock: false,
            response: "Landing criada no Canvas.",
            tools: [],
            files: [],
            plan: [],
          },
        ],
      },
      {
        id: "seed-code-1",
        mode: "code",
        title: "Configurar tokens do DS",
        createdAt: "2026-12-24T01:20:00.000Z",
        updatedAt: "2026-12-24T01:25:00.000Z",
        taskKind: "tokens_configure",
        turns: [
          {
            id: "t-c1",
            mode: "code",
            request: "Configure os tokens no repositório",
            target: null,
            mock: false,
            response: "Tokens configurados em src/index.css.",
            tools: [],
            files: ["src/index.css"],
            plan: [],
          },
        ],
      },
    ]);
  });

  await button(page, "Abrir projeto").click();
  const canvasChat = page.getByRole("region", { name: "Chat do Canvas" });
  await expect(canvasChat).toContainText("Conversas recentes (Canvas & IR)");
  await expect(canvasChat).toContainText("Landing de Natal");
  await expect(canvasChat).not.toContainText("Configurar tokens do DS");

  // Open recent Canvas chat in 1 click from welcome screen.
  await canvasChat.getByRole("button", { name: /Landing de Natal/ }).click();
  await expect(canvasChat.getByRole("log")).toContainText("Landing criada no Canvas.");

  // Switch to Code and verify ONLY Code persisted chat is shown (with Tokens badge in history).
  await button(areas(page), "Code").click();
  const codeChat = page.getByRole("region", { name: "Chat de Code" });
  await expect(codeChat).toContainText("Conversas recentes (Code)");
  await expect(codeChat).toContainText("Configurar tokens do DS");
  await expect(codeChat).not.toContainText("Landing de Natal");

  await codeChat.getByTitle("Histórico de chats de Code").click();
  await expect(codeChat.getByText("Tokens", { exact: true })).toBeVisible();
  await codeChat.getByRole("button", { name: /^Configurar tokens do DS/ }).click();
  await expect(codeChat.getByRole("log")).toContainText("Tokens configurados em src/index.css.");

  // While Code agent is busy on a permission request, Novo chat stays disabled.
  await page.evaluate(() => {
    window.permissionRequests = [{ title: "Editar src/index.css?" }];
  });
  await prompt(page).fill("Revise os modos dark");
  await prompt(page).press("Enter");
  await expect(button(page, "Permitir uma vez")).toBeVisible();
  await expect(button(codeChat, "Novo chat")).toBeDisabled();
  await button(page, "Permitir uma vez").click();
  await expect(codeChat.getByRole("log")).toContainText("Resposta de code");
  await expect(button(codeChat, "Novo chat")).toBeEnabled();
});

test("keeps agent tools in one row and restores the draft after inspecting a session", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  for (const area of ["Canvas & IR", "Code"]) {
    await button(areas(page), area).click();
    const chat = page.getByRole("region", { name: area === "Code" ? "Chat de Code" : "Chat do Canvas" });
    const history = chat.getByTitle(`Histórico de chats de ${area}`);
    const session = button(chat, "Sessão ACP");
    const header = await history.boundingBox();
    for (const control of [session, button(chat, "Novo chat"), button(chat, "Eventos ACP"), chat.getByTitle(/^Skills do projeto/)]) {
      await expect(control).toBeInViewport({ ratio: 1 });
      const bounds = await control.boundingBox();
      expect(bounds.y + bounds.height / 2).toBeCloseTo(header.y + header.height / 2);
    }
    await prompt(page).fill(`Rascunho de ${area}`);
    await session.click();
    await expect(chat.getByRole("heading", { name: "Sessão ACP" })).toBeVisible();
    await button(chat, "Eventos ACP").click();
    await expect(chat.getByRole("heading", { name: "Eventos ACP" })).toBeVisible();
    await history.click();
    await expect(chat.getByRole("heading", { name: /Histórico/ })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(prompt(page)).toBeFocused();
    await expect(prompt(page)).toHaveValue(`Rascunho de ${area}`);
  }
});

test("places Code chat on the left and bounds resizing without moving the navigation", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  const chat = page.getByRole("complementary", { name: "Assistente de implementação" });
  const nav = page.getByRole("navigation", { name: "Ferramentas de Code" });
  const before = await chat.boundingBox();
  expect(before.x).toBe(0);
  const divider = page.getByRole("separator", { name: "Largura do agente" });
  if (page.viewportSize().width === 1100) {
    await expect(divider).toHaveCount(0);
    expect(before.width).toBe(350);
  } else {
    const bounds = await divider.boundingBox();
    await page.mouse.move(bounds.x + 4, bounds.y + 20);
    await page.mouse.down();
    await page.mouse.move(850, bounds.y + 20);
    await page.mouse.up();
    await expect(divider).toHaveAttribute("aria-valuenow", "600");
    await divider.press("Home");
    await expect(divider).toHaveAttribute("aria-valuenow", "350");
    await divider.press("ArrowRight");
    await expect(divider).toHaveAttribute("aria-valuenow", "366");
    await divider.press("Enter");
    expect((await chat.boundingBox()).width).toBe(before.width);
  }
  const tabs = await nav.boundingBox();
  await button(nav, "Componentes").click();
  await expect(chat).toBeHidden();
  expect(await nav.boundingBox()).toEqual(tabs);
});

test("restores the reading position when returning from history", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  await button(areas(page), "Code").click();
  const chat = page.getByRole("region", { name: "Chat de Code" });
  const log = chat.getByRole("log");
  await prompt(page).fill("Revise estas linhas\n" + "Trecho do componente\n".repeat(70));
  await prompt(page).press("Enter");
  await expect(log).toContainText("Resposta de code");
  await log.evaluate((el) => new Promise((resolve) => {
    el.addEventListener("scroll", () => resolve(), { once: true });
    el.scrollTop = 130;
  }));
  await chat.getByTitle("Histórico de chats de Code").click();
  await expect(chat.getByRole("searchbox")).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(log).toHaveJSProperty("scrollTop", 130);
});

test("unifies Canvas left sidebar with Chat, Layers, Assets and keeps one chat per area across Canvas Tokens", async ({ page }) => {
  await button(page, "Abrir projeto").click();

  const canvasSidebar = page.getByRole("complementary", { name: /Arquivos Figma/ });
  const tablist = canvasSidebar.getByRole("tablist", { name: "Painel esquerdo" });
  await expect(tablist.getByRole("tab")).toHaveText(["Chat", "Layers", "Assets"]);
  await expect(tablist.getByRole("tab", { name: "Chat" })).toHaveAttribute("aria-selected", "true");

  // Adaptive width: Chat >= 350px, Layers/Assets compact (280px)
  const chatWidth = (await canvasSidebar.boundingBox()).width;
  expect(chatWidth).toBeGreaterThanOrEqual(350);
  await prompt(page).fill("Rascunho preservado no Canvas");
  await tablist.getByRole("tab", { name: /Layers/ }).click();
  const layersWidth = (await canvasSidebar.boundingBox()).width;
  expect(layersWidth).toBeLessThan(chatWidth);
  await tablist.getByRole("tab", { name: "Chat" }).click();
  await expect(prompt(page)).toHaveValue("Rascunho preservado no Canvas");

  // Tokens belongs to Canvas & IR, so it shows that area's chat, with the same draft.
  await button(areas(page), "Code").click();
  await prompt(page).fill("Rascunho vivo de Code");
  await button(areas(page), "Canvas & IR").click();
  const canvasTools = page.getByRole("navigation", { name: "Ferramentas de Canvas & IR" });
  await button(canvasTools, "Tokens").click();
  await button(page, "Configurar com agente").click();
  const canvasChat = page.getByRole("region", { name: "Chat do Canvas" });
  await expect(canvasChat).toBeVisible();
  await expect(page.getByRole("region", { name: "Chat de Code" })).toBeHidden();
  await expect(tablist).toBeHidden();
  await expect(prompt(page)).toHaveValue(/Analise os tokens/);
  await prompt(page).press("Enter");
  await expect(canvasChat.getByRole("log")).toContainText("Resposta de design");
  expect(await page.evaluate(() => window.prompts.at(-1))).toMatchObject({ mode: "design", taskKind: "tokens_suggest" });

  await button(canvasTools, "Canvas").click();
  await expect(canvasChat.getByRole("log")).toContainText("Analise os tokens");

  await button(areas(page), "Code").click();
  const codeChat = page.getByRole("region", { name: "Chat de Code" });
  await expect(prompt(page)).toHaveValue("Rascunho vivo de Code");
  await expect(codeChat.getByRole("log")).not.toContainText("Analise os tokens");

  // Writing to the repository stays in Code, which is handed the request.
  await areas(page).getByRole("button", { name: /^Canvas & IR/ }).click();
  await button(canvasTools, "Tokens").click();
  await canvasChat.getByTitle("Sugestões de pedido").click();
  await canvasChat.getByRole("button", { name: "Configurar tokens no repositório (em Code)" }).click();
  await expect(button(areas(page), "Code")).toHaveAttribute("aria-current", "page");
  await expect(prompt(page)).toHaveValue(/Configure os tokens do Figma/);
  await expect(codeChat).toContainText("Modo Tokens · Configurar no repositório");
});

test("answers a Canvas permission inside Tokens without leaving the sub-tab", async ({ page }) => {
  await button(page, "Abrir projeto").click();
  const canvasTools = page.getByRole("navigation", { name: "Ferramentas de Canvas & IR" });
  await button(canvasTools, "Tokens").click();
  await button(page, "Configurar com agente").click();
  await page.evaluate(() => {
    window.permissionRequests = [{ title: "Ler src/index.css?" }];
  });
  await prompt(page).press("Enter");
  await expect(button(page, "Permitir uma vez")).toBeVisible();
  await expect(button(canvasTools, "Tokens")).toHaveAttribute("aria-current", "page");
  await button(page, "Ocultar agente").click();
  await expect(button(page, "Permitir uma vez")).toBeHidden();
  // The same request shows in the Canvas sub-tab, and coming back stays in Tokens.
  await button(canvasTools, "Canvas").click();
  await expect(button(page, "Permitir uma vez")).toBeVisible();
  await button(canvasTools, "Tokens").click();
  await expect(button(canvasTools, "Tokens")).toHaveAttribute("aria-current", "page");
  await expect(button(page, "Permitir uma vez")).toBeVisible();
  await button(page, "Ocultar agente").click();
  await button(areas(page), "Code").click();
  await areas(page).getByRole("button", { name: /^Canvas & IR/ }).click();
  await button(page, "Permitir uma vez").click();
  await expect(page.getByRole("region", { name: "Chat do Canvas" }).getByRole("log")).toContainText("Resposta de design");
});
