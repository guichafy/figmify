#!/usr/bin/env node
// Verifies repository agent harness integrity:
// 1. Relative links in every AGENTS.md and .agents/skills/*/SKILL.md resolve to real files.
// 2. Every module AGENTS.md is indexed by root AGENTS.md and stays within the context budget.
// 3. Every .agents/skills/<name>/SKILL.md has valid frontmatter and is indexed by root AGENTS.md.
// 4. Tauri IPC parity between src-tauri/src/lib.rs, src/lib/tauri.ts, and tests/studio/tauri.mjs.
// 5. No stale paths to removed root files or folders inside AGENTS.md or SKILL.md.

import fs from "node:fs";
import path from "node:path";

const ROOT = process.cwd();
const MAX_AGENTS_BYTES = 12_000;
const IGNORED_DIRS = new Set([
  ".git",
  ".pnpm-store",
  ".worktrees",
  "dist",
  "node_modules",
  "playwright-report",
  "storybook-static",
  "target",
  "test-results",
]);

const STALE_PATH_PATTERNS = [
  { label: "HANDOFF.md", re: /(?<!archive\/)(?<![a-zA-Z0-9_-])HANDOFF\.md\b/ },
  { label: "src/components/", re: /\bsrc\/components\// },
  { label: "src-tauri/src/browser.rs", re: /\bsrc-tauri\/src\/browser\.rs\b/ },
  { label: "src-tauri/src/code_browser.rs", re: /\bsrc-tauri\/src\/code_browser\.rs\b/ },
  { label: "src-tauri/src/visual_review.rs", re: /\bsrc-tauri\/src\/visual_review\.rs\b/ },
  { label: "src-tauri/src/visual_diff.rs", re: /\bsrc-tauri\/src\/visual_diff\.rs\b/ },
  { label: "src-tauri/src/agent_turn.rs", re: /\bsrc-tauri\/src\/agent_turn\.rs\b/ },
  { label: "src-tauri/src/skills.rs", re: /\bsrc-tauri\/src\/skills\.rs\b/ },
  { label: "src-tauri/src/template_studio.rs", re: /\bsrc-tauri\/src\/template_studio\.rs\b/ },
  { label: "src-tauri/src/repository_files.rs", re: /\bsrc-tauri\/src\/repository_files\.rs\b/ },
];

const errors = [];
const warnings = [];

function rel(filePath) {
  return path.relative(ROOT, filePath).split(path.sep).join("/");
}

function walk(dir, matchFn, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    if (IGNORED_DIRS.has(entry.name)) continue;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      walk(full, matchFn, out);
    } else if (matchFn(entry.name, full)) {
      out.push(full);
    }
  }
  return out;
}

function stripCode(markdown) {
  const withoutFences = markdown.replace(/```[\s\S]*?```/g, "");
  return withoutFences.replace(/`[^`\n]*`/g, "");
}

function checkLinksAndStaleRefs(filePath, content) {
  const fileRel = rel(filePath);
  const prose = stripCode(content);

  const linkRe = /(?<!!)\[[^\]]+\]\(([^)\s]+)(?:\s+"[^"]*")?\)/g;
  for (const match of prose.matchAll(linkRe)) {
    const rawTarget = match[1];
    if (
      rawTarget.startsWith("http://") ||
      rawTarget.startsWith("https://") ||
      rawTarget.startsWith("mailto:") ||
      rawTarget.startsWith("#")
    ) {
      continue;
    }
    if (rawTarget.startsWith("file://")) {
      errors.push(`${fileRel}: link local absoluto proibido em doc versionado: ${rawTarget}`);
      continue;
    }
    const cleanTarget = rawTarget.split("#")[0];
    if (!cleanTarget) continue;
    const resolved = path.resolve(path.dirname(filePath), cleanTarget);
    if (!fs.existsSync(resolved)) {
      errors.push(`${fileRel}: link quebrado -> ${rawTarget}`);
    }
  }

  for (const { label, re } of STALE_PATH_PATTERNS) {
    if (re.test(content)) {
      errors.push(`${fileRel}: referência a caminho movido/arquivado (${label})`);
    }
  }
}

// 1. Check all AGENTS.md files
const agentsFiles = walk(ROOT, (name) => name === "AGENTS.md").sort();
const rootAgentsPath = path.join(ROOT, "AGENTS.md");
if (!fs.existsSync(rootAgentsPath)) {
  errors.push("AGENTS.md ausente na raiz do repositório.");
}
const rootAgentsText = fs.existsSync(rootAgentsPath) ? fs.readFileSync(rootAgentsPath, "utf8") : "";

for (const filePath of agentsFiles) {
  const content = fs.readFileSync(filePath, "utf8");
  const bytes = Buffer.byteLength(content, "utf8");
  const fileRel = rel(filePath);
  if (bytes === 0) {
    errors.push(`${fileRel}: arquivo vazio.`);
  } else if (bytes > MAX_AGENTS_BYTES) {
    errors.push(`${fileRel}: ${bytes} bytes excede o teto de ${MAX_AGENTS_BYTES} bytes.`);
  }
  checkLinksAndStaleRefs(filePath, content);
  if (filePath !== rootAgentsPath && !rootAgentsText.includes(`(${fileRel})`)) {
    errors.push(`AGENTS.md raiz não referencia ${fileRel}.`);
  }
}

// 2. Check all .agents/skills/*/SKILL.md files
const skillsDir = path.join(ROOT, ".agents", "skills");
const skillNames = [];
if (!fs.existsSync(skillsDir)) {
  errors.push("Diretório .agents/skills/ ausente.");
} else {
  for (const entry of fs.readdirSync(skillsDir, { withFileTypes: true })) {
    if (!entry.isDirectory()) continue;
    const skillName = entry.name;
    const skillFile = path.join(skillsDir, skillName, "SKILL.md");
    const skillRel = rel(skillFile);
    if (!fs.existsSync(skillFile)) {
      errors.push(`.agents/skills/${skillName}: SKILL.md ausente.`);
      continue;
    }
    const content = fs.readFileSync(skillFile, "utf8");
    const fmMatch = content.match(/^---\r?\n([\s\S]*?)\r?\n---/);
    if (!fmMatch) {
      errors.push(`${skillRel}: frontmatter YAML ausente.`);
    } else {
      const fm = fmMatch[1];
      const nameMatch = fm.match(/^name:\s*([^\r\n]+)$/m);
      const declaredName = nameMatch ? nameMatch[1].trim().replace(/^["']|["']$/g, "") : "";
      if (!/^[a-z0-9]+(?:-[a-z0-9]+)*$/.test(declaredName)) {
        errors.push(`${skillRel}: campo 'name' inválido (${declaredName || "vazio"}).`);
      } else if (declaredName !== skillName) {
        errors.push(`${skillRel}: campo 'name' (${declaredName}) difere da pasta (${skillName}).`);
      }
      if (!/^description:\s*\S/m.test(fm)) {
        errors.push(`${skillRel}: campo 'description' ausente ou vazio.`);
      }
    }
    checkLinksAndStaleRefs(skillFile, content);
    if (!rootAgentsText.includes(`(${skillRel})`)) {
      errors.push(`AGENTS.md raiz não referencia a skill ${skillRel}.`);
    }
    skillNames.push(skillName);
  }
}

// 3. Check Tauri IPC parity: src-tauri/src/lib.rs <-> src/lib/tauri.ts <-> tests/studio/tauri.mjs
const libRsPath = path.join(ROOT, "src-tauri", "src", "lib.rs");
const tauriTsPath = path.join(ROOT, "src", "lib", "tauri.ts");
const studioMockPath = path.join(ROOT, "tests", "studio", "tauri.mjs");

const libRs = fs.readFileSync(libRsPath, "utf8");
const handlerMatch = libRs.match(/tauri::generate_handler!\[([\s\S]*?)\]/);
if (!handlerMatch) {
  errors.push("src-tauri/src/lib.rs: bloco tauri::generate_handler![...] não encontrado.");
}
const rustCommands = new Set();
if (handlerMatch) {
  const cleaned = handlerMatch[1].replace(/\/\/.*$/gm, "");
  for (const raw of cleaned.split(",")) {
    const item = raw.trim();
    if (!item) continue;
    const cmd = item.split("::").pop().trim();
    if (cmd) rustCommands.add(cmd);
  }
}

const tauriTs = fs.readFileSync(tauriTsPath, "utf8");
const frontendCommands = new Set();
const invokeRe = /\binvoke(?:<[\s\S]*?>)?\(\s*["']([a-z0-9_]+)["']/g;
for (const match of tauriTs.matchAll(invokeRe)) {
  frontendCommands.add(match[1]);
}

for (const cmd of frontendCommands) {
  if (!rustCommands.has(cmd)) {
    errors.push(`IPC divergente: '${cmd}' é chamado em src/lib/tauri.ts, mas não está em generate_handler! (src-tauri/src/lib.rs).`);
  }
}
for (const cmd of rustCommands) {
  if (!frontendCommands.has(cmd)) {
    errors.push(`IPC órfão: '${cmd}' está em generate_handler! (src-tauri/src/lib.rs), mas não é chamado em src/lib/tauri.ts.`);
  }
}

const studioMock = fs.readFileSync(studioMockPath, "utf8");
const mockedCommands = new Set();
for (const match of studioMock.matchAll(/case\s+["']([^"']+)["']\s*:/g)) {
  const cmd = match[1];
  if (cmd.startsWith("plugin:")) continue;
  mockedCommands.add(cmd);
  if (!rustCommands.has(cmd)) {
    errors.push(`Mock IPC obsoleto: '${cmd}' em tests/studio/tauri.mjs não existe em generate_handler!.`);
  }
}
const unmocked = [...rustCommands].filter((c) => !mockedCommands.has(c)).sort();
if (unmocked.length > 0) {
  warnings.push(
    `Cobertura de mock em tests/studio/tauri.mjs: ${mockedCommands.size}/${rustCommands.size} comandos simulados (${unmocked.length} sem mock).`
  );
}

// Report
if (errors.length > 0) {
  console.error("Falha na verificação do harness:");
  for (const err of errors) {
    console.error(`  ✗ ${err}`);
  }
  process.exit(1);
}

console.log(
  `✓ Harness íntegro: ${agentsFiles.length} AGENTS.md, ${skillNames.length} skills, ${rustCommands.size} comandos IPC em paridade.`
);
for (const warn of warnings) {
  console.log(`  ℹ ${warn}`);
}
