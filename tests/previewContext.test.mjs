import assert from "node:assert/strict";
import test from "node:test";
import { providerKey, resolveContext } from "../src/lib/previewContext.ts";

const component = { id: "repo-4", filePath: "src/AppProviders.tsx", name: "AppProviders", exportType: "default" };
const config = (props) => ({ isolated: true, providers: [{ key: providerKey(component), props }] });

test("resolves a persisted provider by exact scanned export even after IDs change", () => {
  const props = { theme: "dark", initialEntries: ["/shop"], initialState: { count: 2, active: true } };
  const saved = config(JSON.stringify(props));
  assert.deepEqual(resolveContext(saved, [{ ...component, id: "repo-7" }]),
    { isolated: true, providers: [{ componentId: "repo-7", key: providerKey(component), props }] });
  assert.equal(resolveContext(saved, [], true).providers[0].componentId, null);
  for (const catalog of [[], [component, component], [{ ...component, id: "profile" }],
    [{ ...component, filePath: "Other.tsx" }], [{ ...component, exportType: "named" }]]) {
    assert.throws(() => resolveContext(saved, catalog), /catálogo/);
  }
});

test("rejects invalid provider data and reserved React fields before starting Vite", () => {
  for (const props of ["{", "false", "[]", '{"children":"x"}', '{"__proto__":{}}', '{"key":1}', '{"ref":{}}',
    '{"nested":{"constructor":false}}', '{"onClick":"x"}', '{"value":1e999}']) {
    assert.throws(() => resolveContext(config(props), [component]));
  }
});
