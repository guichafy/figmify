#!/usr/bin/env node
// Antigravity PreToolUse hook: guards protected repository invariants from AGENTS.md.
// Reads camelCase hook payload from stdin and writes strict protojson decision to stdout.

import fs from "node:fs";

let input = {};
try {
  const raw = fs.readFileSync(0, "utf8").trim();
  if (raw) input = JSON.parse(raw);
} catch {
  process.stdout.write("{}");
  process.exit(0);
}

const toolName = input?.toolCall?.name ?? "";
const args = input?.toolCall?.args ?? {};

function ask(reason) {
  process.stdout.write(JSON.stringify({ decision: "ask", reason }));
  process.exit(0);
}

if (toolName === "run_command") {
  const cmd = String(args.CommandLine ?? "");
  if (/\bpnpm\s+(?:run\s+)?fixtures:figma\b|\bgenerate_figma_fixtures\b/.test(cmd)) {
    ask(
      "Regenerar fixtures em src-tauri/tests/fixtures/ exige pedido explícito do usuário (AGENTS.md)."
    );
  }
  if (/\bcargo\s+fmt\b/.test(cmd) && !/--check\b/.test(cmd)) {
    ask(
      "AGENTS.md proíbe cargo fmt no repositório inteiro; use rustfmt apenas nos arquivos alterados."
    );
  }
}

if (toolName === "write_file" || toolName === "edit_file") {
  const targetPath = String(args.Path ?? "").replaceAll("\\", "/");
  if (/(?:^|\/)src-tauri\/tests\/fixtures\//.test(targetPath)) {
    ask(
      "Arquivos de referência em src-tauri/tests/fixtures/ só podem ser alterados mediante pedido explícito (AGENTS.md)."
    );
  }
}

process.stdout.write("{}");
