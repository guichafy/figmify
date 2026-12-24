import assert from "node:assert/strict";
import test from "node:test";
import { matchingColorToken, resolveRepoColor, solidBackground } from "../src/lib/connectColor.ts";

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
