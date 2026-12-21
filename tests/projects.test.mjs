import assert from "node:assert/strict";
import test from "node:test";
import { pathName, projectTemplates, recentProjects, saveRecents, templateOptions, templateProfiles, unsavedDocuments } from "../src/lib/projects.ts";

test("every profile has editable templates and only matching profiles offer their examples", () => {
  assert.deepEqual(projectTemplates("my-brand").map(t => t.id), ["login", "dashboard", "checkout"]);
  assert.equal(projectTemplates("banco-laranja").find(t => t.id === "example").label, "LaranjaPay");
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
