import assert from "node:assert/strict";
import test from "node:test";
import { colorSuggestions, readEvidence, replacementFor, figmaColors, readInspectorColors, matchingColorToken, resolveRepoColor, solidBackground } from "../src/lib/connectColor.ts";

test("only an opaque solid layer can provide a comparable color", () => {
  const fill = { visible: true, paintType: "SOLID", opacity: 1, color: { r: 1, g: 0, b: 0, a: 1 }, boundVariable: "Brand" };
  const node = { opacity: 1, fills: [fill] };
  assert.deepEqual(solidBackground(node), { hex: "#FF0000", variable: "Brand" });
  assert.equal(solidBackground({ ...node, opacity: 0.5 }), null);
  assert.equal(solidBackground({ ...node, fills: [fill, fill] }), null);
  assert.equal(solidBackground({ ...node, fills: [{ ...fill, paintType: "IMAGE" }] }), null);
});

test("a variable binding wins over an ambiguous literal or an alternate mode", () => {
  const a = { tokenType: "color", name: "A", value: "#FFFFFF", modeValues: { Dark: "#ff0000" } };
  const b = { tokenType: "color", name: "B", value: "#FF0000" };
  assert.equal(matchingColorToken([a, b], "#FF0000", "A"), a);
  assert.equal(matchingColorToken([a, b], "#FF0000"), null);
  assert.equal(matchingColorToken([a], "#FF0000"), a);
  assert.equal(matchingColorToken([a], "#FF0000", "Missing"), null);
});

test("resolves aliases within one mode and rejects cycles or duplicate definitions", () => {
  const base = { name: "--base", mode: "Light", value: "#ff0000" };
  const action = { name: "--action", mode: "Light", value: "var(--base)" };
  const dark = { ...base, mode: "Dark", value: "#fff" };
  assert.equal(resolveRepoColor(action, [base, dark]), "#ff0000");
  assert.equal(resolveRepoColor(action, [dark]), null);
  assert.equal(resolveRepoColor(action, [base, base]), null);
  assert.equal(resolveRepoColor(action, [action, { ...base, value: "var(--action)" }]), null);
});

test("compares visible Figma text, fill and stroke independently and rejects mixed colors", () => {
  const red = { visible: true, paintType: "SOLID", opacity: 1, color: { r: 1, g: 0, b: 0, a: 1 } };
  const white = { ...red, color: { ...red.color, g: 1, b: 1 } };
  const text = { visible: true, nodeType: "TEXT", fills: [white], opacity: 1, children: [] };
  const frame = { ...text, nodeType: "INSTANCE", fills: [red], strokes: [white], strokeWeight: 1,
    children: [text, { ...text, visible: false, fills: [red] }] };
  assert.deepEqual(figmaColors(frame), { background: "#FF0000", text: "#FFFFFF", border: "#FFFFFF" });
  assert.equal(figmaColors({ ...frame, children: [text, { ...text, fills: [red] }] }).text, null);
  assert.equal(figmaColors({ ...text, text: { styledSegments: [{ color: red.color }] } }).text, null);
  assert.equal(figmaColors({ ...frame, fills: [{ ...red, paintType: "GRADIENT_LINEAR" }] }).background, null);
  assert.deepEqual(figmaColors({ ...frame, opacity: 0.5 }), { background: null, text: null, border: null });
});

test("only accepts opaque RGB hex readings from the app frame", () => {
  assert.equal(readInspectorColors(null), null);
  assert.deepEqual(readInspectorColors({ background: "#00ff00", text: "red", border: "#00FFFF80" }),
    { background: "#00FF00", text: null, border: null });
});

test("prefers a saved mapping only when the active theme resolves it to the target", () => {
  const plan = { revision: "r1", tokens: ["--primary", "--red", "--title"], edits: [
    { channel: "background" }, { channel: "text" }, { channel: "border" },
  ] };
  const evidence = readEvidence({
    revision: "r1", matches: [0, 1, 2], variables: {
      "--primary": "#CC0000", "--red": "#CC0000", "--title": "#FFFFFF", "--unknown": "#CC0000",
      "--bad": "var(--bad)", other: "#CC0000",
    },
  });
  assert.equal(evidence.variables["--bad"], undefined);
  assert.equal(evidence.variables.other, undefined);
  const suggest = (key, target, preferred) => colorSuggestions(plan, evidence, key, target, preferred);
  assert.deepEqual(suggest("background", "#CC0000", "var(--primary)"), {
    options: ["--primary", "--red"], suggested: "--primary", edit: 0,
  });
  assert.equal(suggest("background", "#CC0000", "--title").suggested, "");
  assert.equal(suggest("text", "#FFFFFF", "--red").suggested, "--title");
  assert.equal(suggest("border", "#000000").options.length, 0);
  assert.equal(suggest("border", "#FFFFFF").edit, 2);
  assert.equal(colorSuggestions(plan, { ...evidence, revision: "old" }, "background", "#CC0000"), null);
});

test("ambiguous source ranges never enable an edit and previews preserve the color channel", () => {
  const plan = { revision: "r", tokens: ["--line"], edits: [
    { channel: "border", property: "className" }, { channel: "border", property: "borderColor" },
  ] };
  const evidence = { revision: "r", variables: { "--line": "#000000" }, matches: [0, 1] };
  assert.equal(colorSuggestions(plan, evidence, "border", "#000000").edit, null);
  assert.equal(replacementFor(plan.edits[0], "--line"), "border-[color:var(--line)]");
  assert.equal(replacementFor(plan.edits[1], "--line"), "var(--line)");
});
