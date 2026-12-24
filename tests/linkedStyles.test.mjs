import assert from "node:assert/strict";
import test from "node:test";
import { analyzeLinks, linkedSelection } from "../src/lib/linkedStyles.ts";

const plan = {
  revision: "r1", filePath: "Button.tsx", tokens: ["--red", "--blue"], metricTokens: { "--radius-md": "radius" },
  edits: [
    { channel: "background", line: 4, property: "background", before: "white" },
    { channel: "borderTopLeftRadius", line: 4, property: "borderRadius", before: "4",
      metric: { affects: ["borderTopLeftRadius", "borderTopRightRadius", "borderBottomRightRadius", "borderBottomLeftRadius"],
        template: '"var(--token)"' } },
  ],
};
const plans = { button: plan };
function link(id, blue = false) {
  return { id, label: id, component: "Button", componentId: "button", path: plan.filePath, node: {
    visible: true, nodeType: "SYMBOL", opacity: 1, children: [], cornerRadius: 8, strokes: [],
    fills: [{ visible: true, opacity: 1, paintType: "SOLID", color: { r: blue ? 0 : 1, g: 0, b: blue ? 1 : 0, a: 1 } }],
  } };
}
const live = { colors: { background: "#FFFFFF" },
  metrics: Object.fromEntries(plan.edits[1].metric.affects.map((key) => [key, "4px"])),
  evidence: { revision: plan.revision, matches: [0, 1], fontRelative: [],
    variables: { "--red": "#FF0000", "--blue": "#0000FF" }, metrics: { "--radius-md": "8px" } } };

test("coalesces identical variant and shorthand edits and keeps excluded changes out of the IPC payload", () => {
  const report = analyzeLinks([link("A"), link("B")], [live, live], plans, [], null);
  assert.equal(report.fixes.length, 2);
  assert.deepEqual(report.fixes[1].links, ["A", "B"]);
  assert.equal(report.rows[0].differences.length, 2);
  const batch = linkedSelection(report, {}, new Set([report.fixes[0].key]), plans);
  assert.equal(batch.selected[0].after, '"var(--radius-md)"');
  assert.deepEqual(batch.inputs, [{ componentId: "button", revision: "r1", edits: [{ edit: 1, token: "--radius-md" }] }]);
});

test("rejects a shared declaration that would break another variant, even one already matching", () => {
  for (const background of ["#FFFFFF", "#0000FF"]) {
    const report = analyzeLinks([link("A"), link("B", true)], [live, { ...live, colors: { background } }], plans, [], null);
    assert.deepEqual(report.fixes.map((f) => f.edit), [1]);
    assert.equal(report.rows[0].differences[0].reason, "Conflito entre vínculos");
  }
});

test("keeps incomplete or stale readings separate from applicable fixes", () => {
  const report = analyzeLinks([link("A"), link("B"), link("C")],
    [{ issue: "variant" }, { ...live, evidence: { ...live.evidence, revision: "old" } }, { colors: null, metrics: null }], plans, [], null);
  assert.equal(report.fixes.length, 0);
  assert.equal(report.rows[0].issue, "Variante não encontrada");
  assert.equal(report.rows[1].differences[0].reason, "Sem edição segura no TSX");
  assert.equal(report.rows[2].issue, "Sem propriedades comparáveis");
});
