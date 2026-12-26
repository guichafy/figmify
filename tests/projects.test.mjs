import assert from "node:assert/strict";
import test from "node:test";
import { designSystemOptions, detectedLibraries } from "../src/lib/designSystems.ts";
import { existsSync, readFileSync } from "node:fs";
import {
  appDetails, creationStatus, fileSize, missingComponents, pathName, recentProjects, saveRecents, suggestedName, templateOptions, templateProfiles, unsavedDocuments,
} from "../src/lib/projects.ts";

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
    name: "Estúdio",
    catalogComponents: [
      component("Button", "@studio/ui"), component("Chip", "@studio/ui"), component("Card", "@/components/Card"),
    ],
    codeConnect: { entries: [entry("Button", "@studio/ui"), entry("Button", "@studio/ui"), entry("Tela", "@/Tela")] },
  };
  const warning = (missing) => missingComponents(profile, missing);
  assert.equal(
    warning(["@studio/ui", "@/Tela"]),
    "3 componentes de Estúdio não existem neste projeto",
  );
  assert.equal(
    warning(["@/components/Card"]),
    "1 componente de Estúdio não existe neste projeto",
  );
  // The profile changed on disk after this window read it.
  assert.match(warning(["@/a", "@/b"]), /\b2 componentes de Estúdio não existem\b/);
});

test("the form lists only what the app of each profile installs", () => {
  const templates = new URL("../src-tauri/templates/web/", import.meta.url);
  const packages = {
    React: "react", Vite: "vite", TypeScript: "typescript", "Tailwind CSS": "tailwindcss",
    "Radix UI": "radix-ui", "Base UI": "@base-ui/react",
  };
  const cases = [
    ["shadcn", { spec: "shadcn-registry", primitives: "radix-ui" }],
    ["shadcn-base", { spec: "shadcn-registry", primitives: "base-ui" }],
    ["tailwind", { spec: "shadcn-registry", primitives: "react-aria" }],
    ["tailwind", { spec: "npm-package", primitives: "base-ui" }],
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

test("shadcn options keep the chosen library and leave independent profiles alone", () => {
  const base = { id: "shadcn-base-ui", name: "shadcn/ui · Base UI", primitives: "base-ui" };
  const radix = { id: "shadcn-ui", name: "shadcn/ui (Default)", primitives: "radix-ui" };
  const custom = { ...base, id: "custom", name: "Minha marca" };
  const profiles = [base, custom, radix];
  const { options, libraries } = designSystemOptions(profiles, base.id);
  assert.deepEqual(options, [{ ...base, name: "shadcn/ui" }, custom]);
  assert.deepEqual(libraries.map(item => item.label), ["Radix UI", "Base UI"]);
  assert.equal(designSystemOptions(profiles, custom.id).options[0].id, radix.id);
  const renamed = { ...base, name: "Marca antiga" };
  assert.equal(designSystemOptions([renamed, radix], radix.id).options[0], renamed);
  assert.equal(designSystemOptions([base], base.id).options[0].id, base.id);
});

test("detected libraries distinguish actual imports from packages and the shadcn configuration", () => {
  assert.deepEqual(detectedLibraries(undefined, { registries: ["@ui"] }), []);
  const scan = {
    declared: ["base", "aria"],
    byFile: { "Button.tsx": ["radix"], "Menu.tsx": ["radix", "base"] },
  };
  assert.deepEqual(detectedLibraries(scan, { base: "base" }), [
    { id: "radix", label: "Radix UI", sources: ["2 arquivos"], paths: ["Button.tsx", "Menu.tsx"] },
    { id: "base", label: "Base UI", sources: ["1 arquivo", "package.json", "components.json"], paths: ["Menu.tsx"] },
    { id: "aria", label: "React Aria", sources: ["package.json"], paths: [] },
  ]);
});

test("the suggested name leaves out what the Figma Community adds to the file", () => {
  for (const [path, name] of [
    ["/downloads/Material Dashboard Shadcn - Free Admin Template (Community).fig", "Material Dashboard Shadcn - Free Admin Template"],
    ["/downloads/Loja (Community) (1).fig", "Loja"],
    ["C:\\\\Downloads\\\\Kit (Comunidade).FIG", "Kit"],
    ["/downloads/Site (v2).fig", "Site (v2)"],
    ["/downloads/Community Hub.fig", "Community Hub"],
    ["/downloads/.App: Painel..fig", "App Painel"],
  ]) assert.equal(suggestedName(path), name);
});

test("the size and the step are written for a person", () => {
  assert.deepEqual([269_620_138, 1_540_000, 24_400, 12].map(fileSize), ["270 MB", "1,5 MB", "24 KB", "1 KB"]);
  assert.equal(creationStatus("reading", "figma"), "Lendo o arquivo do Figma… Etapa 1 de 4");
  assert.equal(creationStatus("opening", "blank"), "Abrindo as telas… Etapa 4 de 4");
});
