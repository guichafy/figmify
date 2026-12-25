import test from "node:test";
import assert from "node:assert/strict";
import {
  installSummary, landsInCode, missingTools, needsApproval, nodeNote, phaseAnnouncement, phaseLabel, plainError,
  runCommands, runPhase, scriptCommands, visibleCommand, willInstall,
} from "../src/agent/runProject.ts";

const target = (state = "ready", { trusted = true, installTrusted = true, packages = [] } = {}) => ({
  id: "root:dev", trusted,
  install: { state, packages, displayCommand: "npm install", trusted: installTrusted, created: false, revision: "i1" },
});
const snapshot = (status, patch = {}) => ({ status, error: null, suggestInstall: false, ...patch });

test("shows one phase for each server status", () => {
  const cases = [
    // status, dependencies, queued, phase
    ["stopped", null, false, "hidden"],
    ["stopped", "ready", false, "ready"],
    ["stopped", "missing", false, "ready"],
    ["stopped", "unknown", false, "ready"],
    ["stopped", "outdated", false, "update"],
    ["available", "ready", false, "choose"],
    ["installing", "missing", false, "installing"],
    ["starting", "ready", false, "starting"],
    ["running", "ready", false, "running"],
    ["running", "outdated", false, "running"],
    ["stopping", "ready", false, "ready"],
    ["stopping", "missing", false, "ready"],
    ["stopping", "outdated", false, "update"],
    ["error", "ready", false, "failed"],
    ["error", "missing", false, "failed"],
    ["error", "outdated", false, "failed"],
  ];
  for (const [status, state, queued, phase] of cases) {
    assert.equal(runPhase(snapshot(status), state && target(state), queued), phase, `${status}, ${state}`);
  }
});

test("a request waiting for the agent never hides what is already happening", () => {
  for (const status of ["stopped", "stopping", "error", "available"]) {
    assert.equal(runPhase(snapshot(status), target("outdated"), true), "waiting-agent", status);
  }
  for (const status of ["installing", "starting", "running"]) {
    assert.equal(runPhase(snapshot(status), target("outdated"), true), status);
  }
});

test("without a server to run, only a live process keeps the button", () => {
  for (const status of ["stopped", "stopping", "error", "available"]) {
    for (const queued of [false, true]) assert.equal(runPhase(snapshot(status), null, queued), "hidden", status);
  }
  for (const status of ["installing", "starting", "running"]) {
    assert.equal(runPhase(snapshot(status), null, false), status);
  }
});

test("a lost external Vite or an unreadable project does not count as a failed run", () => {
  assert.equal(runPhase(snapshot("stopped", { error: "A conexão foi perdida." }), target(), false), "ready");
  assert.equal(runPhase(snapshot("stopped", { error: "package.json inválido." }), null, false), "hidden");
});

// The same situations as the tests of `needs_approval` in src-tauri/src/dev_server/install.rs.
test("asks for approval exactly when the backend requires it", () => {
  const cases = [
    // name, target, normal, forced
    ["approved and ready", target("ready"), false, false],
    ["approved and missing", target("missing"), false, false],
    ["approved and outdated", target("outdated"), false, false],
    ["unapproved script", target("ready", { trusted: false }), true, true],
    ["copied project", target("missing", { trusted: false, installTrusted: false }), true, true],
    ["ready with a new lock", target("ready", { installTrusted: false }), false, true],
    ["unknown with a new lock", target("unknown", { installTrusted: false }), false, true],
    ["missing with a new lock", target("missing", { installTrusted: false }), true, true],
    ["outdated with a new lock", target("outdated", { installTrusted: false }), true, true],
  ];
  for (const [name, item, normal, forced] of cases) {
    assert.equal(needsApproval(item, false), normal, name);
    assert.equal(needsApproval(item, true), forced, `${name}, forced`);
  }
});

test("summarizes the libraries the project now uses", () => {
  const summary = (...packages) => installSummary(target("outdated", { packages }).install);
  assert.equal(summary(), "A configuração do projeto mudou.");
  assert.equal(summary("zod"), "O projeto passou a usar 1 biblioteca: zod.");
  assert.equal(summary("a", "b"), "O projeto passou a usar 2 bibliotecas: a e b.");
  assert.equal(summary("a", "b", "c"), "O projeto passou a usar 3 bibliotecas: a, b e c.");
  assert.equal(summary("a", "b", "c", "d", "e"), "O projeto passou a usar 5 bibliotecas: a, b, c, d e e.");
  assert.equal(summary("a", "b", "c", "d", "e", "f"), "O projeto passou a usar 6 bibliotecas: a, b, c, d, e e mais 1.");
  assert.equal(summary(..."abcdefgh"), "O projeto passou a usar 8 bibliotecas: a, b, c, d, e e mais 3.");
});

test("does not count libraries past the limit of the backend", () => {
  const summary = (total) => installSummary(
    target("outdated", { packages: Array.from({ length: total }, (_, i) => `p${i + 1}`) }).install,
  );
  assert.equal(summary(19), "O projeto passou a usar 19 bibliotecas: p1, p2, p3, p4, p5 e mais 14.");
  assert.equal(summary(20), "O projeto passou a usar 20 ou mais bibliotecas: p1, p2, p3, p4, p5 e outras.");
});

test("shortens long library names and keeps them as plain text", () => {
  const long = `@${"x".repeat(200)}/y`;
  const text = installSummary(target("outdated", { packages: [long, "<b>zod</b>"] }).install);
  assert.match(text, /^O projeto passou a usar 2 bibliotecas: @x{38}… e <b>zod<\/b>\.$/);
});

test("lands in Code only without designs and with something to run", () => {
  const plan = { repoPath: "/p", recommendedId: "root:dev", warnings: [], targets: [target()] };
  assert.equal(landsInCode(0, plan), true);
  assert.equal(landsInCode(1, plan), false);
  assert.equal(landsInCode(0, { ...plan, targets: [] }), false);
  assert.equal(landsInCode(0, null), false);
});

test("installs only what is missing, out of date or asked for", () => {
  for (const [state, force, expected] of [
    ["ready", false, false], ["unknown", false, false], ["missing", false, true], ["outdated", false, true],
    ["ready", true, true], ["unknown", true, true],
  ]) assert.equal(willInstall(target(state), force), expected, `${state}, ${force}`);
});

test("lists the commands in the order they run", () => {
  const app = {
    ...target("missing"), scriptName: "dev", scriptCommand: "vite",
    lifecycleCommands: ["predev: node check.js", "postdev: node clean.js"],
  };
  const script = ["predev: node check.js", "dev: vite", "postdev: node clean.js"];
  assert.deepEqual(runCommands(app, false), ["npm install", ...script]);
  assert.deepEqual(runCommands({ ...app, install: target("ready").install }, false), script);
  assert.deepEqual(runCommands({ ...app, install: target("ready").install }, true), ["npm install", ...script]);
  // A script may itself be called "postinstall"; only its own hooks go around it.
  assert.deepEqual(runCommands({ ...app, scriptName: "post", lifecycleCommands: ["prepost: a", "postpost: b"] }, false),
    ["npm install", "prepost: a", "post: vite", "postpost: b"]);
});

test("a command cannot pretend to be other commands", () => {
  const hostile = "predev: node a.js\n\ndev: vite\r\npostdev: echo\u2028x\rfim";
  const app = {
    ...target("missing"), scriptName: "dev", scriptCommand: "vite && node \u202egpj.exe\u202c", lifecycleCommands: [hostile],
  };
  const script = [
    "predev: node a.js⏎⏎dev: vite⏎postdev: echo⏎x⏎fim",
    "dev: vite && node \\u{202E}gpj.exe\\u{202C}",
  ];
  assert.deepEqual(scriptCommands(app), script);
  assert.deepEqual(runCommands(app, false), ["npm install", ...script]);
  // Everything that draws nothing, moves the text or looks like a common space.
  for (const character of ["\0", "\t", "\x1b", "\u0085", "\u00a0", "\u00ad", "\u200b", "\u200f", "\u2066", "\u2800", "\u3164", "\ufeff", "\u{e0041}"]) {
    const shown = visibleCommand(`a${character}b`);
    assert.match(shown, /^a(⏎|\\u\{[0-9A-F]+\})b$/u, JSON.stringify(character));
  }
  assert.equal(visibleCommand("node ./ação.js --x='1 2' && 日本 🚀"), "node ./ação.js --x='1 2' && 日本 🚀");
});

test("names every phase and announces only what changed for the person", () => {
  const phases = {
    ready: ["Rodar projeto", ""],
    choose: ["Rodar projeto", ""],
    update: ["Atualizar e rodar", ""],
    "waiting-agent": ["Aguardando o agente…", "Aguardando o agente terminar para instalar as dependências."],
    installing: ["Instalando dependências…", "Instalando dependências…"],
    starting: ["Iniciando o app…", "Iniciando o app…"],
    running: ["Ver app", "O app está rodando."],
    failed: ["Tentar novamente", "Não foi possível rodar o projeto. Sem internet."],
  };
  for (const [phase, [label, announcement]] of Object.entries(phases)) {
    assert.equal(phaseLabel(phase), label);
    assert.equal(phaseAnnouncement(phase, "Sem internet."), announcement);
  }
});

const tool = (name, patch = {}) => ({ name, ok: true, version: "1.0.0", required: null, helpUrl: `https://${name}`, ...patch });
const environment = (patch) => ({ node: tool("Node.js"), manager: tool("npm"), chrome: tool("Google Chrome"), ...patch });

test("says which program is missing and leaves npm to Node.js", () => {
  const node = tool("Node.js", { ok: false, version: null });
  const nodeText = "Para rodar projetos, instale o Node.js 22.12 ou mais recente.";
  const messages = (patch) => missingTools(environment(patch)).map(({ message }) => message);
  assert.deepEqual(messages({}), []);
  assert.deepEqual(messages({ node }), [nodeText]);
  assert.deepEqual(messages({ node, manager: tool("npm", { ok: false }) }), [nodeText]);
  assert.deepEqual(messages({ node: { ...node, version: "20.11.0" } }), [`${nodeText} Versão em uso: 20.11.0.`]);
  const pnpm = tool("pnpm", { ok: false });
  assert.deepEqual(messages({ manager: pnpm }), ["Para rodar este projeto, instale o pnpm."]);
  assert.deepEqual(messages({ node, manager: pnpm }), [nodeText, "Para rodar este projeto, instale o pnpm."]);
  assert.deepEqual(messages({ manager: tool("npm", { ok: false }) }), ["Para rodar este projeto, instale o npm."]);
  // The app runs without it.
  assert.deepEqual(messages({ chrome: tool("Google Chrome", { ok: false }) }), []);
});

test("shows the Node.js that an existing repository asks for", () => {
  const app = target();
  const report = (patch) => environment({ node: tool("Node.js", { required: ">=24", version: "22.12.0", ...patch }) });
  assert.equal(nodeNote(app, report()), "O projeto pede Node.js >=24. Versão em uso: 22.12.0.");
  assert.equal(nodeNote(app, report({ version: null })), "O projeto pede Node.js >=24. Versão em uso: desconhecida.");
  assert.equal(nodeNote(app, report({ required: null })), "");
  assert.equal(nodeNote(app, null), "");
  assert.equal(nodeNote(null, report()), "");
  // Checked before running, so it is never why an app of Figmify failed.
  assert.equal(nodeNote({ ...app, install: { ...app.install, created: true } }, report()), "");
});

test("an error of the backend is shown without its technical prefix", () => {
  const cases = [
    ["Invalid input: Feche o app.", "Feche o app."],
    ["Error: Invalid input: Feche o app.", "Feche o app."],
    ["I/O error: Permission denied (os error 13)", "Permission denied (os error 13)"],
    ["Not found: Loja", "Loja"],
    [new Error("Not found: Loja"), "Loja"],
    ["O script mudou: dev", "O script mudou: dev"],
    ["Falha. Invalid input: dev", "Falha. Invalid input: dev"],
  ];
  for (const [error, shown] of cases) assert.equal(plainError(error), shown);
});
