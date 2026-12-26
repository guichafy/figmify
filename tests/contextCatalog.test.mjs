import test from "node:test";
import assert from "node:assert/strict";
import { browseContext, contextCatalog, searchContext } from "../src/agent/contextCatalog.ts";

const node = (id, name, props = {}) => ({ id, name, nodeType: "FRAME", x: 0, y: 0, children: [], ...props });
const icon = name => node(name, name, { nodeType: "SYMBOL", componentKey: "shadcn:icon/" + name });
const button = node("1", "Button", { isComponentSet: true, children: [node("child", "Small", { nodeType: "SYMBOL" })] });
const checkbox = node("2", "Checkbox", { isComponentSet: true });
const library = {
  id: "lib", name: "Minha marca.fig", role: "design_system",
  pages: [
    { name: "Icons (Lucide)", children: [icon("check-circle-2"), icon("check"), icon("chevron-right")] },
    { name: "Components", children: [button, checkbox, node("3", "Quadro")] },
  ],
};
const screen = { id: "doc", name: "Telas.fig", role: "screen", pages: [
  { name: "Início", children: [node("1", "Button"), node("2", "Button"), node("3", "Button", { x: 40 })] },
] };

test("context navigation uses Assets order, preserves other roots and never flattens variants", () => {
  const catalog = contextCatalog([library], undefined, "lib", null, null);
  const rows = browseContext(catalog, new Map());
  assert.deepEqual(rows.map(r => r.label ?? r.node.name),
    ["Minha marca.fig", "Ações", "Button", "Formulários", "Ícones", "Quadro"]);
  assert.equal(rows[2].variants, 1);
  assert.equal(searchContext(catalog, "Small", "lib").length, 0);
  const opened = browseContext(catalog, new Map([["lib", rows[3].key]]));
  assert.deepEqual(opened.filter(r => r.node).map(r => r.node.name), ["Checkbox", "Quadro"]);
});

test("context search ranks exact names before prefixes, includes collapsed groups and normalizes paths", () => {
  const catalog = contextCatalog([library], [], null, null, null);
  const find = q => searchContext(catalog, q, null).map(item => item.node.name);
  assert.deepEqual(find("CHECK"), ["check", "Checkbox", "check-circle-2"]);
  assert.deepEqual(find("  chevron  right "), ["chevron-right"]);
  assert.deepEqual(find("formularios marca"), ["Checkbox"]);
  assert.deepEqual(find("Lucide / circle"), ["check-circle-2"]);
  assert.deepEqual(find("inexistente"), []);
});

test("identical ids across documents stay distinct and repeated names include positions and ids", () => {
  const current = screen.pages[0].children[0];
  const catalog = contextCatalog([library, screen], [], "doc", current, current);
  const rows = searchContext(catalog, "button", "doc");
  assert.deepEqual(rows.map(r => r.docId), ["doc", "doc", "doc", "lib"]);
  assert.equal(new Set(rows.map(r => r.key)).size, 4);
  assert.equal(new Set(rows.map(r => r.path)).size, 4);
  assert.equal(rows.filter(r => r.current).length, 1);
  assert.equal(browseContext(catalog, new Map()).filter(r => r.node === current).length, 1);
});

test("the selected inner layer is searchable once and disappears with its source document", () => {
  const child = button.children[0];
  const catalog = contextCatalog([library], [], "lib", button, child);
  const current = searchContext(catalog, "small", "lib");
  assert.equal(current.length, 1);
  assert.equal(current[0].current, true);
  assert.equal(current[0].detail, "Camada");
  assert.deepEqual(contextCatalog([], [], "lib", button, child).items, []);
});
