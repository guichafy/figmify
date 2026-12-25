import assert from "node:assert/strict";
import test from "node:test";
import { existsSync, readFileSync } from "node:fs";
import {
  appDetails, pathName, projectTemplates, recentProjects, saveRecents, switchWarning, templateOptions, templateProfiles, unsavedDocuments,
} from "../src/lib/projects.ts";

test("every profile has editable templates and only matching profiles offer their examples", () => {
  assert.deepEqual(projectTemplates("my-brand").map(t => t.id), ["login", "dashboard", "checkout"]);
  assert.equal(projectTemplates("banco-laranja").some(t => t.id === "example"), false);
  assert.equal(projectTemplates("acme-ds").find(t => t.id === "example").label, "Acme Checkout");
});

test("switching projects protects modified files and new documents without a path", () => {
  const docs = [
    { id: "saved", filePath: "/app/Telas.fig" },
    { id: "new", filePath: null },
    { id: "edited", filePath: "/app/Outras.fig" },
  ];
  const history = { edited: { dirty: true }, saved: { dirty: false } };
  assert.deepEqual(unsavedDocuments({ documents: docs, history }), docs.slice(1));
  assert.deepEqual(unsavedDocuments({ documents: docs }), [docs[1]]);
});

test("recents keep distinct paths, put a reopened folder first and tolerate unavailable storage", (t) => {
  const previous = Object.getOwnPropertyDescriptor(globalThis, "localStorage");
  t.after(() => {
    if (previous) Object.defineProperty(globalThis, "localStorage", previous);
    else delete globalThis.localStorage;
  });
  let data = "invalid";
  const storage = { getItem: () => data, setItem: (_, value) => { data = value; } };
  Object.defineProperty(globalThis, "localStorage", { configurable: true, value: storage });
  assert.deepEqual(recentProjects(), []);
  const paths = ["/new/Site", "/old/Site", "/a", "/b", "/c", "/d", "/e"];
  saveRecents(paths);
  assert.deepEqual(recentProjects(), paths.slice(0, 6));
  saveRecents(["/old/Site", ...recentProjects()]);
  assert.deepEqual(recentProjects(), ["/old/Site", "/new/Site", "/a", "/b", "/c", "/d"]);
  assert.equal(pathName("C:\\Projetos\\Site\\"), "Site");
  assert.equal(pathName("/new/Site"), "Site");
  Object.defineProperty(globalThis, "localStorage", { configurable: true, get() { throw new Error("unavailable"); } });
  saveRecents(paths);
  assert.deepEqual(recentProjects(), []);
});

test("personal choices are scoped to the chosen system and missing systems remain usable after restart", () => {
  const configured = [{ id: "a", name: "Atual", brandColor: "#fff" }];
  const saved = [
    { id: "1", name: "Vendas", profileId: "a", profileName: "Antigo", brandColor: "#ddd" },
    { id: "2", name: "Vendas", profileId: "b", profileName: "Azul", brandColor: "#00f" },
    { id: "3", name: "Perfil", profileId: "b", profileName: "Azul", brandColor: "#00f" },
  ];
  assert.deepEqual(templateProfiles(configured, saved), [
    configured[0], { id: "b", name: "Azul", brandColor: "#00f", templateId: "2" },
  ]);
  assert.deepEqual(templateOptions("a", configured, saved).map(t => t.value),
    [{ custom: "1" }, "login", "dashboard", "checkout"]);
  assert.deepEqual(templateOptions("b", configured, saved).map(t => t.value),
    [{ custom: "2" }, { custom: "3" }]);
  assert.deepEqual(templateProfiles(configured, []), configured);
  assert.deepEqual(templateOptions("b", configured, []), []);
});

test("the switch warning counts components, not imports or repeated entries", () => {
  const component = (name, importPath) => ({ name, importPath });
  const entry = (componentName, importPath) => ({ componentName, importPath });
  const profile = {
    name: "Material 3",
    catalogComponents: [
      component("Button", "@mui/material"), component("Chip", "@mui/material"), component("Card", "@/components/Card"),
    ],
    codeConnect: { entries: [entry("Button", "@mui/material"), entry("Button", "@mui/material"), entry("Tela", "@/Tela")] },
  };
  const warning = (missing) => switchWarning(profile, missing);
  assert.equal(
    warning(["@mui/material", "@/Tela"]),
    "O app foi criado com outra base. 3 componentes de Material 3 não existem neste projeto, e nada será convertido.",
  );
  assert.equal(
    warning(["@/components/Card"]),
    "O app foi criado com outra base. 1 componente de Material 3 não existe neste projeto, e nada será convertido.",
  );
  // The profile changed on disk after this window read it.
  assert.match(warning(["@/a", "@/b"]), /\b2 componentes de Material 3 não existem\b/);
});

test("the form lists only what the app of each profile installs", () => {
  const templates = new URL("../src-tauri/templates/web/", import.meta.url);
  const packages = {
    React: "react", Vite: "vite", TypeScript: "typescript", "Tailwind CSS": "tailwindcss",
    "Radix UI": "radix-ui", "Base UI": "@base-ui/react", "Material UI": "@mui/material",
  };
  const cases = [
    ["shadcn", { id: "shadcn-ui", spec: "shadcn-registry", styling: "tailwind" }],
    ["cupertino", { id: "cupertino-ui", spec: "npm-package", styling: "tailwind" }],
    ["mui", { id: "material-design-3", spec: "material-design", styling: "mui_sx" }],
    ["mui", { id: "minha-marca", spec: "npm-package", styling: "mui_sx" }],
    ["tailwind", { id: "acme-ds", spec: "npm-package", styling: "tailwind" }],
  ];
  for (const [stack, profile] of cases) {
    const manifest = JSON.parse(readFileSync(new URL(`stacks/${stack}/package.json`, templates), "utf8"));
    const installed = { ...manifest.dependencies, ...manifest.devDependencies };
    const expected = Object.keys(packages).filter((name) => packages[name] in installed);
    assert.deepEqual(appDetails(profile).tools, [...expected, "npm"], stack);
    for (const { path } of appDetails(profile).folders) {
      const places = ["common", "shared/tailwind", "shared/shadcn", `stacks/${stack}`];
      assert.ok(places.some((place) => existsSync(new URL(`${place}/${path}`, templates))), `${stack}: ${path}`);
    }
  }
  // The profile saved with a personal template is not known here.
  assert.deepEqual(appDetails(null).tools, ["React", "Vite", "TypeScript", "npm"]);
});
