import assert from "node:assert/strict";
import test from "node:test";
import { embeddedImages, embedImages, imagesOf } from "../src/lib/figImages.ts";
import { applyUpdate } from "../src/lib/workspaceSync.ts";

const layer = (id, children = [], extra = {}) => ({ id, name: id, visible: true, fills: [], strokes: [], children, ...extra });
const url = (doc, hash) => `${doc}/${hash}`;
const first = {
  revision: 5, base: null,
  sections: { targetRepoPath: "/projeto", availableModes: [] },
  documents: [{
    id: "doc", fields: { name: "Telas.fig", nodeCount: 4 }, imageHashes: ["abc"],
    pages: { from: [null], changed: [[0, { added: layer("page", [layer("a", [layer("a1")]), layer("b")]) }]] },
  }, { id: "library", fields: { name: "DS.fig" }, imageHashes: [] }],
};

test("an update keeps the objects of the layers that did not change", () => {
  const before = applyUpdate(null, first, url);
  assert.deepEqual(before.workspace.documents[0].images, { abc: "doc/abc" });
  assert.deepEqual(before.workspace.documents[1].pages, []);
  const { children: _, ...own } = layer("a", [], { x: 9 });
  const after = applyUpdate(before, {
    revision: 6, base: 5, sections: { availableModes: ["dark"] },
    documents: [{ id: "doc", fields: {}, pages: { changed: [[0, { changed: { children: {
      from: [1, 0, null], changed: [[1, { changed: { own } }], [2, { added: layer("c") }]],
    } } }]] } }, { id: "library", fields: {} }],
  }, url);
  const [old, next] = [before, after].map((state) => state.workspace.documents[0].pages[0].children);
  assert.deepEqual(next.map((node) => node.id), ["b", "a", "c"]);
  assert.equal(next[0], old[1]);
  assert.equal(next[1].x, 9);
  assert.equal(next[1].children, old[0].children);
  assert.equal(old[0].x, undefined);
  assert.equal(after.workspace.documents[1], before.workspace.documents[1]);
  assert.equal(after.workspace.targetRepoPath, "/projeto");
  assert.deepEqual(after.workspace.availableModes, ["dark"]);
  assert.equal(after.workspace.documents[0].images, before.workspace.documents[0].images);
});

test("a lost answer asks for the project again and a late one changes nothing", () => {
  const state = applyUpdate(null, first, url);
  assert.equal(applyUpdate(state, { revision: 9, base: 8, sections: {}, documents: [] }, url), null);
  assert.equal(applyUpdate(null, { revision: 9, base: 8, sections: {}, documents: [] }, url), null);
  assert.equal(applyUpdate(state, { revision: 4, base: 3, sections: {}, documents: [] }, url), state);
  assert.deepEqual(applyUpdate(state, { revision: 9, base: null, sections: {}, documents: [] }, url).workspace.documents, []);
});

test("only the images of the visible layers are embedded", async () => {
  const image = (imageHash) => ({ fills: [{ visible: true, imageHash }] });
  const root = layer("root", [layer("on", [], image("on")), layer("off", [], { ...image("off"), visible: false })]);
  assert.deepEqual([...imagesOf(root)], ["on"]);
  const data = "data:image/png;base64,AQID";
  assert.deepEqual(embeddedImages(root, { on: data, off: data }), { on: data });
  assert.equal(embeddedImages(root, { on: "figmify-image://localhost/doc/on" }), null);
  assert.deepEqual(await embedImages(root, { on: data, off: data }), { on: data });
});
