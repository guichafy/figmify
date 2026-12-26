// Exercise the production Vite runner and React DOM inspector, mocking only Tauri.
import { spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";

export async function withReactPreview(page, catalog, run, { themeButton = false } = {}) {
  // Resolve Vite and React from the existing workspace, with a disposable app root.
  const temp = await mkdtemp(resolve(".figmify-react-test-"));
  const dir = join(temp, "app");
  let child;
  try {
    const token = randomUUID();
    const component = catalog.localComponents.find((item) => item.name === "Button");
    const lazy = catalog.localComponents.filter((item) => item.filePath === "Lazy.tsx");
    // A compound component that the app never renders, shaped like the shadcn Select.
    const select = catalog.localComponents.find((item) => item.name === "Select");
    // Sized as a Base UI checkbox is: a span, which only takes a size inside a flex parent.
    const checkbox = catalog.localComponents.find((item) => item.name === "Checkbox");
    const separator = catalog.localComponents.find((item) => item.name === "Separator");
    const extra = [select, checkbox, separator].filter(Boolean);
    const components = [component, { ...component, id: "repo-other", filePath: "Other.tsx" }, ...lazy, ...extra];
    await mkdir(join(dir, dirname(component.filePath)), { recursive: true });
    const manifest = join(temp, "manifest.json");
    const updateManifest = (items) => writeFile(manifest, JSON.stringify({
      repoRoot: dir, projectRoot: dir, token,
      components: items.map(({ id, name, exportType, filePath, props }) =>
        ({ id, name, exportType, filePath, props, modulePath: "/" + filePath })),
    }));
    await updateManifest(components);
    await writeFile(join(dir, "package.json"), '{"type":"module","private":true}');
    await writeFile(join(dir, "vite.config.mjs"), `
      import react from "@vitejs/plugin-react";
      export default { plugins: [react()], base: "${lazy.length ? "/studio/" : "/"}" };
    `);
    await writeFile(join(dir, "index.html"), `<!doctype html><div id="root"></div><script type="module" src="/main.tsx"></script>`);
    // `Note` and `Plain` are not in the catalog, but React says that Other.tsx created them.
    await writeFile(join(dir, "Plain.tsx"), "export default () => null;");
    await writeFile(join(dir, "Other.tsx"), `
      import React from "react";
      import Plain from "./Plain";
      const Note = () => null;
      // As the primitive of a library that a component of the project wraps under the same name.
      const Primitive = () => null;
      Primitive.displayName = "Button";
      export function Button() {
        return <><button style={{ background: "#ff0000" }}>Other module</button><Note /><Plain /><Primitive /></>;
      }
    `);
    if (lazy.length) {
      await writeFile(join(dir, "lazy.css"), "button { border-radius: 17px } body { --isolated-only: yes }");
      await writeFile(join(dir, "Lazy.tsx"), `
        import React from "react";
        import "./lazy.css";
        const Theme = React.createContext(null);
        const Route = React.createContext(null);
        const Store = React.createContext(null);
        export function ThemeProvider({ theme, children }) {
          return <Theme.Provider value={theme}><section style={{ background: "#111111", padding: 40 }}>
            <span>Outside the component</span>{children}</section></Theme.Provider>;
        }
        export function ProjectProvider({ initialEntries, initialState, children }) {
          const theme = React.useContext(Theme);
          const [cart] = React.useState(initialState.cart);
          if (!theme) throw new Error("Missing theme");
          return <Store.Provider value={cart}><Route.Provider value={initialEntries[0]}>{children}</Route.Provider></Store.Provider>;
        }
        export function WithProvider() {
          const theme = React.useContext(Theme);
          const route = React.useContext(Route);
          const cart = React.useContext(Store);
          if (theme !== "dark" || route !== "/shop" || cart?.length !== 2) throw new Error("Missing provider");
          return <div style={{ background: "#CC0000", display: "flex", alignItems: "center", height: 40 }}>
            <span style={{ height: 20 }}>Offers</span>
          </div>;
        }
        export default function Lazy({ children, count, active, tone }) {
          if (window.parent.holdLazyRender) throw new Promise(() => {});
          if (children !== "Comprar" || count !== 3 || active !== false || tone !== "sale") throw new Error("Wrong props");
          return <button style={{ background: "var(--sale)" }}>{children}</button>;
        }
      `);
    }
    if (select) {
      await writeFile(join(dir, select.filePath), `
        import React from "react";
        const Disabled = React.createContext(false);
        // An export that is not a component, like buttonVariants, stops Fast Refresh from swapping the module.
        export const selectSizes = ["default"];
        export function Select({ disabled, children }) {
          return <Disabled.Provider value={disabled}><select aria-hidden="true"
            style={{ position: "absolute", width: 1, height: 1, opacity: 0 }} />{children}</Disabled.Provider>;
        }
        export function SelectTrigger(props) {
          // Overlays move the focus when they open, as Radix and Base UI dialogs do.
          return <button {...props} autoFocus disabled={React.useContext(Disabled)}
            style={{ background: "#123456", color: "white", border: 0, width: 240, height: 36 }} />;
        }
        export function SelectValue({ placeholder }) { return <span>{placeholder}</span>; }
      `);
      // The app imports the component without showing it, so a hot update stops at this module.
      await writeFile(join(dir, "Form.tsx"), `
        import React from "react";
        import * as Field from "./${select.filePath}";
        export default function Form() { return <>{Object.keys(Field).length}</>; }
      `);
    }
    if (checkbox) {
      await writeFile(join(dir, checkbox.filePath), `
        import React from "react";
        export function Checkbox({ defaultChecked }) {
          return <span role="checkbox" aria-checked={Boolean(defaultChecked)} style={{ width: 16, height: 16, background: "#123456" }} />;
        }
      `);
    }
    if (separator) {
      // Stretches to its parent, as the shadcn Separator does with h-full.
      await writeFile(join(dir, separator.filePath), `
        import React from "react";
        export function Separator({ orientation }) {
          const vertical = orientation === "vertical";
          return <div role="separator" style={{ background: "#123456", width: vertical ? 1 : "100%", height: vertical ? "100%" : 1 }} />;
        }
      `);
    }
    await writeFile(join(dir, component.filePath), themeButton ? `
      import React from "react";
      export function Button({ children, variant }) {
        return <button id={variant} style={{
          height: 43, backgroundColor: "var(--primary, var(--action))", borderRadius: "var(--radius)",
          boxShadow: "var(--shadow-md)", outline: "4px solid var(--primary, var(--action))"
        }}>{children ?? variant}</button>;
      }
    ` : `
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
      ${select ? 'import Form from "./Form"; window.Form = Form;' : ""}
      ${checkbox ? `import { Checkbox } from "./${checkbox.filePath}";` : ""}
      document.documentElement.style.setProperty("--action", "#6366F1");
      const root = createRoot(document.getElementById("root"));
      window.renderButtons = (show) => root.render(<><Other />{show && <>
        <Button variant="secondary" /><Button variant="primary" />
      </>}</>);
      window.renderButtons(true);
      // Written as most code is: no prop for the default look.
      window.renderDefaultButton = () => root.render(<Button />);
      ${checkbox ? 'window.renderCheckbox = (on) => root.render(<div style={{ display: "flex" }}><Checkbox defaultChecked={on} /></div>);' : ""}
    `);
    child = spawn(process.execPath, [resolve("src-tauri/src/storybook/workbench_runner.mjs"), manifest],
      { cwd: dir, stdio: ["pipe", "pipe", "ignore"] });
    const lines = createInterface({ input: child.stdout });
    for await (const line of lines) {
      if (!line.startsWith("FIGMIFY_WORKBENCH_READY ")) continue;
      const { port, base } = JSON.parse(line.slice(line.indexOf("{")));
      const origin = `http://127.0.0.1:${port}`;
      const baseUrl = origin + base.replace(/\/$/, "");
      await page.context().grantPermissions(["local-network-access"], { origin: new URL(page.url()).origin });
      await page.route(origin + "/**", (route) => route.continue());
      await page.evaluate(({ baseUrl, token }) => {
        window.workbenchPreviewBaseUrl = baseUrl;
        window.workbenchPreviewToken = token;
      }, { baseUrl, token });
      await run(join(dir, component.filePath), join(dir, "Other.tsx"), join(dir, "Lazy.tsx"),
        select && join(dir, select.filePath), updateManifest);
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
