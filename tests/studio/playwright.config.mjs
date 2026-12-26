import { defineConfig } from "@playwright/test";

export default defineConfig({
  testDir: ".",
  outputDir: "../../test-results/studio",
  workers: 3,
  fullyParallel: true,
  reporter: "list",
  use: { browserName: "chromium", locale: "pt-BR", deviceScaleFactor: 1 },
  projects: [
    { name: "minimum", use: { viewport: { width: 1100, height: 700 } } },
    { name: "desktop", use: { viewport: { width: 1440, height: 900 } } },
  ],
});
