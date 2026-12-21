import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: ".",
  workers: 1,
  reporter: "list",
  outputDir: "../../test-results/storybook",
  snapshotPathTemplate: "{testDir}/snapshots/{arg}{ext}",
  // A missing reference must fail on a fresh checkout, including outside CI.
  updateSnapshots: "none",
  use: { browserName: "chromium", locale: "pt-BR", deviceScaleFactor: 1, screenshot: "only-on-failure" },
  expect: { toHaveScreenshot: { animations: "disabled", maxDiffPixelRatio: 0.01 } },
});
