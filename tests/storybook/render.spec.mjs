import { test, expect } from "@playwright/test";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { preview } from "vite";

let server;
let previews;

test.beforeAll(async () => {
  test.setTimeout(300_000);
  server = await preview({
    configFile: false,
    build: { outDir: "storybook-static" },
    preview: { host: "127.0.0.1", port: 0, open: false },
  });
  const url = `http://127.0.0.1:${server.httpServer.address().port}`;
  // Verify that Vibe Web discovers these exact stories in the running catalog.
  const { stdout } = await promisify(execFile)("cargo", [
    "test", "--manifest-path", "src-tauri/Cargo.toml", "--locked", "--features", "integration-inputs",
    "--test", "storybook", "--", "--ignored", "--nocapture", "--exact", "fixture_storybook",
  ], { env: { ...process.env, VIBE_WEB_TEST_STORYBOOK: url } }).catch(error => {
    throw new Error(error.stdout + error.message, { cause: error });
  });
  const output = stdout.match(/VIBE_WEB_PREVIEWS=(.+)/);
  if (!output) throw new Error("O teste Rust não devolveu o catálogo de prévias.");
  previews = JSON.parse(output[1]);
});

test.afterAll(async () => {
  await server?.close();
});

test("Acme renders the primary action with an accessible label", async ({ page }) => {
  await page.goto(previews.Button);
  const button = page.getByRole("button", { name: "Criar projeto" });
  await expect(button).toBeEnabled();
  await expect(button).toHaveCSS("background-color", "rgb(99, 102, 241)");
  await expect(button).toHaveScreenshot("acme-button.png");
});

test("Banco Laranja renders the label, amount and positive movement", async ({ page }) => {
  await page.goto(previews.LaranjaKpiCard);
  const card = page.getByRole("article", { name: "Receita" });
  await expect(card).toContainText("R$ 24.890,50");
  await expect(card).toContainText("+12,4%");
  await expect(card).toHaveScreenshot("laranja-kpi.png");
});
