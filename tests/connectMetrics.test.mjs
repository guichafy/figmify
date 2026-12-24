import assert from "node:assert/strict";
import test from "node:test";
import { figmaMetrics, metricSuggestions, readMetrics, sameValue } from "../src/lib/connectMetrics.ts";
import { readEvidence, replacementFor } from "../src/lib/connectColor.ts";

const text = {
  visible: true, nodeType: "TEXT", children: [], boundVariables: { FONT_SIZE: "Body/Size" },
  text: { characters: "Olá", fontFamily: "Inter", fontSize: 16, fontWeight: 500, lineHeightRatio: 1.5, letterSpacingRatio: -0.02 },
};
const frame = {
  visible: true, nodeType: "FRAME", cornerRadius: 9, cornerRadii: [1, 2, 3, 4],
  autoLayout: { mode: "VERTICAL", spacing: 8, paddingTop: 4, paddingRight: 8, paddingBottom: 12, paddingLeft: 16 },
  children: [text, { ...text, nodeType: "RECTANGLE" }],
};

test("reads independent corners, auto layout axis and relative typography", () => {
  const { values, bindings } = figmaMetrics(frame);
  assert.equal(bindings.fontSize, "Body/Size");
  assert.deepEqual(values, {
    borderTopLeftRadius: "1px", borderTopRightRadius: "2px", borderBottomRightRadius: "3px", borderBottomLeftRadius: "4px",
    paddingTop: "4px", paddingRight: "8px", paddingBottom: "12px", paddingLeft: "16px", rowGap: "8px",
    fontFamily: "Inter", fontSize: "16px", fontWeight: "500", lineHeight: "24px", letterSpacing: "-0.32px",
  });
  assert.equal(figmaMetrics({ ...frame, children: [text, { ...text, layoutPositioning: "ABSOLUTE" }] }).values.rowGap, undefined);
  assert.equal(figmaMetrics({ ...frame, autoLayout: null }).values.paddingRight, undefined);
  assert.equal(figmaMetrics({ ...frame, autoLayout: { ...frame.autoLayout, primaryAlign: "SPACE_BETWEEN" } }).values.rowGap, undefined);
});

test("mixed text invalidates only affected metrics and ignores hidden labels", () => {
  const mixed = { ...text, text: { ...text.text, styledSegments: [{ fontSize: 24 }] } };
  const hidden = { ...text, visible: false, text: { ...text.text, fontFamily: "Garamond" } };
  const { values } = figmaMetrics({ ...frame, children: [mixed, hidden] });
  assert.equal(values.fontSize, null);
  assert.equal(values.lineHeight, null);
  assert.equal(values.letterSpacing, null);
  assert.equal(values.fontFamily, "Inter");
  assert.equal(values.fontWeight, "500");
  assert.equal(figmaMetrics({ ...text, text: { ...text.text, lineHeightRatio: undefined, lineHeight: null } }).values.lineHeight, null);
});

test("only accepts normalized inspector units and compares fractional pixel rounding", () => {
  assert.deepEqual(readMetrics({ fontSize: "16px", fontFamily: "Open Sans", fontWeight: "600", paddingTop: "auto",
    other: "unknown", letterSpacing: "-0.14px", lineHeight: "normal", borderTopRightRadius: "50%" }),
    { fontSize: "16px", fontFamily: "Open Sans", fontWeight: "600", paddingTop: null, letterSpacing: "-0.14px",
      lineHeight: null, borderTopRightRadius: null });
  assert.ok(sameValue("16px", "15.99px"));
  assert.ok(!sameValue("16px", "15.5px"));
  assert.ok(sameValue("inter", "Inter"));
});

test("requires matching token purposes, a fresh plan and a compatible shorthand", () => {
  const plan = { revision: "s1", metricTokens: { "--radius-lg": "radius", "--space-lg": "spacing", "--space-ui": "spacing" },
    edits: [{ metric: { affects: ["paddingLeft", "paddingRight"], template: "px-[var(--token)]" } }] };
  const evidence = readEvidence({ revision: "s1", variables: {}, metrics: { "--space-lg": "16px", "--radius-lg": "16px", "--space-ui": "16px" }, matches: [0] });
  const targets = { paddingLeft: "16px", paddingRight: "16px" };
  const result = metricSuggestions(plan, evidence, "paddingLeft", targets, "var(--space-ui)");
  assert.equal(result.edit, 0);
  assert.deepEqual(result.options, ["--space-lg", "--space-ui"]);
  assert.equal(result.suggested, "--space-ui");
  assert.equal(replacementFor(plan.edits[0], result.suggested), "px-[var(--space-ui)]");
  assert.equal(metricSuggestions(plan, evidence, "paddingLeft", targets).suggested, "");
  assert.equal(metricSuggestions(plan, evidence, "paddingLeft", { ...targets, paddingRight: "4px" }).edit, null);
  const overlap = { ...plan, edits: [...plan.edits, { metric: { affects: ["paddingRight"] } }] };
  assert.equal(metricSuggestions(overlap, { ...evidence, matches: [0, 1] }, "paddingLeft", targets).edit, null);
  assert.equal(metricSuggestions(plan, { ...evidence, revision: "old" }, "paddingLeft", targets), null);
});
