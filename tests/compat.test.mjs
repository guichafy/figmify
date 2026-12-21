import assert from "node:assert/strict";
import { homedir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { compatibilityInputs } from "../scripts/compat.mjs";

test("the local compatibility run pairs the Travel export and selection with Primer React", () => {
  const figma = join(homedir(), "VibeWeb-Compat-Figma");
  const original = join(figma, "Travel Website Landing Page (Community).fig");
  assert.deepEqual(compatibilityInputs({}), {
    VIBE_WEB_FIG: original,
    VIBE_WEB_SOURCE_FIG: original,
    VIBE_WEB_SELECTION_FIG: join(figma, "selecao.fig"),
    VIBE_WEB_CLIPBOARD: join(figma, "selecao.clipboard.html"),
    VIBE_WEB_REPO: join(homedir(), "VibeWeb-Compat-Storybook", "primer-react", "packages", "react"),
    VIBE_WEB_STORYBOOK: "https://primer.github.io/react/storybook",
  });
});

test("a different export also supplies the images unless a separate source was specified", () => {
  const original = join(homedir(), "another project.fig");
  assert.equal(compatibilityInputs({ VIBE_WEB_FIG: original }).VIBE_WEB_SOURCE_FIG, original);
  const overrides = {
    VIBE_WEB_FIG: original,
    VIBE_WEB_SOURCE_FIG: join(homedir(), "images.fig"),
    VIBE_WEB_SELECTION_FIG: join(homedir(), "selection.fig"),
    VIBE_WEB_CLIPBOARD: join(homedir(), "clipboard.html"),
    VIBE_WEB_REPO: join(homedir(), "my-library"),
    VIBE_WEB_STORYBOOK: "http://127.0.0.1:6006",
  };
  assert.deepEqual(compatibilityInputs(overrides), overrides);
});
