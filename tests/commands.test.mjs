import { test } from "node:test";
import assert from "node:assert/strict";
import { commands, commandMatches, shortcut } from "../src/lib/commands.ts";

test("the command palette shares unique shortcuts and accent-insensitive search with both toolbars", () => {
  const keys = Object.keys(commands).map(shortcut).filter(Boolean);
  assert.equal(keys.length, new Set(keys).size);
  assert.deepEqual(commandMatches("prototipo canvas"), ["prototype"]);
  assert.deepEqual(commandMatches("codE navegador"), ["browser"]);
  assert.deepEqual(commandMatches("tema shadcn"), ["theme"]);
  assert.equal(shortcut("undo"), "z");
});
