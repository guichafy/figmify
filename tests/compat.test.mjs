import assert from "node:assert/strict";
import { homedir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { compatibilityInputs } from "../scripts/compat.mjs";

test("the local compatibility run pairs the Travel export and selection with Primer React", () => {
  const figma = join(homedir(), "Figmify-Compat-Figma");
  const original = join(figma, "Travel Website Landing Page (Community).fig");
  assert.deepEqual(compatibilityInputs({}), {
    FIGMIFY_FIG: original,
    FIGMIFY_SOURCE_FIG: original,
    FIGMIFY_SELECTION_FIG: join(figma, "selecao.fig"),
    FIGMIFY_CLIPBOARD: join(figma, "selecao.clipboard.html"),
    FIGMIFY_REPO: join(homedir(), "Figmify-Compat-Storybook", "primer-react", "packages", "react"),
    FIGMIFY_STORYBOOK: "https://primer.github.io/react/storybook",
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
    FIGMIFY_REPO: join(homedir(), "my-library"),
    FIGMIFY_STORYBOOK: "http://127.0.0.1:6006",
  };
  assert.deepEqual(compatibilityInputs(overrides), overrides);
});
