import test from "node:test";
import assert from "node:assert/strict";
import { installSummary, landsInCode, needsApproval, runPhase } from "../src/agent/runProject.ts";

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
