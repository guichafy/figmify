import { test, expect, origin, serveApp } from "./app.mjs";
import { installTauri } from "./tauri.mjs";

const button = (container, name) => container.getByRole("button", { name, exact: true });
const areas = (page) => page.getByRole("navigation", { name: "Áreas do projeto" });
const tools = (page) => page.getByRole("navigation", { name: "Ferramentas de Code" });
const prompt = (page) => page.getByRole("textbox", { name: "Pedido ao agente" });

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

test("renders ACP Markdown safely with GFM, highlighted code blocks, and external link handling", async ({
  page,
  violations,
}) => {
  await page.evaluate(() => {
    window.mockAgentReply = [
      "# Resumo da revisão\n\n",
      "Ajustei o **botão principal** e o `padding`.\n\n",
      "- [x] Contraste conferido\n- [ ] Revisar mobile\n\n",
      "> Mantive os tokens do Design System.\n\n",
      "| Propriedade | Valor |\n| --- | --- |\n| `radius` | `8px` |\n\n",
      "Veja a [documentação](https://example.com/ds) e ignore [link inválido](javascript:alert(1)).\n\n",
      "![Captura remota](https://example.com/pixel.png)\n\n",
      "<script>window.xssRan = true</script>\n\n",
      "```tsx\nexport function PrimaryButton() {\n  return <button className=\"btn\">Salvar</button>;\n}\n```\n\n",
      "```figmify-token-proposal\n{\"format\":\"shadcn-css-vars\",\"targetFiles\":[\"src/index.css\"],\"mappings\":[]}\n```\n\n",
      "```ts\nconst unclosedStreamingFence = true;",
    ];
    window.replyHold = new Promise((resolve) => { window.finishReply = resolve; });
  });

  await button(areas(page), "Code").click();
  const chat = page.getByRole("region", { name: "Chat de Code" });
  const log = chat.getByRole("log");

  await prompt(page).fill("Revise o botão principal");
  await prompt(page).press("Enter");

  await expect(log.getByRole("heading", { name: "Resumo da revisão" })).toBeVisible();
  await expect(log.locator("strong", { hasText: "botão principal" })).toBeVisible();
  await expect(log.locator("code.agent-md-inline-code", { hasText: "padding" })).toBeVisible();
  await expect(log.locator("blockquote")).toContainText("Mantive os tokens do Design System.");
  await expect(log.locator("table")).toContainText("radius");
  await expect(log.locator("input[type='checkbox'][checked]")).toHaveCount(1);

  await expect(log).not.toContainText("unclosedStreamingFence");
  await page.evaluate(() => window.finishReply());

  // Highlighted code block renders hljs spans and preserves exact code.
  const codeBlock = log.locator(".agent-code-block code").first();
  await expect(codeBlock).toHaveAttribute("data-language", "typescript");
  await expect(codeBlock).toHaveAttribute("data-highlighted", "true");
  await expect(codeBlock.locator(".hljs-keyword").first()).toContainText("export");
  await expect(codeBlock).toContainText("export function PrimaryButton()");

  // Safe external link opens via opener plugin without navigating away; unsafe link is inert.
  const safeLink = log.getByRole("link", { name: "documentação" });
  await expect(safeLink).toHaveAttribute("href", "https://example.com/ds");
  await safeLink.click();
  expect(await page.evaluate(() => window.openedPages)).toEqual(["https://example.com/ds"]);
  await expect(log.getByRole("link", { name: "link inválido" })).toHaveCount(0);
  await expect(log).toContainText("link inválido");

  // External image is not fetched as <img>, raw <script> never runs, the internal proposal stays hidden.
  await expect(log.locator("img[src*='example.com']")).toHaveCount(0);
  await expect(log).toContainText("[Imagem: Captura remota]");
  await expect(log).not.toContainText("shadcn-css-vars");
  // A finished answer shows everything, even if the agent never closed its last block.
  await expect(log).toContainText("unclosedStreamingFence");
  expect(await page.evaluate(() => Boolean(window.xssRan))).toBe(false);
  expect(violations).toEqual([]);
});

test("renders syntax highlighted code with aligned line numbers in Code → Arquivos", async ({ page }) => {
  await button(areas(page), "Code").click();
  await expect(button(tools(page), "Arquivos")).toHaveAttribute("aria-current", "page");

  await button(page, "src").click();
  await button(page, "Card.tsx").click();

  const source = page.getByRole("region", { name: "Conteúdo do arquivo" });
  const code = source.locator("code");
  await expect(code).toHaveAttribute("data-language", "typescript");
  await expect(code).toHaveAttribute("data-highlighted", "true");
  await expect(code.locator(".hljs-keyword").first()).toContainText("export");
  await expect(source).toContainText("<h1>Produtos</h1>");

  // Line numbers remain aligned 1:1 with code lines (4 lines including trailing newline).
  const gutter = source.locator("pre").first();
  await expect(gutter).toHaveText("1\n2\n3\n4");
});

test("Inspecionar e corrigir enters visual element selection mode, supports parent traversal, and sends element context to chat", async ({
  page,
}) => {
  await button(areas(page), "Code").click();
  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });

  await browser.getByLabel("URL do servidor local").fill("http://localhost:5173/checkout");
  await button(browser, "Abrir").click();
  const previewImg = browser.getByRole("img", { name: /Chrome/ });
  await expect(previewImg).toBeVisible();

  // Clicking "Inspecionar e corrigir" enters element selection mode without dumping text into the chat yet.
  await button(browser, "Inspecionar e corrigir").click();
  await expect(prompt(page)).toHaveValue("");
  await expect(browser.getByText(/Clique em um componente na página/)).toBeVisible();

  // Escape exits selection mode cleanly.
  await page.keyboard.press("Escape");
  await expect(browser.getByText(/Clique em um componente na página/)).toBeHidden();
  await expect(prompt(page)).toHaveValue("");

  // Re-enter selection mode, hover and click an element on the preview without dispatching page mouse events.
  await button(browser, "Inspecionar e corrigir").click();
  const actionsBeforePick = await page.evaluate(() => window.browserActions.length);
  const box = await previewImg.boundingBox();
  expect(box).not.toBeNull();
  await page.mouse.move(box.x + box.width * 0.2, box.y + box.height * 0.25);
  await expect(browser.locator(".agent-inspect-box")).toBeVisible();

  await page.mouse.click(box.x + box.width * 0.2, box.y + box.height * 0.25);
  const actionsAfterPick = await page.evaluate(
    (start) => window.browserActions.slice(start),
    actionsBeforePick,
  );
  expect(actionsAfterPick.includes("mouse")).toBe(false);

  // Selection confirmation bar shows the picked React component and source location.
  await expect(browser.getByText("PrimaryButton · button#checkout-cta", { exact: true })).toBeVisible();
  await expect(browser.locator(".agent-inspect-tag")).toContainText("PrimaryButton · button#checkout-cta · 180×48");
  await expect(browser.getByText("src/components/PrimaryButton.tsx:42", { exact: true })).toBeVisible();
  await expect(prompt(page)).toHaveValue("");

  // Walk up to parent element and confirm parent button disables at root.
  const parentBtn = button(browser, "Subir ao pai");
  await expect(parentBtn).toBeEnabled();
  await parentBtn.click();
  await expect(browser.getByText("CheckoutForm · section.checkout-card", { exact: true })).toBeVisible();
  await expect(browser.getByText("src/components/CheckoutForm.tsx:18", { exact: true })).toBeVisible();
  await expect(parentBtn).toBeDisabled();

  // Pick another element and send it to the chat input box (without auto-sending to the agent).
  await button(browser, "Escolher outro").click();
  await page.mouse.click(box.x + box.width * 0.2, box.y + box.height * 0.25);
  await expect(browser.getByText("PrimaryButton · button#checkout-cta", { exact: true })).toBeVisible();

  await button(browser, "Enviar para o chat").click();
  await expect(browser.getByText(/Clique em um componente na página/)).toBeHidden();
  await expect(prompt(page)).toHaveValue(/elemento selecionado/i);
  await expect(prompt(page)).toHaveValue(/PrimaryButton/);
  await expect(prompt(page)).toHaveValue(/CheckoutPage > CheckoutForm > PrimaryButton/);
  await expect(prompt(page)).toHaveValue(/src\/components\/PrimaryButton\.tsx:42/);
  await expect(prompt(page)).toHaveValue(/button#checkout-cta/);
  await expect(prompt(page)).toHaveValue(/180 × 48 px/);
  await expect(prompt(page)).toHaveValue(/http:\/\/localhost:5173\/checkout/);
  // Must stay in the input box for human review/edit before sending.
  expect(await page.evaluate(() => window.prompts)).toEqual([]);
});

test("keeps the text after a code block that shares its line with a list item, and copies code as written", async ({ page }) => {
  await page.evaluate(() => {
    Object.defineProperty(navigator, "clipboard", { value: { writeText: async (text) => { window.copied = text; } } });
    window.mockAgentReply = "1. ```js\n   const a = 1;\n\n\n   const b = 2;\n   ```\n2. Depois rode o projeto.\n\nTudo pronto.";
  });
  await button(areas(page), "Code").click();
  await prompt(page).fill("Como rodo?");
  await prompt(page).press("Enter");

  const log = page.getByRole("region", { name: "Chat de Code" }).getByRole("log");
  await expect(log).toContainText("Depois rode o projeto.");
  await expect(log).toContainText("Tudo pronto.");
  await button(log, "Copiar código js").click();
  expect(await page.evaluate(() => window.copied)).toBe("const a = 1;\n\n\nconst b = 2;");
});

test("element selection never types in the page nor scrolls it away from the chosen element", async ({ page }) => {
  await button(areas(page), "Code").click();
  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  await browser.getByLabel("URL do servidor local").fill("http://localhost:5173/checkout");
  await button(browser, "Abrir").click();
  const preview = browser.getByRole("img", { name: /Chrome/ });
  await expect(preview).toBeVisible();
  const sent = () => page.evaluate(() => window.browserActions.filter((kind) => kind !== "frame"));

  await button(browser, "Inspecionar e corrigir").click();
  await preview.focus();
  await page.keyboard.press("Enter");
  await page.keyboard.press("a");
  await preview.evaluate((img) => {
    const clipboardData = new DataTransfer();
    clipboardData.setData("text/plain", "colado");
    img.dispatchEvent(new ClipboardEvent("paste", { clipboardData, bubbles: true, cancelable: true }));
  });
  expect(await sent()).toEqual([]);

  // The page may scroll while looking for the element, but not once it was chosen.
  await preview.hover();
  await page.mouse.wheel(0, 120);
  await expect.poll(sent).toEqual(["mouse"]);
  await preview.click();
  await expect(button(browser, "Enviar para o chat")).toBeVisible();
  await page.mouse.wheel(0, 120);
  await button(browser, "Subir ao pai").click();
  await expect(browser.getByText("CheckoutForm · section.checkout-card", { exact: true })).toBeVisible();
  expect(await sent()).toEqual(["mouse"]);
});

test("Inspecionar e corrigir from the chat leaves an open comparison and starts the selection", async ({ page }) => {
  await button(page, "Criar tela em branco").click();
  await button(page, "Implementar").click();
  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  await browser.getByLabel("Tamanho da página").selectOption("frame");
  await browser.getByLabel("URL do servidor local").fill("http://localhost:5173/");
  await button(browser, "Abrir").click();
  await button(browser, "Comparar com Figma").click();
  await expect(browser.getByText("Modo comparação", { exact: true })).toBeVisible();

  await button(tools(page), "Arquivos").click();
  await button(page.getByRole("region", { name: "Chat de Code" }), "Inspecionar e corrigir").click();
  await expect(browser.getByText("Modo comparação", { exact: true })).toHaveCount(0);
  await expect(browser.getByText(/Clique em um componente na página/)).toBeVisible();
});

test("freezing releases on escape and failure, and sending diagnostics preserves the draft", async ({ page }) => {
  await button(areas(page), "Code").click();
  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  await page.evaluate(() => { window.previewDiagnostics = [{id: 1, kind: "TypeError", line: 12, column: 3}]; });
  await browser.getByLabel("URL do servidor local").fill("http://localhost:5173");
  await button(browser, "Abrir").click();
  await button(browser, "Inspecionar e corrigir").click();
  await button(browser, "Congelar").click();
  await expect.poll(() => page.evaluate(() => window.pickerFrozen)).toBe(true);
  await page.keyboard.press("Escape");
  await expect.poll(() => page.evaluate(() => window.pickerFrozen)).toBe(false);
  await button(browser, "Inspecionar e corrigir").click();
  await button(browser, "Congelar").click();
  await expect.poll(() => page.evaluate(() => window.pickerFrozen)).toBe(true);
  await page.evaluate(() => { window.inspectFailure = true; });
  await browser.getByRole("img", { name: /Chrome/ }).click();
  await expect.poll(() => page.evaluate(() => window.pickerFrozen)).toBe(false);
  await expect(button(browser, "Inspecionar e corrigir")).toHaveAttribute("aria-pressed", "false");
  await prompt(page).fill("Meu próximo pedido");
  await button(browser, "Diagnósticos da prévia (1)").click();
  await button(browser, "Enviar erros ao agente").click();
  await expect.poll(() => page.evaluate(() => window.prompts)).toEqual([
    expect.objectContaining({ mode: "code", attachFrameDocId: null, attachFrameNodeId: null,
      prompt: expect.stringMatching(/TypeError · linha 12, coluna 3/) }),
  ]);
  await expect(prompt(page)).toHaveValue("Meu próximo pedido");
});

test("capturing the local page opens a dirty editable Canvas document", async ({page}) => {
  await button(areas(page), "Code").click();
  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  await browser.getByLabel("URL do servidor local").fill("http://localhost:5173");
  await button(browser, "Abrir").click();
  await button(browser, "Capturar tela para o Canvas").click();
  await expect(page.getByRole("textbox", { name: "Nome da camada" })).toHaveValue("Captura local");
  await expect(page.getByRole("tab", {name: /^Layers/})).toHaveAttribute("aria-selected", "true");
});

test("live responsive previews keep the original browser viewport", async ({page}) => {
  await button(areas(page), "Code").click();
  await button(tools(page), "Navegador").click();
  const browser = page.getByRole("region", { name: "Navegador local" });
  await browser.getByLabel("URL do servidor local").fill("http://localhost:5173");
  await button(browser, "Abrir").click();
  await button(browser, "Prévias lado a lado").click();
  await expect(browser.getByRole("img", { name: /Prévia em/ })).toHaveCount(3);
  await browser.getByLabel("Largura · Desktop").fill("1280");
  await button(browser, "Aplicar").click();
  await expect(browser.getByRole("img", { name: /Desktop com 1280/ })).toBeVisible();
  await button(browser, "Tela única").click();
  await expect(browser.getByRole("img", {name: /Página interativa/})).toBeVisible();
  expect(await page.evaluate(() => window.browserActions.includes("resize"))).toBe(false);
  await expect.poll(() => page.evaluate(() => window.gridRequests.at(-1))).toEqual([]);
});

test("Code checkpoint confirmation lists the diff and respects cancellation", async ({page}) => {
  await page.evaluate(() => {
    window.confirmAnswer = false;
    window.checkpoint = { id: "turn-one", files: [{path: "src/Buy.tsx", kind: "modified"}] };
  });
  await button(areas(page), "Code").click();
  await prompt(page).fill("Ajuste a ação");
  await prompt(page).press("Enter");
  await button(page, "Restaurar ponto anterior").click();
  await expect.poll(() => page.evaluate(() => window.confirmRequests[0]?.message)).toContain("Alterado · src/Buy.tsx");
  expect(await page.evaluate(() => window.restoredCheckpoint)).toBeUndefined();
  await page.evaluate(() => { window.confirmAnswer = true; });
  await button(page, "Restaurar ponto anterior").click();
  await expect(page.getByText("Arquivos restaurados.")).toBeVisible();
  expect(await page.evaluate(() => window.restoredCheckpoint)).toBe("turn-one");
});

test("the isolated Code environment requires review to apply or discard", async ({page}) => {
  await page.evaluate(() => {
    window.gitEnabled = true;
    window.experimentFiles = [
      { path: ".figmify/design-systems.json", kind: "modified" },
      { path: "new.tsx", kind: "added" },
    ];
    window.confirmAnswer = true;
  });
  await button(areas(page), "Code").click();
  await button(page, "Experimentar em worktree isolado").click();
  await expect(button(page, "Descartar worktree")).toBeVisible();
  await page.evaluate(() => { window.confirmAnswer = false; });
  await button(page, "Descartar worktree").click();
  await expect.poll(() => page.evaluate(() => window.confirmRequests.at(-1)?.message)).toContain("Criado · new.tsx");
  expect(await page.evaluate(() => window.experimentActions)).toEqual(["start"]);
  await page.evaluate(() => { window.confirmAnswer = true; });
  await button(page, "Aplicar no projeto original").click();
  await expect(button(page, "Experimentar em worktree isolado")).toBeVisible();
  expect(await page.evaluate(() => window.confirmRequests.at(-1)?.message)).toContain("Alterado · .figmify/design-systems.json");
  expect(await page.evaluate(() => window.experimentActions)).toEqual(["start", "apply"]);
});

test("an unreadable worktree blocks apply and needs explicit confirmation to discard without review", async ({page}) => {
  await page.evaluate(() => {
    window.gitEnabled = true;
    window.confirmAnswer = true;
  });
  await button(areas(page), "Code").click();
  await button(page, "Experimentar em worktree isolado").click();
  await expect(button(page, "Descartar worktree")).toBeVisible();
  await page.evaluate(() => { window.experimentReviewError = "O arquivo excede o limite de 256 MiB."; });
  await button(page, "Aplicar no projeto original").click();
  await expect(page.getByRole("alert").filter({ hasText: "256 MiB" })).toContainText("A aplicação foi bloqueada.");
  await page.evaluate(() => { window.confirmAnswer = false; });
  await button(page, "Descartar worktree").click();
  await expect.poll(() => page.evaluate(() => window.confirmRequests.at(-1)?.message)).toContain("Todas as alterações da cópia serão perdidas.");
  expect(await page.evaluate(() => window.experimentActions)).toEqual(["start"]);
  await page.evaluate(() => { window.confirmAnswer = true; });
  await button(page, "Descartar worktree").click();
  await expect(button(page, "Experimentar em worktree isolado")).toBeVisible();
  expect(await page.evaluate(() => window.experimentActions)).toEqual(["start", "discardWithoutReview"]);
});

test("a worktree that fails to resume can be discarded without leaving the original project", async ({page}) => {
  await page.evaluate(() => {
    window.gitEnabled = true;
    window.resumeExperiment = true;
    window.experimentReviewError = "A configuração dos perfis de Design System é inválida.";
    window.confirmAnswer = true;
  });
  await button(areas(page), "Code").click();
  await prompt(page).fill("Rascunho da origem");
  await button(page, "Retomar experimento").click();
  await expect(page.getByRole("alert").filter({ hasText: "Design System" })).toBeVisible();
  await expect(button(page, "Aplicar no projeto original")).toHaveCount(0);
  await page.evaluate(() => { window.confirmAnswer = false; });
  await button(page, "Descartar worktree").click();
  await expect.poll(() => page.evaluate(() => window.confirmRequests.at(-1)?.title)).toBe("Descartar sem revisão");
  expect(await page.evaluate(() => window.confirmRequests.at(-1).message)).not.toContain("serão encerrados");
  expect(await page.evaluate(() => window.experimentActions)).toBeUndefined();
  await expect(button(page, "Retomar experimento")).toBeVisible();
  await page.evaluate(() => { window.confirmAnswer = true; });
  await button(page, "Descartar worktree").click();
  await expect(button(page, "Experimentar em worktree isolado")).toBeVisible();
  await expect(prompt(page)).toHaveValue("Rascunho da origem");
  expect(await page.evaluate(() => window.experimentActions)).toEqual(["discardWithoutReview"]);
});
