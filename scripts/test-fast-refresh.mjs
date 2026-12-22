// Run against a disposable project after configuring Fast Refresh in Code.
import assert from "node:assert/strict";
import { mkdtemp, realpath, rm, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { basename, join } from "node:path";
import { chromium } from "@playwright/test";

assert(process.argv[2], "Uso: node scripts/test-fast-refresh.mjs <projeto temporário>");
const root = await realpath(process.argv[2]);
const { createServer } = createRequire(join(root, "package.json"))("vite");
const fixture = await mkdtemp(join(root, "figmify-refresh-"));
const entry = basename(fixture) + "/index.html";
const app = join(fixture, "App.tsx");
const component = `
  import React, { useState } from "react";
  export default function App() {
    const [count, setCount] = useState(0);
    return <main>
      <h1>Antes</h1>
      <button onClick={() => setCount(count + 1)}>Cliques {count}</button>
    </main>;
  }
`;

function snapshot() {
  const [animation] = document.getAnimations();
  return {
    origin: performance.timeOrigin,
    scrollY,
    start: animation.startTime,
    time: animation.currentTime,
    state: animation.playState,
  };
}

let browser, server;
try {
  await writeFile(join(fixture, "index.html"), `
    <!doctype html><style>
      @keyframes pulse { from { opacity: .5 } to { opacity: 1 } }
      main { padding-top: 460px; height: 1500px }
      h1 { animation: pulse 2s infinite alternate }
    </style>
    <div id="root"></div><script type="module" src="./main.tsx"></script>
  `);
  await writeFile(join(fixture, "main.tsx"), `
    import React from "react";
    import { createRoot } from "react-dom/client";
    import App from "./App";
    createRoot(document.getElementById("root")).render(<App />);
  `);
  await writeFile(app, component);
  server = await createServer({
    root,
    cacheDir: join(fixture, "node_modules/.vite"),
    optimizeDeps: { entries: [entry], include: ["react/jsx-dev-runtime"] },
    server: { host: "127.0.0.1", port: 0, open: false },
  });
  await server.listen();
  browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width: 390, height: 844 } });
  page.setDefaultTimeout(10000);
  await page.goto(new URL(entry, server.resolvedUrls.local[0]).href);
  await page.getByRole("heading", { name: "Antes" }).waitFor();
  await page.getByRole("button").click();
  await page.evaluate(() => window.scrollTo(0, 396));
  await page.waitForFunction(() => document.getAnimations()[0]?.currentTime > 0);
  const before = await page.evaluate(snapshot);
  assert.equal(before.scrollY, 396);
  assert.equal(before.state, "running");

  await writeFile(app, component.replace("Antes", "Depois"));
  await page.getByRole("heading", { name: "Depois" }).waitFor();
  const after = await page.evaluate(snapshot);
  assert.equal(after.origin, before.origin, "O Vite recarregou a página ao editar App.tsx.");
  assert.equal(await page.getByRole("button").textContent(), "Cliques 1");
  assert.equal(after.scrollY, before.scrollY);
  assert.equal(after.state, "running");
  assert.equal(after.start, before.start);
  assert(after.time > before.time);
  console.log("Fast Refresh", { before, after });
} finally {
  await browser?.close();
  await server?.close();
  await rm(fixture, { recursive: true, force: true });
}
