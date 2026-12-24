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

test("holds inherited text and equivalent flex insets for review without hiding confirmed differences", () => {
  const target = link("Button");
  target.node.cornerRadius = null;
  target.node.autoLayout = { mode: "HORIZONTAL", paddingTop: 10, paddingRight: 12, paddingBottom: 10, paddingLeft: 12 };
  target.node.children = [{ visible: true, nodeType: "TEXT", opacity: 1, fills: [], children: [],
    text: { characters: "Buy", fontSize: 14, fontWeight: 600, lineHeight: 20, fontFamily: "Arial" } }];
  const metrics = { paddingTop: "0px", paddingRight: "12px", paddingBottom: "0px", paddingLeft: "12px",
    fontSize: "16px", fontWeight: "400", lineHeight: "24px", fontFamily: "Arial", letterSpacing: "0px" };
  const reading = { ...live, metrics, inherited: ["fontSize", "fontWeight", "lineHeight"],
    insets: { paddingTop: 9.75, paddingBottom: 10 } };
  const report = analyzeLinks([target], [reading], plans, [], null);
  assert.equal(report.rows[0].check.length, 5);
  assert.deepEqual(report.rows[0].differences.map((item) => item.label), ["Fundo"]);
  assert.deepEqual(report.fixes.map((item) => item.label), ["Fundo"]);
  const other = analyzeLinks([target], [{ ...reading, inherited: [], insets: { paddingTop: 6 } }], plans, [], null);
  assert.equal(other.rows[0].check.length, 0);
  assert.equal(other.rows[0].differences.length, 6);
  assert.match(other.rows[0].differences[1].reason, /Sem declaração direta/);
});

test("keeps edits out of the batch when another link to the export has competing instances", () => {
  const report = analyzeLinks([link("A"), link("B")], [live, { issue: "instances" }], plans, [], null);
  assert.equal(report.fixes.length, 0);
  assert.match(report.rows[0].differences[0].reason, /Outro vínculo/);
  assert.match(report.rows[1].issue, /Instâncias com estilos diferentes/);
});
