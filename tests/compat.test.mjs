import assert from "node:assert/strict";
import { homedir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { compatibilityInputs } from "../scripts/compat.mjs";

test("the local compatibility run uses the Travel export and selection", () => {
  const figma = join(homedir(), "Figmify-Compat-Figma");
  const original = join(figma, "Travel Website Landing Page (Community).fig");
  assert.deepEqual(compatibilityInputs({}), {
    FIGMIFY_FIG: original,
    FIGMIFY_SOURCE_FIG: original,
    FIGMIFY_SELECTION_FIG: join(figma, "selecao.fig"),
    FIGMIFY_CLIPBOARD: join(figma, "selecao.clipboard.html"),
  });
});

test("a different export also supplies the images unless a separate source was specified", () => {
  const original = join(homedir(), "another project.fig");
  assert.equal(compatibilityInputs({ FIGMIFY_FIG: original }).FIGMIFY_SOURCE_FIG, original);
  const overrides = {
    FIGMIFY_FIG: original,
    FIGMIFY_SOURCE_FIG: join(homedir(), "images.fig"),
    FIGMIFY_SELECTION_FIG: join(homedir(), "selection.fig"),
    FIGMIFY_CLIPBOARD: join(homedir(), "clipboard.html"),
  };
  assert.deepEqual(compatibilityInputs(overrides), overrides);
});
