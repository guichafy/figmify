import test from "node:test";
import assert from "node:assert/strict";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";
import { agentFences, safeMarkdownHref } from "../src/lib/agentMarkdown.ts";

function render(content, streaming = false) {
  return renderToStaticMarkup(createElement(
    Markdown,
    { remarkPlugins: [remarkGfm, [agentFences, { streaming }]] },
    content,
  ));
}

const PROPOSAL = '```figmify-token-proposal\n{"format":"shadcn-css-vars","mappings":[]}\n```';

test("hides token proposals and keeps the rest of the answer", () => {
  const html = render(`# Resumo\n\n~~Antigo~~\n\n\`\`\`tsx\nexport const a = 1;\n\`\`\`\n\n${PROPOSAL}\n\n| Token |\n| --- |\n| \`--primary\` |`);
  assert.match(html, /<h1>Resumo<\/h1>/);
  assert.match(html, /<del>Antigo<\/del>/);
  assert.match(html, /export const a = 1;/);
  assert.match(html, /<td><code>--primary<\/code><\/td>/);
  assert.doesNotMatch(html, /shadcn-css-vars/);
});

test("hides token proposals inside lists and quotes", () => {
  const item = `1. ${PROPOSAL.replaceAll("\n", "\n   ")}\n2. Fim`;
  const quote = `> ${PROPOSAL.replaceAll("\n", "\n> ")}\n\nFim`;
  for (const content of [item, quote]) {
    assert.doesNotMatch(render(content), /shadcn-css-vars/);
    assert.match(render(content), /Fim/);
  }
});

test("hides a block that is still arriving and shows it once the answer ends", () => {
  for (const content of [
    "Pronto!\n\n```ts\nconst partial = true;",
    "1. Pronto!\n   ```ts\n   const partial = true;",
    "> Pronto!\n> ~~~ts\n> const partial = true;",
    "Pronto!\n\n````md\n```ts\nconst partial = true;\n```",
  ]) {
    assert.doesNotMatch(render(content, true), /partial/, content);
    assert.match(render(content, true), /Pronto!/, content);
    assert.match(render(content), /const partial = true;/, content);
  }
});

test("shows closed and indented blocks while the answer is still arriving", () => {
  for (const content of [
    "```ts\nconst whole = 1;\n```",
    "> ```ts\n> const whole = 1;\n> ```",
    "- ```ts\n  const whole = 1;\n  ```\n",
    "Assim:\n\n    const whole = 1;",
    "```ts\r\nconst whole = 1;\r\n```",
  ]) assert.match(render(content, true), /const whole = 1;/, content);
});

test("never shows the start of a token proposal that was cut short", () => {
  for (const content of ["Pronto!\n\n```figmify-token-propo", 'Pronto!\n\n```figmify-token-proposal\n{"mappings":[']) {
    for (const streaming of [true, false]) assert.equal(render(content, streaming).trim(), "<p>Pronto!</p>");
  }
});

test("keeps the text after blocks opened in a list item or shown as an indented example", () => {
  assert.match(render("1. ```bash\n   npm i\n   ```\n2. Rode o projeto.\n\nFim."), /Rode o projeto\.[\s\S]*Fim\./);
  assert.match(render("Exemplo:\n\n    ```ts\n\nFim."), /Fim\./);
});

test("keeps the blank lines of the code", () => {
  assert.match(render("```py\na = 1\n\n\n\nb = 2\n```"), /a = 1\n\n\n\nb = 2/);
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
