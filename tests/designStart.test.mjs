import assert from "node:assert/strict";
import test from "node:test";
import { afterTurn, queueLabel, resumeQueue, screenRequest, shownColors, startQueue, stopQueue } from "../src/lib/designStart.ts";

const screen = (name) => ({ docId: "d", nodeId: name, name, path: `/${name.toLowerCase()}`, file: `src/pages/${name}.tsx` });
const screens = ["Home", "Tables"].map(screen);
const done = { kind: "done" };

test("each screen starts only after the previous one ended well", () => {
  let queue = startQueue(screens);
  assert.equal(queueLabel(queue, ""), "Implementando 1 de 2 · Home");
  assert.equal(queueLabel(queue, "Aguardando a instalação"), "Aguardando a instalação · 1 de 2 · Home");
  assert.equal(afterTurn(queue, { kind: "waiting" }), queue);
  queue = afterTurn(queue, done);
  assert.equal(queueLabel(queue, ""), "Implementando 2 de 2 · Tables");
  queue = afterTurn(queue, done);
  assert.equal(queue.status, "finished");
  assert.equal(queueLabel(queue, ""), "2 telas enviadas ao agente");
  assert.equal(startQueue([]).status, "finished");
});

test("a failure or a cancelled request stops the queue at the same screen", () => {
  const second = afterTurn(startQueue(screens), done);
  const failed = afterTurn(second, { kind: "failed", message: "Sem conexão" });
  assert.deepEqual([failed.status, failed.done, failed.problem], ["stopped", 1, "Sem conexão"]);
  assert.equal(queueLabel(failed, ""), "Parou em 2 de 2 · Tables");
  const again = resumeQueue(failed);
  assert.deepEqual([again.status, again.done, again.problem], ["running", 1, ""]);
  const cancelled = afterTurn(second, { kind: "cancelled" });
  assert.deepEqual([cancelled.status, cancelled.done, cancelled.problem], ["stopped", 1, ""]);
});

test("a queue stopped while a screen ends stays stopped, with that screen counted", () => {
  const stopped = stopQueue(startQueue(screens));
  const after = afterTurn(stopped, done);
  assert.deepEqual([after.status, after.done], ["stopped", 1]);
  assert.equal(afterTurn(after, done).status, "finished");
  assert.equal(stopQueue(afterTurn(after, done)).status, "finished");
});

test("the request names the page that the app already has", () => {
  const text = screenRequest(screens[1]);
  for (const part of ['"Tables"', "`src/pages/Tables.tsx`", "`#/tables`", "npm run build"]) assert(text.includes(part), part);
});

test("only the colors that the app has are shown", () => {
  const look = { light: true, colors: { "--primary": "#F97316", "--background": "#FAFAF9", "--ring": "#000" }, css: "", adjusted: 0 };
  assert.deepEqual(shownColors(look).map(({ label, value }) => [label, value]), [["Fundo", "#FAFAF9"], ["Principal", "#F97316"]]);
});
