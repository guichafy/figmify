import test from "node:test";
import assert from "node:assert/strict";
import { TileCache, ZOOM_SETTLE } from "../src/canvas/tiles.ts";
import { buildFrameGeometryIndex } from "../src/lib/figmaGeometry.ts";

const layer = (id, x, width = 10, children = []) => ({ id, x, y: 20, visible: true, width, height: 80, children });
const page = (a) => buildFrameGeometryIndex(layer("root", 0, 800, [a, layer("b", 680)]));
const view = { scale: 1, left: 0, top: 0, width: 768, height: 256 };

test("tiles retain unchanged areas across revisions, invalidate both boxes and dispose GPU data", () => {
  const cache = new TileCache();
  const disposed = [];
  const raster = ({ x }) => ({ dispose: () => disposed.push(x) });
  const draw = () => {};
  cache.update(page(layer("a", 20)), 0);
  assert.equal(cache.render(view, 0, raster, draw).rendered, 3);
  cache.update(page(layer("a", 300)), 0);
  assert.deepEqual(disposed, [0, 1]);
  assert.equal(cache.render(view, 1, raster, draw).rendered, 2);
  for (let i = 0; i < 500; i++) {
    const result = cache.render({ ...view, left: -i * 256 }, i + 2, raster, draw);
    assert.ok(result.cached <= 192);
  }
  cache.clear();
  assert.equal(disposed.length, 504);
});

test("wheel gestures keep the previous raster level until 150ms after the last event", () => {
  const cache = new TileCache();
  const raster = () => ({ dispose() {} });
  const draw = () => {};
  cache.update(page(layer("a", 20)), 0);
  cache.render(view, 0, raster, draw);
  for (let i = 1; i <= 10; i++) {
    const result = cache.render({ ...view, scale: 1 + i / 10 }, i * 50, raster, draw);
    assert.equal(result.rendered, 0);
    assert.equal(result.display, 1);
    assert.equal(result.waiting, ZOOM_SETTLE);
  }
  const final = cache.render({ ...view, scale: 2 }, 500 + ZOOM_SETTLE, raster, draw);
  assert.equal(final.display, 2);
  assert.equal(final.rendered, 3);
});
