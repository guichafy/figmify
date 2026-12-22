import assert from "node:assert/strict";
import test from "node:test";
import { counterpart, layerTrail, materialize, swapHost, variantsFor } from "../src/lib/interactive.ts";

const solid = (r) => [{ paintType: "SOLID", visible: true, opacity: 1, color: { r, g: 0, b: 0, a: 1 } }];
const node = (id, name, fields = {}) => ({
  id, name, docId: "d", nodeType: "FRAME", visible: true, x: 0, y: 0, width: 100, height: 40, opacity: 1, cornerRadius: 0, cornerRadii: null,
  fills: [], strokes: [], strokeWeight: 0, effects: [], text: null, interactions: [], instanceRef: null, isComponentSet: false, children: [], ...fields,
});
const text = (id, characters, fields = {}) => node(id, "Rótulo", { nodeType: "TEXT", x: 10, width: 80, text: { characters, fontSize: 12 }, ...fields });
const link = (trigger, destinationId, fields = {}) => ({ id: `${trigger}-${destinationId}`, trigger, action: "SWAP_STATE", destinationId, transition: "DISSOLVE", durationMs: 300, easing: "OUT_CUBIC", ...fields });
const symbol = (id, name, fields) => node(id, name, { nodeType: "SYMBOL", ...fields });
const set = (id, name, ...children) => node(id, name, { isComponentSet: true, children });
const instance = (id, name, of, fields = {}) => node(id, name, {
  ...structuredClone({ ...of, id: undefined, name: undefined }), id, name, nodeType: "INSTANCE",
  interactions: of.interactions.map((item) => ({ ...item, inherited: true })),
  children: of.children.map(function rename(child) { return { ...structuredClone(child), id: `${id}-${child.id}`, children: child.children.map(rename) }; }),
  instanceRef: { symbolId: of.id, componentName: of.name, overrides: {} }, ...fields,
});

const off = symbol("off", "Estado=Normal", { fills: solid(0.1), interactions: [link("ON_CLICK", "on")], children: [text("off-t", "Botão")] });
const on = symbol("on", "Estado=Ativo", { width: 120, fills: solid(0.9), interactions: [link("ON_CLICK", "off")], children: [text("on-t", "Botão", { x: 20 })] });
const other = symbol("other", "Tipo=A", {});
const button = (id, fields) => instance(id, "Botão", off, fields);
const file = (...screens) => ({ pages: [node("page", "Telas", { nodeType: "CANVAS", children: [...screens, set("set", "Botão", off, on), set("set2", "Outro", other)] })] });
const find = (root, id) => layerTrail(root, id).at(-1);

test("a variant replaces the instance in a copy and keeps its place", () => {
  const screen = node("screen", "Tela", { children: [button("a", { x: 30, y: 50 }), button("b", { x: 200 })] });
  const doc = file(screen);
  const before = structuredClone(doc);
  const shown = materialize(screen, doc, { a: "on" });
  const a = find(shown, "a");
  assert.deepEqual([a.x, a.y, a.width, a.nodeType, a.name, a.instanceRef.symbolId], [30, 50, 120, "INSTANCE", "Botão", "on"]);
  assert.equal(a.fills[0].color.r, 0.9);
  assert.equal(a.interactions[0].destinationId, "off");
  assert.equal(find(shown, "b"), screen.children[1], "an unchanged layer is reused");
  assert.deepEqual(doc, before);
  assert.equal(materialize(screen, doc, {}), screen);
  assert.equal(materialize(screen, doc, { a: "off" }), screen);
});

test("text, pictures, size and layers changed in the instance survive the swap", () => {
  const photo = [{ paintType: "IMAGE", imageHash: "foto", visible: true, opacity: 1 }];
  const own = button("a", { width: 160, fills: photo });
  Object.assign(own.children[0], { name: "Título", width: 140, opacity: 0.5, text: { characters: "Pagar", fontSize: 12 } });
  const screen = node("screen", "Tela", { children: [own] });
  const a = find(materialize(screen, file(screen), { a: "on" }), "a");
  assert.equal(a.width, 180, "60 pixels wider than the component, as before");
  assert.deepEqual(a.fills, photo);
  const [label] = a.children;
  assert.deepEqual([label.text.characters, label.name, label.x, label.width, label.opacity], ["Pagar", "Título", 20, 140, 0.5]);
});

test("a centered instance grows around its center and a layer on the right keeps its margin", () => {
  const at = (horizontal) => {
    const screen = node("screen", "Tela", { width: 500, children: [button("a", { x: 100, constraints: { horizontal, vertical: "MIN" } })] });
    return find(materialize(screen, file(screen), { a: "on" }), "a").x;
  };
  assert.deepEqual([at("MIN"), at("CENTER"), at("MAX"), at("STRETCH")], [100, 90, 80, 100]);
});

const slide = (id, name, x, of) => instance(id, name, of, { x });
const small = symbol("small", "Foco=Não", { children: [node("small-p", "Imagem", { fills: solid(0) })] });
const big = symbol("big", "Foco=Sim", { width: 200, children: [node("big-p", "Imagem", { width: 200, fills: solid(0) })], interactions: [link("ON_HOVER", "hover")] });
const hover = symbol("hover", "Foco=Mouse", { width: 220, children: [node("hover-p", "Imagem", { width: 220, fills: solid(0) })] });
const drag = [link("DRAG", "s2"), link("DRAG", "s1"), link("ON_HOVER", "hover")];
const s1 = symbol("s1", "Slide=1", { width: 400, interactions: [link("AFTER_TIMEOUT", "s2", { timeoutMs: 4000 })], children: [
  slide("s1-a", "A", 100, big), slide("s1-b", "B", 300, small), node("s1-next", "Seta", { interactions: [link("ON_CLICK", "s2")] }),
] });
s1.children[0].interactions = drag;
const s2 = symbol("s2", "Slide=2", { width: 400, interactions: [link("AFTER_TIMEOUT", "s1")], children: [
  slide("s2-b", "B", 100, big), slide("s2-a", "A", 0, small), node("s2-next", "Seta", { interactions: [link("ON_CLICK", "s1")] }),
] });
const carousel = () => {
  const host = instance("c", "Carrossel", s1);
  host.children.slice(0, 2).forEach((item, index) => Object.assign(item.children[0], {
    name: `foto ${index}`, fills: [{ paintType: "IMAGE", imageHash: `foto-${index}`, visible: true, opacity: 1 }],
  }));
  const screen = node("screen", "Tela", { width: 400, children: [host] });
  const doc = { pages: [node("page", "Telas", { nodeType: "CANVAS", children: [screen, set("slides", "Carrossel", s1, s2)] })], internalSets: [set("items", "Slide", small, big, hover)] };
  return { screen, doc };
};
const pictures = (host) => Object.fromEntries(host.children.filter((item) => item.children.length).map((item) => [item.name, [item.x, item.width, item.children[0].fills[0].imageHash]]));

test("a layer inside a variant swaps the instance around it and each picture follows its slide", () => {
  const { screen, doc } = carousel();
  assert.equal(swapHost(screen, "c-s1-next", "s2", doc), "c");
  const shown = materialize(screen, doc, { c: "s2" });
  assert.deepEqual(pictures(find(shown, "c")), { B: [100, 200, "foto-1"], A: [0, 100, "foto-0"] });
  assert.equal(swapHost(shown, "c/s2-next", "s1", doc), "c");
  const ids = [];
  (function visit(item) { ids.push(item.id); item.children.forEach(visit); })(materialize(node("two", "Duas", { children: [screen, { ...screen.children[0], id: "d" }] }), doc, { c: "s2", d: "s2" }));
  assert.equal(new Set(ids).size, ids.length);
});

test("a layer can swap itself, inside a swapped component too, and keeps its own links", () => {
  const { screen, doc } = carousel();
  assert.equal(swapHost(screen, "c-s1-a", "hover", doc), "c-s1-a");
  const hovered = find(materialize(screen, doc, { "c-s1-a": "hover" }), "c-s1-a");
  assert.equal(hovered.width, 220);
  assert.equal(hovered.children[0].fills[0].imageHash, "foto-0");
  assert.deepEqual(hovered.interactions.map((item) => item.destinationId), ["s2", "s1", "hover"]);
  const inner = find(materialize(screen, doc, { c: "s2", "c/s2-b": "hover" }), "c/s2-b");
  assert.deepEqual([inner.width, inner.children[0].fills[0].imageHash], [220, "foto-1"]);
});

test("a destination outside the set of the instance, or missing from the file, changes nothing", () => {
  const { screen, doc } = carousel();
  for (const id of ["small", "deleted", "screen"]) assert.equal(swapHost(screen, "c-s1-next", id, doc), null);
  assert.equal(materialize(screen, doc, { c: "deleted" }), screen);
});

test("the counterpart of a layer in another variant tells where it goes", () => {
  const { screen, doc } = carousel();
  assert.equal(counterpart(screen, "c", "c-s1-a", "s2", doc).id, "s2-a");
  assert.equal(counterpart(screen, "c", "c-s1-a", "s1", doc).id, "s1-a");
  const shown = materialize(screen, doc, { c: "s2" });
  assert.equal(counterpart(shown, "c", "c/s2-b", "s1", doc).id, "s1-b");
});

test("the variants offered for a layer come from the instances around it", () => {
  const { screen, doc } = carousel();
  assert.deepEqual(variantsFor(doc, "c-s1-next").map((item) => item.id), ["s1", "s2"]);
  assert.deepEqual(variantsFor(doc, "c-s1-a").map((item) => item.id), ["small", "big", "hover", "s1", "s2"]);
  assert.deepEqual(variantsFor(doc, "s1-next").map((item) => item.id), ["s1", "s2"], "a layer of the component itself");
  assert.deepEqual(variantsFor(doc, screen.id), []);
});
