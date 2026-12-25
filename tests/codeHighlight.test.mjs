import test from "node:test";
import assert from "node:assert/strict";
import {
  MAX_HIGHLIGHT_BYTES,
  MAX_HIGHLIGHT_LINES,
  detectLanguageFromPath,
  highlightCode,
  normalizeLanguage,
} from "../src/lib/codeHighlight.ts";

function flattenText(nodes) {
  return nodes
    .map((node) => (node.type === "text" ? node.value : flattenText(node.children)))
    .join("");
}

function collectClasses(nodes, out = new Set()) {
  for (const node of nodes) {
    if (node.type === "element") {
      for (const cls of node.className.split(/\s+/).filter(Boolean)) out.add(cls);
      collectClasses(node.children, out);
    }
  }
  return out;
}

test("detectLanguageFromPath resolves common web, systems, and config files", () => {
  assert.equal(detectLanguageFromPath("src/components/Button.tsx"), "typescript");
  assert.equal(detectLanguageFromPath("src/lib/tauri.ts"), "typescript");
  assert.equal(detectLanguageFromPath("tests/studio/tauri.mjs"), "javascript");
  assert.equal(detectLanguageFromPath("src/index.css"), "css");
  assert.equal(detectLanguageFromPath("src/styles/theme.scss"), "scss");
  assert.equal(detectLanguageFromPath("package.json"), "json");
  assert.equal(detectLanguageFromPath("src-tauri/src/lib.rs"), "rust");
  assert.equal(detectLanguageFromPath("src-tauri/Cargo.toml"), "ini");
  assert.equal(detectLanguageFromPath(".github/workflows/tests.yml"), "yaml");
  assert.equal(detectLanguageFromPath("index.html"), "xml");
  assert.equal(detectLanguageFromPath("public/logo.svg"), "xml");
  assert.equal(detectLanguageFromPath("docs/README.md"), "markdown");
  assert.equal(detectLanguageFromPath("scripts/dev.sh"), "bash");
  assert.equal(detectLanguageFromPath("Makefile"), "makefile");
  assert.equal(detectLanguageFromPath("Telas.fig"), null);
  assert.equal(detectLanguageFromPath("unknown.custombin"), null);
});

test("normalizeLanguage resolves fence aliases and rejects unknown languages", () => {
  assert.equal(normalizeLanguage("tsx"), "typescript");
  assert.equal(normalizeLanguage("TS"), "typescript");
  assert.equal(normalizeLanguage("jsx"), "javascript");
  assert.equal(normalizeLanguage("html"), "xml");
  assert.equal(normalizeLanguage("sh"), "bash");
  assert.equal(normalizeLanguage("zsh"), "bash");
  assert.equal(normalizeLanguage("yml"), "yaml");
  assert.equal(normalizeLanguage("toml"), "ini");
  assert.equal(normalizeLanguage("rs"), "rust");
  assert.equal(normalizeLanguage("py"), "python");
  assert.equal(normalizeLanguage("text"), "plaintext");
  assert.equal(normalizeLanguage("not-a-real-lang"), null);
  assert.equal(normalizeLanguage(""), null);
  assert.equal(normalizeLanguage(null), null);
});

test("highlightCode tokenizes supported languages into hljs spans while preserving exact source text", () => {
  const tsx = [
    'import { useState } from "react";',
    "export function Counter({ initial = 0 }: { initial?: number }) {",
    "  // Keep exact whitespace & punctuation",
    "  const [count, setCount] = useState(initial);",
    "  return <button className=\"btn\">{count}</button>;",
    "}",
  ].join("\n");

  const result = highlightCode(tsx, "tsx");
  assert.equal(result.language, "typescript");
  assert.equal(result.skippedReason, undefined);
  assert.equal(flattenText(result.nodes), tsx);

  const classes = collectClasses(result.nodes);
  assert.ok(classes.has("hljs-keyword"), "expected hljs-keyword class");
  assert.ok(classes.has("hljs-string"), "expected hljs-string class");
  assert.ok(classes.has("hljs-comment"), "expected hljs-comment class");
  assert.ok([...classes].every((c) => /^hljs(?:-[a-z0-9_-]+)?$/i.test(c)));

  const css = ":root { --color-accent: #4338ca; }\n.btn { padding: 8px 12px; }";
  const cssResult = highlightCode(css, "css");
  assert.equal(cssResult.language, "css");
  assert.equal(flattenText(cssResult.nodes), css);
  assert.ok(collectClasses(cssResult.nodes).size > 0);

  const rust = 'pub fn greet(name: &str) -> String {\n    format!("Oi, {name}")\n}';
  const rustResult = highlightCode(rust, "rust");
  assert.equal(rustResult.language, "rust");
  assert.equal(flattenText(rustResult.nodes), rust);
  assert.ok(collectClasses(rustResult.nodes).has("hljs-keyword"));
});

test("highlightCode falls back cleanly for unsupported languages and oversized files", () => {
  const plain = highlightCode("just plain text", "text");
  assert.equal(plain.skippedReason, "unsupported");
  assert.deepEqual(plain.nodes, [{ type: "text", value: "just plain text" }]);

  const unknown = highlightCode("foo bar", "unknownlang");
  assert.equal(unknown.skippedReason, "unsupported");
  assert.equal(flattenText(unknown.nodes), "foo bar");

  const hugeBytes = "const x = 1;\n".repeat(Math.ceil((MAX_HIGHLIGHT_BYTES + 100) / 13));
  const byBytes = highlightCode(hugeBytes, "ts");
  assert.equal(byBytes.skippedReason, "too-large");
  assert.equal(flattenText(byBytes.nodes), hugeBytes);

  const manyLines = "x\n".repeat(MAX_HIGHLIGHT_LINES + 5);
  const byLines = highlightCode(manyLines, "ts");
  assert.equal(byLines.skippedReason, "too-large");
  assert.equal(flattenText(byLines.nodes), manyLines);
});
