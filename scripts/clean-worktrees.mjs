#!/usr/bin/env node
// Inspects and cleans Cargo target/ directories (and optionally merged, clean
// Git worktrees) to reclaim disk space safely. Defaults to dry-run mode.

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";

export function parseWorktrees(porcelain) {
  const entries = [];
  for (const block of porcelain.split(/\n\n+/)) {
    if (!block.trim()) continue;
    const entry = { path: "", head: "", branch: null, detached: false, bare: false };
    for (const line of block.split("\n")) {
      if (line.startsWith("worktree ")) entry.path = line.slice("worktree ".length);
      else if (line.startsWith("HEAD ")) entry.head = line.slice("HEAD ".length);
      else if (line.startsWith("branch ")) entry.branch = line.slice("branch ".length).replace(/^refs\/heads\//, "");
      else if (line === "detached") entry.detached = true;
      else if (line === "bare") entry.bare = true;
    }
    if (entry.path) entries.push(entry);
  }
  return entries;
}

export function formatBytes(bytes) {
  if (bytes === 0) return "0 B";
  const units = ["B", "KiB", "MiB", "GiB", "TiB"];
  let value = bytes;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx += 1;
  }
  return `${value.toFixed(idx >= 2 ? 2 : 0)} ${units[idx]}`;
}

// `git cherry <base> <head>` compares patch-ids so cleanly rebased PRs show `- <sha>`
// and only unintegrated commits show `+ <sha>`.
export function isCherryIntegrated(cherryOutput) {
  const lines = cherryOutput
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
  return lines.every((line) => line.startsWith("- "));
}

export function planWorktreeAction(item, options) {
  const { allTargets = false, removeMerged = false, includeCurrent = false } = options;
  if (item.isPrimary) return "keep";
  if (removeMerged && !item.isCurrent && item.integrated && item.dirtyCount === 0) {
    return "remove-worktree";
  }
  if (item.targetBytes > 0) {
    if (item.isCurrent && !includeCurrent) return "keep";
    if (allTargets) return "clean-target";
    if (item.integrated && item.dirtyCount === 0) return "clean-target";
  }
  return "keep";
}

function git(cmdArgs, cwd = process.cwd()) {
  return execFileSync("git", cmdArgs, {
    cwd,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  }).trim();
}

function tryGit(cmdArgs, cwd = process.cwd()) {
  try {
    return git(cmdArgs, cwd);
  } catch {
    return null;
  }
}

function dirSizeBytes(dirPath) {
  if (!fs.existsSync(dirPath)) return 0;
  let total = 0;
  const seenInodes = new Set();
  const stack = [dirPath];
  while (stack.length > 0) {
    const current = stack.pop();
    let dirEntries;
    try {
      dirEntries = fs.readdirSync(current, { withFileTypes: true });
    } catch {
      continue;
    }
    for (const de of dirEntries) {
      const full = path.join(current, de.name);
      if (de.isDirectory()) {
        stack.push(full);
      } else {
        try {
          const st = fs.lstatSync(full);
          const key = `${st.dev}:${st.ino}`;
          if (seenInodes.has(key)) continue;
          seenInodes.add(key);
          total += st.blocks ? st.blocks * 512 : st.size;
        } catch {
          // Ignore transient files while scanning.
        }
      }
    }
  }
  return total;
}

function mainRef() {
  for (const ref of ["origin/main", "main"]) {
    if (tryGit(["rev-parse", "--verify", ref])) return ref;
  }
  return null;
}

function isIntegratedIntoMain(baseRef, head) {
  if (!baseRef || !head) return false;
  const cherry = tryGit(["cherry", baseRef, head]);
  if (cherry === null) return false;
  return isCherryIntegrated(cherry);
}

function main() {
  const args = new Set(process.argv.slice(2));
  const apply = args.has("--apply");
  const allTargets = args.has("--all-targets");
  const removeMerged = args.has("--remove-merged");
  const includeCurrent = args.has("--include-current");

  if (args.has("--help") || args.has("-h")) {
    console.log(`Uso: node scripts/clean-worktrees.mjs [opções]

Sem --apply, apenas simula e exibe o espaço recuperável.

Opções:
  --apply            Executa a limpeza (sem esta flag, roda em dry-run)
  --all-targets      Limpa src-tauri/target de todas as worktrees secundárias
  --remove-merged    Remove worktrees secundárias limpas já integradas em origin/main
  --include-current  Inclui a worktree atual ao limpar src-tauri/target
  -h, --help         Mostra esta ajuda
`);
    process.exit(0);
  }

  const currentTop = fs.realpathSync(git(["rev-parse", "--show-toplevel"]));
  const worktrees = parseWorktrees(git(["worktree", "list", "--porcelain"]));
  const primaryPath = worktrees[0]?.path ? fs.realpathSync(worktrees[0].path) : currentTop;
  const baseRef = mainRef();

  let totalTargetBytes = 0;
  let reclaimableBytes = 0;
  const actions = [];

  console.log(`Modo: ${apply ? "APLICAR (--apply)" : "SIMULAÇÃO (use --apply para executar)"}`);
  console.log("");

  for (const wt of worktrees) {
    const resolved = fs.existsSync(wt.path) ? fs.realpathSync(wt.path) : wt.path;
    const isPrimary = resolved === primaryPath;
    const isCurrent = resolved === currentTop;
    const targetDir = path.join(wt.path, "src-tauri", "target");
    const targetBytes = dirSizeBytes(targetDir);
    totalTargetBytes += targetBytes;

    const statusOut = fs.existsSync(wt.path) ? tryGit(["status", "--porcelain"], wt.path) ?? "" : "";
    const dirtyCount = statusOut.split("\n").filter(Boolean).length;
    const integrated = isIntegratedIntoMain(baseRef, wt.head);

    const label = wt.branch ?? (wt.detached ? "(detached)" : "(bare)");
    const statusTag = isPrimary
      ? "principal"
      : isCurrent
        ? "atual"
        : dirtyCount > 0
          ? `dirty:${dirtyCount}`
          : integrated
            ? "integrada"
            : "ativa";

    const decision = planWorktreeAction(
      { isPrimary, isCurrent, integrated, dirtyCount, targetBytes },
      { allTargets, removeMerged, includeCurrent },
    );

    const actionLabel =
      decision === "remove-worktree"
        ? "remover worktree"
        : decision === "clean-target"
          ? "limpar target/"
          : "manter";

    if (decision === "remove-worktree") {
      reclaimableBytes += targetBytes;
      actions.push({ kind: decision, path: wt.path, label, bytes: targetBytes });
    } else if (decision === "clean-target") {
      reclaimableBytes += targetBytes;
      actions.push({ kind: decision, path: targetDir, label, bytes: targetBytes });
    }

    console.log(
      `${formatBytes(targetBytes).padStart(10)} | ${statusTag.padEnd(10)} | ${actionLabel.padEnd(17)} | ${label} (${wt.path})`,
    );
  }

  console.log("");
  console.log(`Total atual em src-tauri/target: ${formatBytes(totalTargetBytes)}`);
  console.log(`Recuperável nesta execução:      ${formatBytes(reclaimableBytes)} (${actions.length} ação(ões))`);

  if (!apply) {
    if (actions.length > 0) {
      console.log("Nenhuma alteração feita. Rode novamente com --apply para executar.");
    }
    process.exit(0);
  }

  for (const item of actions) {
    if (item.kind === "clean-target") {
      fs.rmSync(item.path, { recursive: true, force: true });
      console.log(`Removido ${item.path} (${formatBytes(item.bytes)})`);
    } else if (item.kind === "remove-worktree") {
      execFileSync("git", ["worktree", "remove", item.path], { stdio: "inherit" });
      console.log(`Worktree removida: ${item.label} (${item.path})`);
    }
  }

  if (actions.some((item) => item.kind === "remove-worktree")) {
    execFileSync("git", ["worktree", "prune"], { stdio: "inherit" });
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  main();
}
