import { test } from "node:test";
import assert from "node:assert/strict";
import { pickInitialSelection, startFrame } from "../src/lib/startScreen.ts";

const node = (id, name, width, height, extra = {}) =>
  ({ id, name, nodeType: "FRAME", visible: true, width, height, children: [], ...extra });
const page = (name, children = []) => node(name, name, 0, 0, { nodeType: "CANVAS", children });
const button = node("button", "Button", 100, 40, { nodeType: "INSTANCE" });
const file = (id, pages, role = "screen") => ({ id, role, filePath: `/loja/${id}.fig`, pages });

const cover = page("Material Dashboard", [node("cover", "Cover", 1920, 1080, { children: [button] })]);
const license = page("License", [node("license", "License", 1440, 935, { children: [button] })]);
const screens = page("Pages", [
  node("sketch", "Rascunho", 1440, 900),
  node("dashboard", "Dashboard", 1440, 2262, { children: [node("body", "Corpo", 1440, 900, { children: [button] })] }),
  node("profile", "Profile", 1440, 903, { children: [button] }),
]);
const parts = page("Components", [node("set", "Button", 142, 274)]);

test("a template opens on its first screen with components instead of the cover", () => {
  assert.equal(startFrame({ pages: [cover, license, parts, page("----"), screens] }).id, "dashboard");
  const phone = page("App", [node("phone", "Início", 390, 844)]);
  assert.equal(startFrame({ pages: [cover, parts, phone] }).id, "phone");
});

test("a file without a clear screen still opens on something", () => {
  assert.equal(startFrame({ pages: [cover, parts] }).id, "set");
  assert.equal(startFrame({ pages: [page("Vazia"), cover] }).id, "cover");
  assert.equal(startFrame({ pages: [page("Vazia")] }), null);
  // The word is only a warning at the start of the name, and as a whole word.
  const names = page("Introspecção", [node("covered", "Coverage", 1440, 900)]);
  assert.equal(startFrame({ pages: [parts, names] }).id, "covered");
});

test("a project goes back to its last screen while the screen exists", () => {
  const docs = [file("library", [parts], "design_system"), file("template", [cover, screens])];
  const at = (docId, frameId) => ({ docId, frameId, nodeId: frameId });
  assert.deepEqual(pickInitialSelection(docs), at("template", "dashboard"));
  const last = { project: "/loja", file: "/loja/template.fig", frameId: "profile" };
  assert.deepEqual(pickInitialSelection(docs, last), at("template", "profile"));
  assert.deepEqual(pickInitialSelection(docs, { ...last, frameId: "deleted" }), at("template", "dashboard"));
  assert.deepEqual(pickInitialSelection(docs, { ...last, file: "/loja/old.fig" }), at("template", "dashboard"));
  assert.deepEqual(pickInitialSelection([]), { docId: null, frameId: null, nodeId: null });
});
