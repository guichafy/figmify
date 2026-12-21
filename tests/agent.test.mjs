import test from "node:test";
import assert from "node:assert/strict";
import { contextWindow, launchOptions, modelName, sessionEvent } from "../src/agent/session.ts";
import { applyUpdate, artifacts, localPreviewUrl, outputsFor, responseText } from "../src/agent/turn.ts";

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
