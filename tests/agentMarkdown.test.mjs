import test from "node:test";
import assert from "node:assert/strict";
import { prepareMarkdownForRender, safeMarkdownHref } from "../src/lib/agentMarkdown.ts";

test("prepareMarkdownForRender preserves GFM markdown and closed code blocks while hiding token proposals and unclosed streaming fences", () => {
  const input = [
    "# Resumo da alteração",
    "",
    "- **Componente:** `Button`",
    "- ~~Texto antigo~~ → *Texto novo*",
    "",
    "```tsx",
    "export const Button = () => <button>Enviar</button>;",
    "```",
    "",
    "```figmify-token-proposal",
    '{"format":"shadcn-css-vars","targetFiles":["src/index.css"],"mappings":[]}',
    "```",
    "",
    "| Token | Valor |",
    "| --- | --- |",
    "| `--primary` | `#4338ca` |",
    "",
    "```ts",
    "const stillStreaming = true;",
  ].join("\n");

  const output = prepareMarkdownForRender(input);
  assert.match(output, /# Resumo da alteração/);
  assert.match(output, /\*\*Componente:\*\* `Button`/);
  assert.match(output, /```tsx\nexport const Button/);
  assert.match(output, /\| `--primary` \| `#4338ca` \|/);
  assert.doesNotMatch(output, /figmify-token-proposal/);
  assert.doesNotMatch(output, /shadcn-css-vars/);
  assert.doesNotMatch(output, /stillStreaming/);
});

test("prepareMarkdownForRender handles four-backtick fences and indented code inside lists", () => {
  const input = [
    "1. Atualize o arquivo:",
    "",
    "   ```css",
    "   .card { padding: 16px; }",
    "   ```",
    "",
    "2. Exemplo com markdown aninhado:",
    "",
    "````markdown",
    "```ts",
    "const x = 1;",
    "```",
    "````",
  ].join("\n");

  const output = prepareMarkdownForRender(input);
  assert.match(output, /\.card \{ padding: 16px; \}/);
  assert.match(output, /const x = 1;/);
});

test("prepareMarkdownForRender hides unclosed partial token proposal fence during streaming", () => {
  const partial = "Pronto!\n\n```figmify-token-propo";
  assert.equal(prepareMarkdownForRender(partial), "Pronto!");
});

test("safeMarkdownHref allows only http, https, and mailto URLs", () => {
  assert.equal(safeMarkdownHref("https://example.com/docs?a=1#top"), "https://example.com/docs?a=1#top");
  assert.equal(safeMarkdownHref("http://localhost:5173/checkout"), "http://localhost:5173/checkout");
  assert.equal(safeMarkdownHref("mailto:suporte@example.com"), "mailto:suporte@example.com");
  assert.equal(safeMarkdownHref("javascript:alert(1)"), null);
  assert.equal(safeMarkdownHref("JAVASCRIPT:alert(1)"), null);
  assert.equal(safeMarkdownHref("data:text/html,<script>alert(1)</script>"), null);
  assert.equal(safeMarkdownHref("file:///etc/passwd"), null);
  assert.equal(safeMarkdownHref("/relative/path"), null);
  assert.equal(safeMarkdownHref("#anchor"), null);
  assert.equal(safeMarkdownHref(""), null);
  assert.equal(safeMarkdownHref(undefined), null);
});
