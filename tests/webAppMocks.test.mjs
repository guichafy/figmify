import assert from "node:assert/strict";
import test from "node:test";
import { shouldMock } from "../src-tauri/templates/web/common/src/mocks/match.ts";

test("generated apps only mock the API and other origins", () => {
  const origin = "http://localhost:5173";
  for (const [url, expected] of [
    ["/api", true],
    ["/api/exemplo?page=2", true],
    ["/", false],
    ["/apis", false],
    ["/loja/api/exemplo", false],
    ["/src/project.ts", false],
    ["/@vite/client", false],
    ["https://api.exemplo.invalid/x", true],
    ["http://localhost:4000/src/project.ts", true],
    ["https://localhost:5173/", true],
    ["data:application/json,1", false],
    [`blob:${origin}/6a1f`, false],
    ["ws://localhost:4000/", false],
  ]) {
    assert.equal(shouldMock(new URL(url, origin), origin), expected, url);
  }
});
