// Exercise the production Vite runner and React DOM inspector, mocking only Tauri.
import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";

export async function withReactPreview(page, catalog, run) {
  // Resolve Vite and React from the existing workspace, with a disposable app root.
  const temp = await mkdtemp(resolve(".figmify-react-test-"));
  const dir = join(temp, "app");
  let child;
  try {
    const token = randomUUID();
    const component = catalog.localComponents.find((item) => item.name === "Button");
    const components = [component, { ...component, id: "repo-other", filePath: "Other.tsx" }]
      .map(({ id, name, exportType, filePath }) => ({ id, name, exportType, filePath }));
    await mkdir(join(dir, dirname(component.filePath)), { recursive: true });
    const manifest = join(temp, "manifest.json");
    await writeFile(manifest, JSON.stringify({ repoRoot: dir, projectRoot: dir, token, components }));
    await writeFile(join(dir, "package.json"), '{"type":"module","private":true}');
    await writeFile(join(dir, "vite.config.mjs"), `
      import react from "@vitejs/plugin-react";
      export default { plugins: [react()] };
    `);
    await writeFile(join(dir, "index.html"), `<!doctype html><div id="root"></div><script type="module" src="/main.tsx"></script>`);
    await writeFile(join(dir, "Other.tsx"), `
      import React from "react";
      export function Button() { return <button style={{ background: "#ff0000" }}>Other module</button>; }
    `);
    await writeFile(join(dir, component.filePath), `
      import React from "react";
      export function Button({variant}) {
        return <button id={variant} style={{background: "var(--action)", color: "white", border: "1px solid black",
          display: "flex", fontFamily: "Arial", fontSize: 14, fontWeight: 400, lineHeight: 1.5, letterSpacing: "0px",
          padding: "8px 10px", gap: 4, borderRadius: 6}}>
          <span>{variant}</span>
          <i aria-hidden="true" style={{width: 12, height: 12}} />
        </button>;
      }
    `);
    await writeFile(join(dir, "main.tsx"), `
      import React from "react";
      import { createRoot } from "react-dom/client";
      import { Button } from "./${component.filePath}";
      import { Button as Other } from "./Other";
      document.documentElement.style.setProperty("--action", "#6366F1");
      const root = createRoot(document.getElementById("root"));
      window.renderButtons = (show) => root.render(<><Other />{show && <>
        <Button variant="secondary" /><Button variant="primary" />
      </>}</>);
      window.renderButtons(true);
    `);
    child = spawn(process.execPath, [resolve("src-tauri/src/storybook/workbench_runner.mjs"), manifest],
      { cwd: dir, stdio: ["ignore", "pipe", "ignore"] });
    const lines = createInterface({ input: child.stdout });
    for await (const line of lines) {
      if (!line.startsWith("FIGMIFY_WORKBENCH_READY ")) continue;
      const { port } = JSON.parse(line.slice(line.indexOf("{")));
      const baseUrl = `http://127.0.0.1:${port}`;
      await page.context().grantPermissions(["local-network-access"], { origin: new URL(page.url()).origin });
      await page.route(baseUrl + "/**", (route) => route.continue());
      await page.evaluate(({ baseUrl, token }) => {
        window.workbenchPreviewBaseUrl = baseUrl;
        window.workbenchPreviewToken = token;
      }, { baseUrl, token });
      await run(join(dir, component.filePath), join(dir, "Other.tsx"));
      return;
    }
    throw new Error("Vite exited before becoming ready");
  } finally {
    if (child?.pid && child.exitCode === null && child.signalCode === null) {
      const exited = new Promise((done) => child.once("exit", done));
      child.kill("SIGTERM");
      const timeout = setTimeout(() => child.kill("SIGKILL"), 3000);
      await exited;
      clearTimeout(timeout);
    }
    await rm(temp, { recursive: true, force: true });
  }
}
