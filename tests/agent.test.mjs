import test from "node:test";
import assert from "node:assert/strict";
import { pagePoint, queueAction } from "../src/agent/browser.ts";
import {
  connectedVite,
  formatRunningLabel,
  formatServerActionLabel,
  parseVitePreference,
  rememberedViteId,
  resolveSelectedTarget,
  shouldAutoFillAddress,
  vitePreferenceKey,
} from "../src/agent/devServer.ts";
import { announcedMode, contextWindow, launchOptions, modelName, permissionSettings, sessionEvent } from "../src/agent/session.ts";
import {
  applyUpdate,
  artifacts,
  buildHistoryContext,
  deriveChatTitle,
  localPreviewUrl,
  messageParts,
  outputsFor,
  responseText,
} from "../src/agent/turn.ts";

const target = { docId: "doc", nodeId: "1:2", name: "Card" };
const base = {
  id: "1",
  request: "implemente",
  mode: "code",
  mock: false,
  target,
  tools: [],
  files: [],
  response: "",
  plan: [],
};
const update = (type, props) => ({ eventType: "session_update", update_type: type, ...props });

test("updates modify one tool and streamed code is available only after the closing fence", () => {
  let turn = applyUpdate(
    base,
    update("tool_call", { tool_call_id: "a", tool_title: "read", tool_status: "in_progress" }),
  );
  turn = applyUpdate(turn, update("agent_message_chunk", { text: "Feito\n```html\n<b>Olá</b>\n" }));
  assert.equal(artifacts(turn.response).html, undefined);
  assert.equal(responseText(turn.response), "Feito");
  turn = applyUpdate(turn, update("tool_call_update", { tool_call_id: "a", tool_status: "completed" }));
  turn = applyUpdate(
    turn,
    update("agent_message_chunk", { text: "```\n\n```tsx\r\nconst x = 1;\r\n```\nFinal" }),
  );
  assert.deepEqual(turn.tools, [{ id: "a", title: "read", status: "completed" }]);
  assert.equal(artifacts(turn.response).html, "<b>Olá</b>");
  assert.equal(artifacts(turn.response).code.at(-1).code, "const x = 1;");
  assert.equal(responseText(turn.response), "Feito\n\nFinal");
  assert.equal(base.tools.length, 0);
});

test("outputs stay with their document and selection, skipping failed, design and cancelled turns", () => {
  const png = { ...base, result: { screenshot: "image", stopReason: "end_turn" } };
  const turns = [
    { ...png, target: { ...target, docId: "other" } },
    { ...png, target: { ...target, nodeId: "other" } },
    { ...png, result: { ...png.result, stopReason: "cancelled" } },
    { ...png, mode: "design" },
    { ...png, error: "failed" },
    png,
  ];
  assert.equal(outputsFor(turns, target).length, 1);
  assert.equal(outputsFor(turns, target)[0].png, "image");
  assert.deepEqual(outputsFor(turns, null), []);
});

test("unattached requests have a separate code and preview history", () => {
  const response = "```tsx\nexport default function Button() {}\n```\n```html\n<button>Pay</button>\n```";
  const detached = { ...base, target: null, response };
  const turns = [{ ...base, response, id: "attached" }, detached];
  const outputs = outputsFor(turns, null);
  assert.deepEqual(outputs.map(({ turn }) => turn.id), [detached.id]);
  assert.equal(outputs[0].code[0].language, "tsx");
  assert.equal(outputs[0].html, "<button>Pay</button>");
  assert.deepEqual(outputsFor(turns, target).map(({ turn }) => turn.id), ["attached"]);
});

test("local server URLs are limited to loopback ports, excluding the app origin", () => {
  const parse = (input) => localPreviewUrl(input, "http://localhost:1420");
  for (const bad of [
    "http://localhost:1420",
    "http://127.0.0.1:1420",
    "http://localhost:0",
    "https://localhost.example:3333",
    "http://localhost:3000@example.com",
    "http://name@localhost:3000",
    "file:///etc",
    "javascript:alert(1)",
    "https://127.0.0.1",
    "data:text/html,hello",
    "bad",
  ]) {
    assert.equal(parse(bad), null);
  }
  assert.equal(parse("http://127.0.0.1:3000/app"), "http://127.0.0.1:3000/app");
  assert.equal(parse("http://[::1]:5173"), "http://[::1]:5173/");
});

test("plan updates replace existing entries and repeated file events do not duplicate paths", () => {
  const first = applyUpdate(base, update("plan", { raw: { entries: [{ content: "mapear" }] } }));
  const second = applyUpdate(
    first,
    update("plan", { raw: { entries: [{ content: "mapear", status: "completed" }] } }),
  );
  assert.deepEqual(second.plan, [{ content: "mapear", status: "completed" }]);
  const event = { eventType: "file_written", path: "Card.tsx" };
  assert.deepEqual(applyUpdate(applyUpdate(second, event), event).files, ["Card.tsx"]);
});

test("session metadata is scoped to the active connection, including between prompts", () => {
  const first = { connected: true, sessionId: "a", details: { options: [] } };
  const other = { ...first, sessionId: "b" };
  const updated = { ...first, details: { options: [{ id: "model", current: "m1", choices: [] }] } };
  assert.equal(sessionEvent(first, { eventType: "session_changed", info: other }), first);
  assert.equal(sessionEvent(first, { eventType: "session_changed", info: updated }), updated);
  assert.equal(sessionEvent(other, { eventType: "connected", info: first }), first);
  const ended = sessionEvent(updated, { eventType: "disconnected" });
  assert.equal(ended.connected, false);
  assert.equal(sessionEvent(ended, { eventType: "session_changed", info: updated }), ended);
  assert.equal(modelName(ended), null);
  assert.equal(modelName(updated), "m1");
});

test("context uses ACP tokens or a declared context setting and never infers a window from a model", () => {
  const session = { details: { options: [
    { id: "m", category: "model", current: "large", choices: [{ value: "large", name: "Example" }] },
  ] } };
  assert.equal(modelName(session), "Example");
  assert.equal(contextWindow(session), null);
  session.details.options.push({ id: "context_size", current: "200k", choices: [] });
  assert.equal(contextWindow(session).label, "200k");
  session.details.usage = { used: 0, size: 10 };
  assert.equal(contextWindow(session).percent, 0);
  session.details.usage = { used: 3, size: 10 };
  assert.equal(contextWindow(session).percent, 30);
  session.details.usage = { used: 11, size: 10 };
  assert.equal(contextWindow(session).percent, 100);
});

test("launch options exclude credentials and do not claim overrides in cloud or simulation", () => {
  const config = { binary: "/bin/devin", args: ["acp", "--process-model=in-process", "--key", "PRIVATE"], model: "opus", env: { WINDSURF_API_KEY: "PRIVATE" } };
  assert.equal(launchOptions(config).model, "opus");
  assert.equal(launchOptions(config).process, "in-process");
  assert(!JSON.stringify(launchOptions(config)).includes("PRIVATE"));
  assert.equal(launchOptions({ ...config, args: ["acp", "--cloud"] }).model, null);
  assert.equal(launchOptions({ ...config, useMockAgent: true }).model, null);
});

test("permission requests are local to Devin ACP and default to Manual", () => {
  const devin = { binary: "/usr/local/bin/devin", args: ["acp"] };
  assert.equal(launchOptions(devin).permission, "manual");
  for (const mode of ["manual", "edit", "smart", "bypass"]) {
    assert.equal(launchOptions({ ...devin, permissionMode: mode }).permission, mode);
  }
  for (const overrides of [
    { useMockAgent: true },
    { binary: "not-devin" },
    { args: ["other"] },
    { args: ["acp", "--cloud"] },
    { args: ["--sandbox", "acp"] },
  ]) {
    const config = { ...devin, permissionMode: "bypass", ...overrides };
    assert.equal(launchOptions(config).permission, null);
    assert.deepEqual(permissionSettings(config).args, config.args);
  }
});

test("old permission arguments migrate once and unrelated argument boundaries survive", () => {
  const custom = ["--config", "/project/dir with space/settings.toml", "acp", "--process-model=in-process"];
  const devin = { binary: "devin", permissionMode: "smart" };
  for (const [legacy, expected] of [
    ["normal", "manual"], ["accept-edits", "edit"], ["smart", "smart"], ["dangerous", "bypass"],
  ]) {
    for (const flag of [["--permission-mode", legacy], ["--permission-mode=" + legacy]]) {
      const args = [...flag, ...custom];
      const parsed = permissionSettings({ ...devin, args });
      assert.equal(parsed.permissionMode, expected);
      assert.deepEqual(parsed.args, custom);
      assert.deepEqual(args, [...flag, ...custom]);
    }
  }
  for (const flag of [["--permission-mode"], ["--permission-mode=unknown"], ["--permission-mode=smart", "--permission-mode=dangerous"]]) {
    const config = { ...devin, args: ["acp", ...flag] };
    assert.equal(permissionSettings(config).invalid, true);
    assert.equal(launchOptions(config).permission, null);
  }
});

test("the ACP session mode is independent of the app's requested permission mode", () => {
  const mode = { id: "mode", current: "accept-edits", choices: [{ value: "accept-edits", name: "Code" }] };
  const session = { connected: true, details: { options: [mode] } };
  assert.equal(announcedMode(session), "Code (accept-edits)");
  assert.equal(announcedMode({ ...session, isMock: true }), null);
  assert.equal(announcedMode({ ...session, connected: false }), null);
  assert.equal(announcedMode({ ...session, details: { options: [] } }), null);
});

test("preview maps pointer events to Chrome pixels at the scaled viewport", () => {
  const rect = { left: 40, top: 36, width: 195, height: 422 };
  const frame = { width: 390, height: 844 };
  assert.deepEqual(pagePoint(rect, frame, 105, 100), { x: 130, y: 128 });
  assert.deepEqual(pagePoint(rect, frame, -1, 499), { x: 0, y: 843 });
});

test("preview coalesces motion while preserving clicks, scroll distance and keyboard input", () => {
  const queue = [];
  const mouse = (event, x, deltaY) => ({ kind: "mouse", event, x, y: 4, deltaX: 0, deltaY });
  const click = mouse("mousePressed", 34);
  const key = { kind: "key", event: "keyDown", key: "a" };
  for (const action of [
    { kind: "frame" }, mouse("mouseMoved", 32), mouse("mouseMoved", 34), click,
    mouse("mouseWheel", 35, 3), mouse("mouseWheel", 36, 7), key,
  ]) queueAction(queue, action);
  assert.deepEqual(queue, [mouse("mouseMoved", 34), click, mouse("mouseWheel", 36, 10), key]);
});

test("Vite preferences are isolated by project and repository and exclude process details", () => {
  const key = vitePreferenceKey("/projects/Store", "/repos/UI");
  assert.match(key, /^figmify\.vite\.v1\.[a-f0-9]{16}$/);
  assert.equal(key, vitePreferenceKey("/projects/Store", "/repos/UI"));
  assert.notEqual(key, vitePreferenceKey("/projects/Admin", "/repos/UI"));
  assert.notEqual(key, vitePreferenceKey("/projects/Store", "/repos/Other"));
  const snapshot = {
    external: true, status: "running", port: 6000, url: "http://[::1]:6000/",
    activeTargetId: "web:dev", candidates: [], logs: [], repoPath: "/repos/UI",
  };
  const saved = connectedVite(snapshot);
  assert.deepEqual(saved, { targetId: "web:dev", host: "[::1]", port: 6000, enabled: true });
  assert.deepEqual(parseVitePreference(JSON.stringify(saved)), saved);
  assert.equal(connectedVite({ ...snapshot, external: false }), null);
  assert.equal(parseVitePreference("{"), null);
  for (const patch of [{ host: "example.org" }, { port: 1420 }, { port: 70000 }, { enabled: "yes" }]) {
    assert.equal(parseVitePreference(JSON.stringify({ ...saved, ...patch })), null);
  }
});

test("a saved Vite endpoint selects only a current verified ticket for the approved target", () => {
  const target = { id: "root:dev", trusted: true, framework: "vite" };
  const saved = { targetId: target.id, host: "127.0.0.1", port: 6210, enabled: true };
  const snapshot = {
    status: "available", activeTargetId: target.id, plan: { targets: [target] },
    candidates: [
      { id: "other-port", port: 5173, url: "http://127.0.0.1:5173/" },
      { id: "other-host", port: 6210, url: "http://[::1]:6210/" },
      { id: "unverified", port: 6210, url: null },
    ],
  };
  assert.equal(rememberedViteId(snapshot, saved), null);
  snapshot.candidates.push({ id: "fresh", port: 6210, url: "http://127.0.0.1:6210/" });
  assert.equal(rememberedViteId(snapshot, saved), "fresh");
  assert.equal(rememberedViteId({ ...snapshot, status: "error" }, saved), null);
  assert.equal(rememberedViteId({ ...snapshot, activeTargetId: "other" }, saved), null);
  target.trusted = false;
  assert.equal(rememberedViteId(snapshot, saved), null);
});

test("dev server helpers resolve active, preferred, and recommended targets and preserve user-edited URLs", () => {
  const vite = {
    id: "root:dev", name: "dev", framework: "vite", frameworkLabel: "Vite",
    packageManager: "pnpm", scriptName: "dev", scriptCommand: "vite",
    displayCommand: "pnpm run dev", cwdRelative: "", defaultPort: 5173,
    revision: "r1", trusted: false, dependenciesInstalled: true, portBlocked: false,
  };
  const next = {
    ...vite, id: "apps/web:dev", name: "apps/web · dev", framework: "next",
    frameworkLabel: "Next.js", scriptCommand: "next dev", cwdRelative: "apps/web",
    defaultPort: 3000,
  };
  const generic = {
    ...vite, id: "root:start", name: "start", framework: "node-script",
    frameworkLabel: "Servidor local", scriptName: "start",
  };
  const plan = { repoPath: "/projects/Loja", targets: [vite, next, generic], recommendedId: "root:dev", warnings: [] };

  assert.equal(resolveSelectedTarget(null, null, null), null);
  assert.equal(resolveSelectedTarget(plan, null, null).id, "root:dev");
  assert.equal(resolveSelectedTarget(plan, "apps/web:dev", null).id, "apps/web:dev");
  assert.equal(resolveSelectedTarget(plan, "apps/web:dev", "root:start").id, "root:start");
  assert.equal(resolveSelectedTarget(plan, "missing", null).id, "root:dev");

  assert.equal(formatServerActionLabel(vite), "Iniciar Vite");
  assert.equal(formatServerActionLabel(next), "Iniciar Next.js");
  assert.equal(formatServerActionLabel(generic), "Iniciar start");
  assert.equal(formatRunningLabel({ port: 5173, url: "http://localhost:5173/" }, vite), "Vite · :5173");
  assert.equal(formatRunningLabel({ port: null, url: null }, vite), "Vite");

  assert.equal(shouldAutoFillAddress("", false, null), true);
  assert.equal(shouldAutoFillAddress("http://localhost:5173/", false, "http://localhost:5173/"), true);
  assert.equal(shouldAutoFillAddress("http://localhost:3000/custom", false, "http://localhost:5173/"), false);
  assert.equal(shouldAutoFillAddress("", true, null), false);
});

test("messageParts keeps visible code blocks inline while hiding token proposals and unclosed fences", () => {
  const streamed = [
    "Atualizei os tokens principais.",
    "```css",
    ":root { --primary: #4F46E5; }",
    "```",
    "```figmify-token-proposal",
    '{"format":"shadcn-css-vars","targetFiles":["src/index.css"],"mappings":[]}',
    "```",
    "Resumo final",
    "```ts",
    "const pending = true;",
  ].join("\n");
  assert.deepEqual(messageParts(streamed), [
    { kind: "text", text: "Atualizei os tokens principais." },
    { kind: "code", language: "css", code: ":root { --primary: #4F46E5; }" },
    { kind: "text", text: "Resumo final" },
  ]);
});

test("deriveChatTitle and buildHistoryContext normalize, strip fences, and keep most recent turns", () => {
  assert.equal(deriveChatTitle("   Crie   uma\ntela de login  "), "Crie uma tela de login");
  assert.equal(deriveChatTitle("   "), "Nova conversa");
  assert.equal(deriveChatTitle("a".repeat(80), 10), "aaaaaaaaaa…");

  assert.equal(buildHistoryContext([]), "");
  const turns = [
    {
      ...base,
      id: "t1",
      request: "Primeiro pedido antigo " + "x".repeat(300),
      response: "Resposta inicial\n```tsx\nconst huge = 1;\n```\nResumo 1",
      files: ["src/Old.tsx"],
    },
    {
      ...base,
      id: "t2",
      request: "Ajuste o botão primário",
      response: "Ajustei o espaçamento e a cor do botão.\n```figmify-token-proposal\n{}\n```",
      files: ["src/Button.tsx"],
    },
  ];
  const full = buildHistoryContext(turns, 4000);
  assert.match(full, /\[Turno 1 · Alvo: Card\]/);
  assert.match(full, /\[Turno 2 · Alvo: Card\]/);
  assert.match(full, /Arquivos: src\/Button\.tsx/);
  assert.doesNotMatch(full, /const huge/);
  assert.doesNotMatch(full, /figmify-token-proposal/);

  const tight = buildHistoryContext(turns, 220);
  assert.match(tight, /Turnos anteriores omitidos/);
  assert.match(tight, /Ajuste o botão primário/);
  assert.doesNotMatch(tight, /Primeiro pedido antigo/);
});
