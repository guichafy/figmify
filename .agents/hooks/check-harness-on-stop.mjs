#!/usr/bin/env node
// Antigravity Stop hook: runs fast `check-harness.mjs` if harness/IPC/MCP files were edited.
// Keeps turn completion fast (~15ms no-op when unrelated files changed) and never loops.

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

let input = {};
try {
  const raw = fs.readFileSync(0, "utf8").trim();
  if (raw) input = JSON.parse(raw);
} catch {
  process.stdout.write(JSON.stringify({ decision: "allow" }));
  process.exit(0);
}

if (input.continuationActive || input.terminationReason !== "NO_TOOL_CALL") {
  process.stdout.write(JSON.stringify({ decision: "allow" }));
  process.exit(0);
}

const cwd = input.cwd || process.cwd();
const checkScript = path.join(cwd, "scripts", "check-harness.mjs");
if (!fs.existsSync(checkScript)) {
  process.stdout.write(JSON.stringify({ decision: "allow" }));
  process.exit(0);
}

let changed = "";
try {
  changed = execFileSync("git", ["status", "--porcelain"], {
    cwd,
    encoding: "utf8",
    timeout: 3000,
    stdio: ["ignore", "pipe", "ignore"],
  });
} catch {
  process.stdout.write(JSON.stringify({ decision: "allow" }));
  process.exit(0);
}

const HARNESS_RE =
  /(?:^|\/)(?:AGENTS\.md|CLAUDE\.md)$|^\.agents\/|^\.claude\/skills$|^(?:src-tauri\/src\/lib\.rs|src\/lib\/tauri\.ts|tests\/studio\/tauri\.mjs|src-tauri\/src\/mcp_server\/mod\.rs|scripts\/check-harness\.mjs|README\.md|docs\/code-e-agente\.md)$/;

const touchesHarness = changed
  .split(/\r?\n/)
  .map((line) => line.slice(3).trim().split(" -> ").pop() ?? "")
  .some((file) => file && HARNESS_RE.test(file));

if (!touchesHarness) {
  process.stdout.write(JSON.stringify({ decision: "allow" }));
  process.exit(0);
}

try {
  execFileSync(process.execPath, [checkScript], {
    cwd,
    encoding: "utf8",
    timeout: 5000,
    stdio: ["ignore", "pipe", "pipe"],
  });
  process.stdout.write(JSON.stringify({ decision: "allow" }));
} catch (err) {
  const details = (err?.stderr || err?.stdout || err?.message || "").toString().trim();
  process.stdout.write(
    JSON.stringify({
      decision: "continue",
      reason: `pnpm check:harness falhou após alterações em arquivos de harness/IPC/MCP. Corrija antes de encerrar:\n${details}`,
    })
  );
}
